//! Art-Net output, and asking Art-Net devices whether they are there.

use crate::network::{
    alive, explain, is_this_computer, lock, networks, send, shared, Network, TICK,
};
use crate::search::outside;
use hertz_model::{DmxOutput, OutputHealth, OutputState, Universe};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const ARTNET_PORT: u16 = 6454;
/// Net (7 bits), subnet (4 bits) and universe (4 bits) combined.
pub const MAX_PORT_ADDRESS: u16 = 0x7fff;
const HEADER: usize = 18;

const OP_POLL: u16 = 0x2000;
const OP_POLL_REPLY: u16 = 0x2100;
const OP_DMX: u16 = 0x5000;

/// The standard asks for 2.5 to 3 seconds.
const POLL_EVERY: Duration = Duration::from_millis(2800);
/// A device has 3 seconds to answer.
const FIRST_ANSWER: Duration = Duration::from_secs(4);
/// Long enough to lose two answers in a row without a false alarm.
const LOST_AFTER: Duration = Duration::from_secs(10);

/// An Art-Net device that at least one output sends to.
pub struct Device {
    pub ip: Ipv4Addr,
    since: Instant,
    asked: AtomicBool,
    answer: Mutex<Option<Answer>>,
    /// Advice, if the address is on none of this computer's networks.
    outside: Mutex<Option<String>>,
    /// Packet counters per universe. They outlive an output, because a device ignores packets that
    /// seem to be older than the last one.
    sequences: Mutex<BTreeMap<u16, Arc<AtomicU8>>>,
}

struct Answer {
    at: Instant,
    name: String,
    /// Universes the device turns into DMX. Large devices list them in several answers, by index.
    universes: BTreeMap<u8, Vec<u16>>,
}

impl Device {
    fn new(ip: Ipv4Addr, now: Instant) -> Self {
        Self {
            ip,
            since: now,
            asked: AtomicBool::new(false),
            answer: Mutex::default(),
            outside: Mutex::default(),
            sequences: Mutex::default(),
        }
    }

    pub fn heard(&self, reply: PollReply, searching: bool, now: Instant) {
        // A search also gets answers from devices that DMX cannot reach. Only an answer to a
        // question that was sent to the device itself proves that it can.
        if searching && lock(&self.outside).is_some() {
            return;
        }
        let mut answer = lock(&self.answer);
        let answer = answer.get_or_insert_with(|| Answer {
            at: now,
            name: String::new(),
            universes: BTreeMap::new(),
        });
        answer.at = now;
        answer.name = reply.name;
        answer.universes.insert(reply.index, reply.universes);
    }

    fn status(&self, port_address: u16, now: Instant) -> OutputHealth {
        let ip = self.ip;
        let warning = |message| OutputHealth::new(OutputState::Warning, message);
        let answer = lock(&self.answer);
        let Some(answer) = answer
            .as_ref()
            .filter(|a| now.saturating_duration_since(a.at) < LOST_AFTER)
        else {
            if answer.is_none() && now.saturating_duration_since(self.since) < FIRST_ANSWER {
                return OutputHealth::new(
                    OutputState::Connecting,
                    format!("Sending, and waiting for {ip} to answer."),
                );
            }
            if let Some(advice) = &*lock(&self.outside) {
                return warning(format!("No answer from {ip}. {advice}"));
            }
            return warning(format!(
                "No answer from {ip}. Check that the device is on, connected and set to this \
                 address. Hertz keeps sending."
            ));
        };
        let name = &answer.name;
        let universes: Vec<_> = answer.universes.values().flatten().collect();
        if universes.is_empty() {
            return warning(format!(
                "{name} answers, but it is not set to turn Art-Net into DMX. Check its mode."
            ));
        }
        if !universes.contains(&&port_address) {
            let list: Vec<_> = universes.iter().map(|u| u.to_string()).collect();
            return warning(format!(
                "{name} answers, but it is set to Art-Net universe {}. This output sends \
                 universe {port_address}.",
                list.join(", ")
            ));
        }
        OutputHealth::new(OutputState::Sending, format!("{name} answers."))
    }
}

/// Asks devices for a sign of life and collects the answers.
#[derive(Default)]
pub struct Poller {
    socket: Option<UdpSocket>,
    next: Option<Instant>,
}

