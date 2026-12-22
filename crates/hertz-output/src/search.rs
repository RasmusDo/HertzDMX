//! Finds Art-Net devices, also those that are set to an address on another network.

use crate::artnet::{art_poll, PollReply};
use crate::network::{explain, NetworkInfo};
use serde::Serialize;
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddrV4, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

/// A device has 3 seconds to answer.
pub const WAIT: Duration = Duration::from_millis(3200);
/// The question is repeated once, in case it got lost.
const ASK_AGAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub devices: Vec<FoundDevice>,
    /// What to do when a device is missing from the list.
    pub advice: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundDevice {
    pub name: String,
    pub ip: Ipv4Addr,
    /// Art-Net universes that the device turns into DMX.
    pub universes: Vec<u16>,
    /// Whether its address is on one of this computer's networks.
    pub reachable: bool,
    /// Why DMX would not get through, and what to change.
    pub problem: Option<String>,
}

struct Listener<'a> {
    network: &'a NetworkInfo,
    socket: UdpSocket,
}

/// Asks all networks and collects the answers until `wait` is over. `heard` gets every answer.
pub fn search(
    networks: &[NetworkInfo],
    listen_port: u16,
    device_port: u16,
    wait: Duration,
    mut heard: impl FnMut(Ipv4Addr, &PollReply),
) -> Result<Found, String> {
    if networks.is_empty() {
        return Err("This computer is not connected to a network.".into());
    }
    let (mut asking, mut listening) = (Vec::new(), Vec::new());
    let (mut port_taken, mut failure) = (false, None);
    for network in networks {
        // Listening on the address of the network gets the answers even while an output or other
        // lighting software listens on the same port. It also leaves DMX alone that goes to a
        // visualizer at 127.0.0.1.
        let socket = listen(network, network.address, listen_port).or_else(|_| {
            port_taken = true;
            // Some devices answer to the port that asked.
            listen(network, network.address, 0)
        });
        match socket {
            Ok(socket) => asking.push(Listener { network, socket }),
            Err(e) => failure = Some(e),
        }
        // Older devices answer to everyone. Windows gives those answers to the socket above.
        if cfg!(unix) {
            let everyone = [Some(Ipv4Addr::BROADCAST), network.broadcast];
            let sockets = everyone
                .into_iter()
                .flatten()
                .filter_map(|address| listen(network, address, listen_port).ok());
            listening.extend(sockets.map(|socket| Listener { network, socket }));
        }
    }

    let mut asked = false;
    let mut ask = || {
        for Listener { network, socket } in &asking {
            // The first one also reaches devices whose address is on another network.
            for target in [Some(Ipv4Addr::BROADCAST), network.broadcast]
                .into_iter()
                .flatten()
            {
                match socket.send_to(&art_poll(), (target, device_port)) {
                    Ok(_) => asked = true,
                    Err(e) => failure = Some(e),
                }
            }
        }
    };
    ask();
    let start = Instant::now();
    let mut again = Some(start + ASK_AGAIN);
    let mut answers = Answers::default();
    while start.elapsed() < wait {
        if again.is_some_and(|at| Instant::now() >= at) {
            again = None;
            ask();
        }
        for Listener { network, socket } in asking.iter().chain(&listening) {
            let mut buffer = [0; 1024];
            // An error only means that nothing is waiting here.
            while let Ok((length, from)) = socket.recv_from(&mut buffer) {
                if let (IpAddr::V4(ip), Some(reply)) =
                    (from.ip(), PollReply::read(&buffer[..length]))
                {
                    heard(ip, &reply);
                    answers.add(ip, reply, network);
                }
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    if let (false, Some(e)) = (asked, failure) {
        return Err(explain(&e, "the network"));
    }
    Ok(Found {
        advice: advice(networks, port_taken),
        devices: answers.devices(networks),
    })
}

fn listen(network: &NetworkInfo, address: Ipv4Addr, port: u16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    socket.set_broadcast(true)?;
    socket.set_reuse_address(true)?;
    #[cfg(unix)]
    socket.set_reuse_port(true)?;
    // Windows chooses the network by the address. Others need to be told.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if let Some(index) = network.index {
        socket.bind_device_by_index_v4(std::num::NonZeroU32::new(index))?;
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = network;
    socket.bind(&SocketAddrV4::new(address, port).into())?;
    Ok(socket.into())
}

#[derive(Default)]
struct Answers<'a>(BTreeMap<Ipv4Addr, Answer<'a>>);

struct Answer<'a> {
    name: String,
    /// Large devices list their universes in several answers, by index.
    universes: BTreeMap<u8, Vec<u16>>,
    network: &'a NetworkInfo,
}

impl<'a> Answers<'a> {
    fn add(&mut self, ip: Ipv4Addr, reply: PollReply, network: &'a NetworkInfo) {
        let answer = self.0.entry(ip).or_insert_with(|| Answer {
            name: reply.name,
            universes: BTreeMap::new(),
            network,
        });
        answer.universes.insert(reply.index, reply.universes);
    }

    /// Devices that work come first.
    fn devices(self, networks: &[NetworkInfo]) -> Vec<FoundDevice> {
        let device = |(ip, answer): (Ipv4Addr, Answer)| {
            let mut universes: Vec<_> = answer.universes.into_values().flatten().collect();
            universes.sort_unstable();
            universes.dedup();
            let here = answer.network;
            let reachable = networks.iter().any(|n| n.contains(ip));
            let problem = if !reachable {
                Some(format!(
                    "Its address does not match this computer, which has {}. {}",
                    here.address,
                    matching(here)
                ))
            } else if universes.is_empty() {
                Some("It is not set to turn Art-Net into DMX. Check its mode.".into())
            } else {
                None
            };
            FoundDevice {
                name: answer.name,
                ip,
                universes,
                reachable,
                problem,
            }
        };
        let mut devices: Vec<_> = self.0.into_iter().map(device).collect();
        devices.sort_by_key(|device| device.problem.is_some());
        devices
    }
}

fn advice(networks: &[NetworkInfo], port_taken: bool) -> String {
    let other_software = if port_taken {
        "Another program uses the Art-Net port, so close other lighting software and search again. "
    } else {
        ""
    };
    format!(
        "{other_software}Check that the device is on and connected to the same router or switch as \
         this computer, which has {}. A firewall can hide devices, so allow Hertz there. You can \
         always type the address shown on the device.",
        addresses(networks)
    )
}

/// Advice for an address that is on none of this computer's networks.
pub fn outside(ip: Ipv4Addr, networks: &[NetworkInfo]) -> Option<String> {
    if networks.is_empty() || ip.is_loopback() || networks.iter().any(|n| n.contains(ip)) {
        return None;
    }
    let change = match networks {
        [network] => matching(network),
        _ => "Set the device to an address on one of these networks.".into(),
    };
    Some(format!(
        "That address does not match this computer, which has {}. {change}",
        addresses(networks)
    ))
}

fn addresses(networks: &[NetworkInfo]) -> String {
    let list: Vec<_> = networks
        .iter()
        .map(|n| match networks.len() {
            1 => n.address.to_string(),
            _ => format!("{} ({})", n.address, n.name),
        })
        .collect();
    list.join(", ")
}

/// How to bring a device to a network.
fn matching(network: &NetworkInfo) -> String {
    let (address, mask) = (network.address.octets(), network.mask.octets());
    // The last number always has to differ from this computer.
    let part = |i: usize| match i == 3 || mask[i] == 0 {
        true => "x".to_owned(),
        false => address[i].to_string(),
    };
    format!(
        "On the device, set the address to {} with a number for x that nothing else uses, and the \
         subnet mask to {}.",
        [0, 1, 2, 3].map(part).join("."),
        network.mask
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artnet::tests::reply;

    fn network(address: [u8; 4], mask: [u8; 4]) -> NetworkInfo {
        NetworkInfo {
            name: "Ethernet".into(),
            address: address.into(),
            mask: mask.into(),
            broadcast: None,
            index: None,
        }
    }

    fn answer(name: &str, port_type: u8, universe: u16, index: u8) -> PollReply {
        let mut packet = reply(name, port_type, universe);
        packet[211] = index;
        PollReply::read(&packet).unwrap()
    }

    #[test]
    fn devices_are_listed_once_with_what_to_change() {
        let home = network([192, 168, 50, 104], [255, 255, 255, 0]);
        let networks = [home];
        let mut answers = Answers::default();
        for (ip, reply) in [
            ([10, 201, 6, 100], answer("CR011R", 0x80, 0, 0)),
            ([192, 168, 50, 20], answer("Console", 0x40, 0, 0)),
            ([192, 168, 50, 30], answer("Node", 0x80, 5, 2)),
            ([192, 168, 50, 30], answer("Node", 0x80, 4, 1)),
            ([192, 168, 50, 30], answer("Node", 0x80, 4, 1)),
        ] {
            answers.add(ip.into(), reply, &networks[0]);
        }
        let devices = answers.devices(&networks);
        let list: Vec<_> = devices.iter().map(|d| (&*d.name, d.reachable)).collect();
        assert_eq!(list, [("Node", true), ("CR011R", false), ("Console", true)]);
        assert_eq!(
            (&devices[0].universes, &devices[0].problem),
            (&vec![4, 5], &None)
        );
        let problem = devices[1].problem.as_ref().unwrap();
        assert!(problem.contains("which has 192.168.50.104."), "{problem}");
        assert!(problem.contains("192.168.50.x"), "{problem}");
        assert!(problem.contains("255.255.255.0"), "{problem}");
        assert!(devices[2].problem.as_ref().unwrap().contains("mode"));
    }

    #[test]
    fn a_wrong_address_is_explained() {
        let home = network([192, 168, 50, 104], [255, 255, 255, 0]);
        let show = network([2, 0, 0, 5], [255, 0, 0, 0]);
        let node = Ipv4Addr::new(10, 201, 6, 100);
        let advice = outside(node, std::slice::from_ref(&home)).unwrap();
        assert!(advice.contains("192.168.50.x"), "{advice}");
        assert!(matching(&show).contains("2.x.x.x"));
        let both = [home, show];
        let advice = outside(node, &both).unwrap();
        assert!(
            advice.contains("192.168.50.104 (Ethernet), 2.0.0.5"),
            "{advice}"
        );
        for fine in [[192, 168, 50, 240], [2, 9, 9, 9], [127, 0, 0, 1]] {
            assert_eq!(outside(fine.into(), &both), None);
        }
        assert_eq!(outside(node, &[]), None);
    }

    #[test]
    fn a_device_is_asked_and_its_answer_heard() {
        let device = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        device
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let port = device.local_addr().unwrap().port();
        let answering = thread::spawn(move || {
            let mut buffer = [0; 100];
            let (length, from) = device.recv_from(&mut buffer).unwrap();
            device.send_to(&reply("CR011R", 0x80, 3), from).unwrap();
            buffer[..length].to_vec()
        });
        let mut here = network([127, 0, 0, 1], [255, 0, 0, 0]);
        // Stands in for everyone on the network.
        here.broadcast = Some(Ipv4Addr::LOCALHOST);
        let mut heard = Vec::new();
        let wait = Duration::from_millis(500);
        let found = search(&[here], 0, port, wait, |ip, _| heard.push(ip)).unwrap();
        assert_eq!(answering.join().unwrap(), art_poll());
        assert_eq!(heard, [Ipv4Addr::LOCALHOST]);
        assert_eq!(
            found.devices,
            [FoundDevice {
                name: "CR011R".into(),
                ip: Ipv4Addr::LOCALHOST,
                universes: vec![3],
                reachable: true,
                problem: None,
            }]
        );
    }

    #[test]
    fn without_a_network_the_search_says_so() {
        assert!(search(&[], 0, 1, WAIT, |_, _| {}).is_err());
    }
}
