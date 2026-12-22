//! sACN output, which is the short name for ANSI E1.31.

use crate::network::{alive, explain, send, shared, Network};
use hertz_model::{DmxOutput, OutputHealth, OutputState, Universe};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const SACN_PORT: u16 = 5568;
pub const MAX_SACN_UNIVERSE: u16 = 63999;
pub const MAX_PRIORITY: u8 = 200;
pub const DISCOVERY_EVERY: Duration = Duration::from_secs(10);
const DISCOVERY_UNIVERSE: u16 = 64214;
const UNIVERSES_PER_PAGE: usize = 512;

/// Values that stay the same are sent this many times, and then only as often as `KEEP_ALIVE`.
const REPEATS: u8 = 3;
/// The standard asks for 800 to 1000 ms. The next frame can be up to 25 ms later than this.
const KEEP_ALIVE: Duration = Duration::from_millis(800);

const SOURCE_NAME: &str = "Hertz";
const ROOT_DATA: u32 = 4;
const ROOT_EXTENDED: u32 = 8;
const STREAM_TERMINATED: u8 = 0x40;
const DATA_HEADER: usize = 126;
const DISCOVERY_HEADER: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    /// Every device on the network with this address of ours, or on all networks.
    Multicast(Option<Ipv4Addr>),
    Device(Ipv4Addr),
}

/// One universe on its way to one destination. Outputs share it while the settings are replaced,
/// so devices see one unbroken stream.
pub struct Stream {
    network: Arc<Network>,
    universe: u16,
    destination: Destination,
    sequence: AtomicU8,
    /// The last priority used, which the end of the stream repeats.
    priority: AtomicU8,
}

impl Stream {
    pub fn is_multicast(&self) -> bool {
        matches!(self.destination, Destination::Multicast(_))
    }

    fn covers(&self, address: Ipv4Addr) -> bool {
        match self.destination {
            Destination::Multicast(only) => only.is_none_or(|only| only == address),
            Destination::Device(_) => false,
        }
    }

    /// Returns false when the network was too busy to take the packet.
    fn send(&self, data: &Universe, priority: u8, options: u8) -> Result<bool, OutputHealth> {
        self.priority.store(priority, Ordering::Relaxed);
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        let packet = data_packet(
            self.network.sender,
            self.universe,
            priority,
            sequence,
            options,
            data,
        );
        let error = |message| OutputHealth::new(OutputState::Error, message);
        let port = self.network.ports.sacn;
        let only = match self.destination {
            Destination::Device(ip) => {
                return send(&self.network.direct, &packet, SocketAddrV4::new(ip, port))
                    .map_err(|e| error(explain(&e, &ip.to_string())));
            }
            Destination::Multicast(only) => only,
        };
        let target = SocketAddrV4::new(group(self.universe), port);
        let (mut reached, mut all_sent, mut failure) = (false, true, None);
        for route in self.network.routes().iter() {
            if self.covers(route.address) {
                match route.send(&packet, target) {
                    Ok(sent) => {
                        reached = true;
                        all_sent &= sent;
                    }
                    Err(e) => failure = Some(e),
                }
            }
        }
        match (reached, failure, only) {
            // One dead network, such as an unused adapter, does not matter while another works.
            (true, _, _) => Ok(all_sent),
            (false, Some(e), _) => Err(error(explain(&e, "the network"))),
            (false, None, Some(address)) => Err(error(format!(
                "This computer no longer has the address {address}. Connect that network, or \
                 choose another one for this output."
            ))),
            (false, None, None) => Err(OutputHealth::new(
                OutputState::Connecting,
                "Waiting for this computer to connect to a network.",
            )),
        }
    }

    /// Tells every network which universes Hertz sends there.
    pub fn announce(network: &Network) {
        let streams = alive(&network.streams);
        let target = SocketAddrV4::new(group(DISCOVERY_UNIVERSE), network.ports.sacn);
        for route in network.routes().iter() {
            let here = streams.iter().filter(|s| s.covers(route.address));
            let mut universes: Vec<_> = here.map(|s| s.universe).collect();
            universes.sort_unstable();
            universes.dedup();
            for packet in discovery_packets(network.sender, &universes) {
                // The next announcement tries again.
                let _ = route.send(&packet, target);
            }
        }
    }
}

