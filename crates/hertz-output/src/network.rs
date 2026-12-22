//! The sockets, networks and devices that all outputs share, and the thread that watches them.

use crate::artnet::{Device, Poller, ARTNET_PORT};
use crate::sacn::{Stream, DISCOVERY_EVERY, SACN_PORT};
use if_addrs::IfAddr;
use serde::Serialize;
use socket2::{Domain, Protocol, Socket, Type};
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

const FIND_ROUTES_EVERY: Duration = Duration::from_secs(1);
/// How often the watching thread looks for something to do.
pub const TICK: Duration = Duration::from_millis(200);
/// Room for one frame of every universe, so that a big show does not drop packets.
const SEND_BUFFER: usize = 1 << 20;

/// Always the standard ports, except in tests.
#[derive(Clone, Copy)]
pub struct Ports {
    pub artnet: u16,
    pub sacn: u16,
}

impl Default for Ports {
    fn default() -> Self {
        Self {
            artnet: ARTNET_PORT,
            sacn: SACN_PORT,
        }
    }
}

/// A network this computer is connected to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NetworkInfo {
    pub name: String,
    /// This computer's address on that network.
    pub address: Ipv4Addr,
    #[serde(skip)]
    pub mask: Ipv4Addr,
    /// Reaches everyone on that network.
    #[serde(skip)]
    pub broadcast: Option<Ipv4Addr>,
    /// How the system numbers it.
    #[serde(skip)]
    pub index: Option<u32>,
}

impl NetworkInfo {
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        ip & self.mask == self.address & self.mask
    }
}

pub fn networks() -> io::Result<Vec<NetworkInfo>> {
    let mut found: Vec<_> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|interface| interface.is_oper_up() && !interface.is_loopback())
        .filter_map(|interface| match interface.addr {
            IfAddr::V4(addr) => Some(NetworkInfo {
                name: interface.name,
                address: addr.ip,
                mask: addr.netmask,
                broadcast: addr.broadcast,
                index: interface.index,
            }),
            IfAddr::V6(_) => None,
        })
        .collect();
    found.sort_by_key(|network| network.address);
    found.dedup_by_key(|network| network.address);
    Ok(found)
}

/// A socket that sends multicast to one network.
pub struct Route {
    pub address: Ipv4Addr,
    socket: UdpSocket,
    /// A replugged network needs a new socket, even when it gets the same address.
    broken: AtomicBool,
}

impl Route {
    pub fn open(address: Ipv4Addr) -> io::Result<Self> {
        let socket = sending_socket()?;
        socket2::SockRef::from(&socket).set_multicast_if_v4(&address)?;
        Ok(Self {
            address,
            socket,
            broken: AtomicBool::new(false),
        })
    }

    pub fn send(&self, packet: &[u8], target: SocketAddrV4) -> io::Result<bool> {
        let result = send(&self.socket, packet, target);
        if result.is_err() {
            self.broken.store(true, Ordering::Relaxed);
        }
        result
    }
}

pub struct Network {
    pub sender: Uuid,
    pub ports: Ports,
    /// For everything that goes to a single device.
    pub direct: UdpSocket,
    routes: Mutex<Arc<Vec<Route>>>,
    pub devices: Mutex<Vec<Weak<Device>>>,
    pub streams: Mutex<Vec<Weak<Stream>>>,
    /// False when this computer cannot listen for answers from Art-Net devices.
    pub hears_devices: AtomicBool,
    /// True while someone looks for devices.
    pub searching: AtomicBool,
}

impl Network {
    pub fn start(sender: Uuid, ports: Ports) -> io::Result<Arc<Self>> {
        let network = Arc::new(Self {
            sender,
            ports,
            direct: sending_socket()?,
            routes: Mutex::default(),
            devices: Mutex::default(),
            streams: Mutex::default(),
            hears_devices: AtomicBool::new(true),
            searching: AtomicBool::new(false),
        });
        let watched = Arc::downgrade(&network);
        thread::Builder::new()
            .name("hertz-network".into())
            .spawn(move || watch(watched))?;
        Ok(network)
    }