impl Poller {
    /// Does what is due, then waits for an answer or for `TICK`.
    pub fn run(&mut self, network: &Network, now: Instant) {
        let devices = alive(&network.devices);
        let new = devices.iter().any(|d| !d.asked.load(Ordering::Relaxed));
        if new || self.next.is_none_or(|next| now >= next) {
            self.next = Some(now + POLL_EVERY);
            self.ask(network, &devices);
        }
        let Some(socket) = &self.socket else {
            thread::sleep(TICK);
            return;
        };
        let mut buffer = [0; 1024];
        match socket.recv_from(&mut buffer) {
            Ok((length, from)) => {
                let device = devices.iter().find(|d| IpAddr::V4(d.ip) == from.ip());
                if let (Some(device), Some(reply)) = (device, PollReply::read(&buffer[..length])) {
                    let searching = network.searching.load(Ordering::Relaxed);
                    device.heard(reply, searching, Instant::now());
                }
            }
            // Windows reports a reset when a device is there but does not speak Art-Net.
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock
                        | ErrorKind::TimedOut
                        | ErrorKind::Interrupted
                        | ErrorKind::ConnectionReset
                ) => {}
            Err(_) => {
                self.socket = None;
                thread::sleep(TICK);
            }
        }
    }

    fn ask(&mut self, network: &Network, devices: &[Arc<Device>]) {
        // Listening would take packets away from a visualizer on this computer, because both use
        // the same port.
        if devices.is_empty() || devices.iter().any(|d| is_this_computer(d.ip)) {
            self.socket = None;
        } else if self.socket.is_none() {
            self.socket = listening_socket(network.ports.artnet).ok();
        }
        network
            .hears_devices
            .store(self.socket.is_some(), Ordering::Relaxed);
        let networks = networks().unwrap_or_default();
        for device in devices {
            *lock(&device.outside) = outside(device.ip, &networks);
            device.asked.store(true, Ordering::Relaxed);
            if let Some(socket) = &self.socket {
                // Asked directly instead of by broadcast, so that firewalls let the answer in.
                // A failure shows up as a missing answer.
                let _ = socket.send_to(&art_poll(), (device.ip, network.ports.artnet));
            }
        }
    }
}

/// Devices always answer to the Art-Net port, which other lighting software may be using too.
fn listening_socket(port: u16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    socket.set_read_timeout(Some(TICK))?;
    socket.bind(&SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port).into())?;
    Ok(socket.into())
}

pub struct ArtNetOutput {
    network: Arc<Network>,
    device: Arc<Device>,
    show_universe: u16,
    port_address: u16,
    sequence: Arc<AtomicU8>,
    /// Why the last frame could not be sent.
    problem: Option<String>,
}

impl ArtNetOutput {
    pub fn new(network: Arc<Network>, show_universe: u16, ip: Ipv4Addr, port_address: u16) -> Self {
        let device = shared(
            &network.devices,
            |d| d.ip == ip,
            || Device::new(ip, Instant::now()),
        );
        let sequence = lock(&device.sequences)
            .entry(port_address)
            .or_default()
            .clone();
        Self {
            network,
            device,
            show_universe,
            port_address,
            sequence,
            problem: None,
        }
    }
}

impl DmxOutput for ArtNetOutput {
    fn label(&self) -> String {
        format!("Art-Net {} universe {}", self.device.ip, self.port_address)
    }

    fn universe(&self) -> u16 {
        self.show_universe
    }

    fn send(&mut self, data: &Universe) {
        // 0 would tell the receiver to ignore packet order, so count from 1 to 255.
        let sequence = self.sequence.load(Ordering::Relaxed) % 255 + 1;
        self.sequence.store(sequence, Ordering::Relaxed);
        let packet = art_dmx(sequence, self.port_address, data);
        let target = SocketAddrV4::new(self.device.ip, self.network.ports.artnet);
        self.problem = send(&self.network.direct, &packet, target)
            .err()
            .map(|e| explain(&e, &self.device.ip.to_string()));
    }

    fn status(&self) -> OutputHealth {
        if let Some(problem) = &self.problem {
            return OutputHealth::new(OutputState::Error, problem);
        }
        if !self.network.hears_devices.load(Ordering::Relaxed) {
            return OutputHealth::new(
                OutputState::Sending,
                "Sending. Hertz cannot check whether the device receives it.",
            );
        }
        self.device.status(self.port_address, Instant::now())
    }
}

/// Builds an ArtDmx packet carrying one full universe.
fn art_dmx(sequence: u8, port_address: u16, data: &Universe) -> [u8; HEADER + 512] {
    let mut packet = [0; HEADER + 512];
    start(&mut packet, OP_DMX);
    packet[12] = sequence;
    packet[13] = 0; // physical port, informational only
    packet[14..16].copy_from_slice(&port_address.to_le_bytes());
    packet[16..18].copy_from_slice(&512u16.to_be_bytes());
    packet[HEADER..].copy_from_slice(data);
    packet
}

/// Asks for one answer, without diagnostics.
pub fn art_poll() -> [u8; 14] {
    let mut packet = [0; 14];
    start(&mut packet, OP_POLL);
    packet
}

fn start(packet: &mut [u8], op_code: u16) {
    packet[..8].copy_from_slice(b"Art-Net\0");
    packet[8..10].copy_from_slice(&op_code.to_le_bytes());
    packet[10..12].copy_from_slice(&14u16.to_be_bytes()); // protocol version
}

/// What a device says about itself in an ArtPollReply packet.
#[derive(Debug, Clone, PartialEq)]
pub struct PollReply {
    pub name: String,
    pub index: u8,
    pub universes: Vec<u16>,
}