impl Drop for Stream {
    /// Without this, devices would wait for 2.5 seconds before they notice the end.
    fn drop(&mut self) {
        let priority = self.priority.load(Ordering::Relaxed);
        for _ in 0..3 {
            let _ = self.send(&[0; 512], priority, STREAM_TERMINATED);
        }
    }
}

pub struct SacnOutput {
    stream: Arc<Stream>,
    show_universe: u16,
    priority: u8,
    last: Option<Sent>,
    /// Why the last frame could not be sent.
    problem: Option<OutputHealth>,
}

struct Sent {
    data: Universe,
    times: u8,
    at: Instant,
}

impl SacnOutput {
    pub fn new(
        network: Arc<Network>,
        show_universe: u16,
        universe: u16,
        destination: Destination,
        priority: u8,
    ) -> Self {
        let stream = shared(
            &network.streams,
            |s: &Stream| (s.universe, s.destination) == (universe, destination),
            || Stream {
                network: network.clone(),
                universe,
                destination,
                sequence: AtomicU8::new(0),
                priority: AtomicU8::new(priority),
            },
        );
        Self {
            stream,
            show_universe,
            priority,
            last: None,
            problem: None,
        }
    }

    fn send_at(&mut self, data: &Universe, now: Instant) {
        let times = match &self.last {
            Some(last) if last.data == *data => {
                if last.times >= REPEATS && now < last.at + KEEP_ALIVE {
                    return;
                }
                last.times.saturating_add(1)
            }
            _ => 1,
        };
        match self.stream.send(data, self.priority, 0) {
            Ok(sent) => {
                self.problem = None;
                if sent {
                    self.last = Some(Sent {
                        data: *data,
                        times,
                        at: now,
                    });
                }
            }
            Err(problem) => {
                self.problem = Some(problem);
                // Devices need the values at once when the network is back.
                self.last = None;
            }
        }
    }
}

impl DmxOutput for SacnOutput {
    fn label(&self) -> String {
        let universe = self.stream.universe;
        match self.stream.destination {
            Destination::Multicast(_) => format!("sACN universe {universe}"),
            Destination::Device(ip) => format!("sACN {ip} universe {universe}"),
        }
    }

    fn target(&self) -> String {
        // The label leaves out the network of a multicast.
        let Stream {
            universe,
            destination,
            ..
        } = &*self.stream;
        format!("sACN {destination:?} {universe}")
    }

    fn universe(&self) -> u16 {
        self.show_universe
    }

    fn send(&mut self, data: &Universe) {
        self.send_at(data, Instant::now());
    }

    fn status(&self) -> OutputHealth {
        self.problem.clone().unwrap_or_else(|| {
            OutputHealth::new(
                OutputState::Sending,
                "Sending. sACN devices do not report whether they receive it.",
            )
        })
    }
}

/// The multicast address that carries a universe.
fn group(universe: u16) -> Ipv4Addr {
    let [high, low] = universe.to_be_bytes();
    Ipv4Addr::new(239, 255, high, low)
}

fn data_packet(
    sender: Uuid,
    universe: u16,
    priority: u8,
    sequence: u8,
    options: u8,
    data: &Universe,
) -> [u8; DATA_HEADER + 512] {
    let mut packet = [0; DATA_HEADER + 512];
    start(&mut packet, sender, ROOT_DATA);
    packet[108] = priority;
    // 109 to 110: no synchronization universe.
    packet[111] = sequence;
    packet[112] = options;
    packet[113..115].copy_from_slice(&universe.to_be_bytes());
    layer(&mut packet, 115);
    packet[117] = 2; // set property
    packet[118] = 0xa1; // two-byte addresses, one byte per value
    packet[121..123].copy_from_slice(&1u16.to_be_bytes()); // address step
    packet[123..125].copy_from_slice(&513u16.to_be_bytes()); // start code and channels
    packet[DATA_HEADER..].copy_from_slice(data);
    packet
}

/// `universes` must be sorted.
fn discovery_packets(sender: Uuid, universes: &[u16]) -> Vec<Vec<u8>> {
    let pages = universes.chunks(UNIVERSES_PER_PAGE);
    let last = pages.len().saturating_sub(1) as u8;
    pages
        .enumerate()
        .map(|(page, universes)| {
            let mut packet = vec![0; DISCOVERY_HEADER + universes.len() * 2];
            start(&mut packet, sender, ROOT_EXTENDED);
            layer(&mut packet, 112);
            packet[114..118].copy_from_slice(&1u32.to_be_bytes()); // universe list
            packet[118] = page as u8;
            packet[119] = last;
            for (bytes, universe) in packet[DISCOVERY_HEADER..].chunks_mut(2).zip(universes) {
                bytes.copy_from_slice(&universe.to_be_bytes());
            }
            packet
        })
        .collect()
}