    pub fn routes(&self) -> Arc<Vec<Route>> {
        lock(&self.routes).clone()
    }

    /// Follows networks as they come and go. Does nothing while no output needs it.
    pub fn find_routes(&self) {
        if !alive(&self.streams).iter().any(|s| s.is_multicast()) {
            return;
        }
        // A list that cannot be read says nothing about the networks in use, so those stay.
        let Ok(networks) = networks() else { return };
        let current = self.routes();
        let same = current.len() == networks.len()
            && current
                .iter()
                .zip(&networks)
                .all(|(route, network)| route.address == network.address)
            && !current.iter().any(|r| r.broken.load(Ordering::Relaxed));
        if !same {
            let open = |network: &NetworkInfo| Route::open(network.address).ok();
            *lock(&self.routes) = Arc::new(networks.iter().filter_map(open).collect());
        }
    }
}

/// Runs until the last output is closed.
fn watch(network: Weak<Network>) {
    let start = Instant::now();
    let (mut routes_at, mut discovery_at) = (start, start);
    let mut poller = Poller::default();
    while let Some(network) = network.upgrade() {
        let now = Instant::now();
        if now >= routes_at {
            network.find_routes();
            routes_at = now + FIND_ROUTES_EVERY;
        }
        if now >= discovery_at {
            Stream::announce(&network);
            discovery_at = now + DISCOVERY_EVERY;
        }
        // Waits for answers or for the next tick.
        poller.run(&network, now);
    }
}

fn sending_socket() -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    // Systems with a lower limit use that instead, or refuse and keep their normal size.
    let _ = socket.set_send_buffer_size(SEND_BUFFER);
    socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0).into())?;
    Ok(socket.into())
}

/// Returns false when the network was too busy. Skipping a frame is better than delaying the show.
pub fn send(socket: &UdpSocket, packet: &[u8], target: SocketAddrV4) -> io::Result<bool> {
    // No buffer space (ENOBUFS), which Rust has no name for.
    const FULL: i32 = if cfg!(windows) {
        10055
    } else if cfg!(target_os = "macos") {
        55
    } else {
        105
    };
    match socket.send_to(packet, target) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::WouldBlock || e.raw_os_error() == Some(FULL) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Turns a failed send into advice.
pub fn explain(error: &io::Error, to: &str) -> String {
    let advice = match error.kind() {
        ErrorKind::HostUnreachable
        | ErrorKind::NetworkUnreachable
        | ErrorKind::NetworkDown
        | ErrorKind::AddrNotAvailable => {
            "Check the cable and that this computer has an address on the same network."
        }
        ErrorKind::PermissionDenied => "Allow Hertz in the firewall or security software.",
        _ => return format!("Hertz cannot send to {to}: {error}."),
    };
    let mac = if cfg!(target_os = "macos") {
        " Hertz must also be allowed in System Settings, Privacy & Security, Local Network."
    } else {
        ""
    };
    format!("Hertz cannot reach {to}. {advice}{mac}")
}

/// Whether an address belongs to this computer. Only those can be bound.
pub fn is_this_computer(ip: Ipv4Addr) -> bool {
    UdpSocket::bind((ip, 0)).is_ok()
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything on the list that is still in use.
pub fn alive<T>(list: &Mutex<Vec<Weak<T>>>) -> Vec<Arc<T>> {
    let mut list = lock(list);
    list.retain(|item| item.strong_count() > 0);
    list.iter().filter_map(Weak::upgrade).collect()
}

/// Finds something already in use, or adds it. This is how unchanged outputs carry on when the
/// settings are saved.
pub fn shared<T>(
    list: &Mutex<Vec<Weak<T>>>,
    same: impl Fn(&T) -> bool,
    create: impl FnOnce() -> T,
) -> Arc<T> {
    alive(list)
        .into_iter()
        .find(|item| same(item))
        .unwrap_or_else(|| {
            let item = Arc::new(create());
            lock(list).push(Arc::downgrade(&item));
            item
        })
}