impl PollReply {
    pub fn read(packet: &[u8]) -> Option<Self> {
        // Older devices leave out the fields at the end.
        if packet.len() < 207
            || &packet[..8] != b"Art-Net\0"
            || packet[8..10] != OP_POLL_REPLY.to_le_bytes()
        {
            return None;
        }
        let text = |bytes: &[u8]| {
            let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
            let text = String::from_utf8_lossy(&bytes[..end]);
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            text.trim().to_owned()
        };
        let names = [text(&packet[26..44]), text(&packet[44..108])];
        let base = u16::from(packet[18] & 0x7f) << 8 | u16::from(packet[19] & 0x0f) << 4;
        let (types, addresses) = (&packet[174..178], &packet[190..194]);
        Some(Self {
            name: names
                .into_iter()
                .find(|name| !name.is_empty())
                .unwrap_or_else(|| "The device".into()),
            index: packet.get(211).copied().unwrap_or_default(),
            universes: types
                .iter()
                .zip(addresses)
                .filter(|(kind, _)| *kind & 0x80 != 0)
                .map(|(_, address)| base | u16::from(address & 0x0f))
                .collect(),
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An answer from a device with one port.
    pub fn reply(name: &str, port_type: u8, port_address: u16) -> Vec<u8> {
        let mut packet = vec![0; 239];
        start(&mut packet, OP_POLL_REPLY);
        packet[26..26 + name.len()].copy_from_slice(name.as_bytes());
        packet[18] = (port_address >> 8) as u8;
        packet[19] = (port_address >> 4 & 0x0f) as u8;
        packet[174] = port_type;
        packet[190] = (port_address & 0x0f) as u8;
        packet
    }

    #[test]
    fn dmx_packet_matches_the_artnet_layout() {
        let mut data = [0; 512];
        data[0] = 255;
        data[511] = 7;
        let packet = art_dmx(9, 0x0123, &data);
        assert_eq!(
            &packet[..18],
            b"Art-Net\0\x00\x50\x00\x0e\x09\x00\x23\x01\x02\x00"
        );
        assert_eq!((packet[18], packet[529], packet.len()), (255, 7, 530));
        assert_eq!(&art_poll(), b"Art-Net\0\x00\x20\x00\x0e\x00\x00");
    }

    #[test]
    fn answers_are_read_and_nonsense_is_ignored() {
        let packet = reply("CR011R", 0x80, 0x0123);
        let expected = PollReply {
            name: "CR011R".into(),
            index: 0,
            universes: vec![0x0123],
        };
        assert_eq!(PollReply::read(&packet), Some(expected));
        assert!(PollReply::read(&packet[..207]).is_some());
        assert_eq!(PollReply::read(&packet[..206]), None);
        assert_eq!(PollReply::read(&art_dmx(1, 0, &[0; 512])), None);
        assert_eq!(PollReply::read(&[]), None);
        assert_eq!(
            PollReply::read(&reply("", 0x40, 0)).unwrap().name,
            "The device"
        );
    }

    #[test]
    fn status_follows_what_the_device_answers() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let device = Device::new(Ipv4Addr::new(2, 0, 0, 10), start);
        let state = |port_address, seconds| {
            let health = device.status(port_address, at(seconds));
            (health.state, health.message)
        };
        assert_eq!(state(0, 1).0, OutputState::Connecting);
        assert_eq!(state(0, 5).0, OutputState::Warning);

        let hear = |packet: &[u8], seconds| {
            device.heard(PollReply::read(packet).unwrap(), false, at(seconds));
        };
        hear(&reply("CR011R", 0x80, 3), 6);
        assert_eq!(
            state(3, 7),
            (OutputState::Sending, "CR011R answers.".into())
        );
        let (wrong, message) = state(0, 7);
        assert_eq!(wrong, OutputState::Warning);
        assert!(message.contains("set to Art-Net universe 3."), "{message}");

        // The device is switched to its other mode, and later unplugged.
        hear(&reply("CR011R", 0x40, 3), 8);
        let (mode, message) = state(3, 9);
        assert_eq!(mode, OutputState::Warning);
        assert!(message.contains("Check its mode"), "{message}");
        let (lost, message) = state(3, 18);
        assert_eq!(lost, OutputState::Warning);
        assert!(message.contains("No answer from 2.0.0.10"), "{message}");
        *lock(&device.outside) = Some("Wrong network.".into());
        assert!(state(3, 18).1.ends_with("Wrong network."));
        assert!(!state(3, 9).1.contains("Wrong network."));

        // Its answer to a search does not mean that DMX arrives. Its answer through a router does.
        let answer = PollReply::read(&reply("CR011R", 0x80, 3)).unwrap();
        device.heard(answer.clone(), true, at(19));
        assert_eq!(state(3, 20).0, OutputState::Warning);
        device.heard(answer, false, at(19));
        assert_eq!(state(3, 20).0, OutputState::Sending);
    }

    #[test]
    fn a_large_device_lists_its_universes_in_several_answers() {
        let now = Instant::now();
        let device = Device::new(Ipv4Addr::new(2, 0, 0, 10), now);
        for (index, universe) in [(1, 0), (2, 1)] {
            let mut packet = reply("Node", 0x80, universe);
            packet[211] = index;
            device.heard(PollReply::read(&packet).unwrap(), false, now);
        }
        for universe in [0, 1] {
            assert_eq!(device.status(universe, now).state, OutputState::Sending);
        }
    }
}