/// The part that data and discovery packets have in common.
fn start(packet: &mut [u8], sender: Uuid, kind: u32) {
    packet[..2].copy_from_slice(&0x0010u16.to_be_bytes()); // preamble size
    packet[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    layer(packet, 16);
    packet[18..22].copy_from_slice(&kind.to_be_bytes());
    packet[22..38].copy_from_slice(sender.as_bytes());
    layer(packet, 38);
    // Both kinds of packet happen to use 2 here.
    packet[40..44].copy_from_slice(&2u32.to_be_bytes());
    packet[44..44 + SOURCE_NAME.len()].copy_from_slice(SOURCE_NAME.as_bytes());
}

/// Every layer reaches to the end of the packet and begins with its own length.
fn layer(packet: &mut [u8], at: usize) {
    let length = 0x7000 | (packet.len() - at) as u16;
    packet[at..at + 2].copy_from_slice(&length.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Ports;
    use std::net::UdpSocket;

    #[test]
    fn data_packet_matches_the_standard() {
        let mut data = [0; 512];
        (data[0], data[511]) = (255, 7);
        let sender = Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
        let packet = data_packet(sender, 0x1234, 150, 9, STREAM_TERMINATED, &data);
        assert_eq!(packet.len(), 638);
        assert_eq!(&packet[..16], b"\0\x10\0\0ASC-E1.17\0\0\0");
        assert_eq!(packet[16..22], [0x72, 0x6e, 0, 0, 0, 4]);
        assert_eq!(packet[22..38], *sender.as_bytes());
        assert_eq!(packet[38..44], [0x72, 0x58, 0, 0, 0, 2]);
        assert_eq!(&packet[44..50], b"Hertz\0");
        assert_eq!(packet[108..115], [150, 0, 0, 9, 0x40, 0x12, 0x34]);
        assert_eq!(packet[115..126], [0x72, 0x0b, 2, 0xa1, 0, 0, 0, 1, 2, 1, 0]);
        assert_eq!((packet[126], packet[637]), (255, 7));
        assert_eq!(group(0x1234), Ipv4Addr::new(239, 255, 0x12, 0x34));
    }

    #[test]
    fn long_universe_lists_are_split_into_pages() {
        assert!(discovery_packets(Uuid::nil(), &[]).is_empty());
        let universes: Vec<u16> = (1..=513).collect();
        let packets = discovery_packets(Uuid::nil(), &universes);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].len(), 1144);
        assert_eq!(packets[0][16..22], [0x74, 0x68, 0, 0, 0, 8]);
        assert_eq!(packets[0][112..122], [0x74, 0x08, 0, 0, 0, 1, 0, 1, 0, 1]);
        assert_eq!(packets[1][112..], [0x70, 0x0a, 0, 0, 0, 1, 1, 1, 2, 1]);
    }

    #[test]
    fn values_that_stay_the_same_are_repeated_less_often() {
        let device = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        device
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let port = device.local_addr().unwrap().port();
        let network = Network::start(
            Uuid::nil(),
            Ports {
                artnet: port,
                sacn: port,
            },
        )
        .unwrap();
        let destination = Destination::Device(Ipv4Addr::LOCALHOST);
        let mut output = SacnOutput::new(network, 1, 1, destination, 100);
        let start = Instant::now();
        let mut arrived = |value: u8, milliseconds: &[u64]| {
            for at in milliseconds {
                output.send_at(&[value; 512], start + Duration::from_millis(*at));
            }
            let mut buffer = [0; 1000];
            std::iter::from_fn(|| device.recv(&mut buffer).ok()).count()
        };
        assert_eq!(arrived(1, &[0, 25, 50, 75, 100, 825]), 3);
        assert_eq!(arrived(1, &[850, 875, 1625]), 1);
        assert_eq!(arrived(1, &[1650, 1675]), 1);
        assert_eq!(arrived(2, &[1700, 1725]), 2);
    }
}
