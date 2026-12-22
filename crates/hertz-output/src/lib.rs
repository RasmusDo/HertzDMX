//! Art-Net output.

use hertz_model::{DmxOutput, Universe, MAX_UNIVERSE};
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

pub const ARTNET_PORT: u16 = 6454;
const HEADER: usize = 18;
/// Net (7 bits), subnet (4 bits) and universe (4 bits) combined.
pub const MAX_PORT_ADDRESS: u16 = 0x7fff;

/// Saved per computer, not in the project, because each computer has its own network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtNetConfig {
    pub enabled: bool,
    pub ip: Ipv4Addr,
    /// Show universe, from 1.
    pub universe: u16,
    /// The universe number set on the Art-Net device, from 0.
    pub port_address: u16,
}

impl ArtNetConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_UNIVERSE).contains(&self.universe) {
            return Err(format!("Universe must be between 1 and {MAX_UNIVERSE}."));
        }
        if self.port_address > MAX_PORT_ADDRESS {
            return Err(format!(
                "Art-Net universe must be between 0 and {MAX_PORT_ADDRESS}."
            ));
        }
        if self.ip.is_unspecified() || self.ip.is_broadcast() || self.ip.is_multicast() {
            return Err("Enter the IP address shown on the Art-Net device.".into());
        }
        Ok(())
    }
}

pub struct ArtNetOutput {
    socket: UdpSocket,
    config: ArtNetConfig,
    sequence: u8,
}

impl ArtNetOutput {
    pub fn open(config: ArtNetConfig) -> io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            config,
            sequence: 0,
        })
    }

    fn send_to(&mut self, target: SocketAddrV4, data: &Universe) -> io::Result<()> {
        // 0 would tell the receiver to ignore packet order, so count from 1 to 255.
        self.sequence = self.sequence % 255 + 1;
        let packet = art_dmx(self.sequence, self.config.port_address, data);
        match self.socket.send_to(&packet, target) {
            // The network is busy. Skipping a frame is better than delaying the show.
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(()),
            other => other.map(|_| ()),
        }
    }
}

impl DmxOutput for ArtNetOutput {
    fn label(&self) -> String {
        format!("Art-Net {}", self.config.ip)
    }

    fn universe(&self) -> u16 {
        self.config.universe
    }

    fn send(&mut self, data: &Universe) -> io::Result<()> {
        self.send_to(SocketAddrV4::new(self.config.ip, ARTNET_PORT), data)
    }
}

/// Builds an ArtDmx packet carrying one full universe.
pub fn art_dmx(sequence: u8, port_address: u16, data: &Universe) -> [u8; HEADER + 512] {
    let mut packet = [0; HEADER + 512];
    packet[..8].copy_from_slice(b"Art-Net\0");
    packet[8..10].copy_from_slice(&0x5000u16.to_le_bytes()); // OpDmx
    packet[10..12].copy_from_slice(&14u16.to_be_bytes()); // protocol version
    packet[12] = sequence;
    packet[13] = 0; // physical port, informational only
    packet[14..16].copy_from_slice(&port_address.to_le_bytes());
    packet[16..18].copy_from_slice(&512u16.to_be_bytes());
    packet[HEADER..].copy_from_slice(data);
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn packet_matches_the_artnet_layout() {
        let mut data = [0; 512];
        data[0] = 255;
        data[511] = 7;
        let packet = art_dmx(9, 0x0123, &data);
        assert_eq!(
            &packet[..18],
            &[
                b'A', b'r', b't', b'-', b'N', b'e', b't', 0, 0x00, 0x50, 0, 14, 9, 0, 0x23, 0x01,
                0x02, 0x00
            ]
        );
        assert_eq!((packet[18], packet[529], packet.len()), (255, 7, 530));
    }

    #[test]
    fn packets_arrive_and_sequence_skips_zero() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let port = receiver.local_addr().unwrap().port();
        let mut output = ArtNetOutput::open(ArtNetConfig {
            enabled: true,
            ip: Ipv4Addr::LOCALHOST,
            universe: 1,
            port_address: 0,
        })
        .unwrap();
        output.sequence = 254;
        let target = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let mut buffer = [0; 600];
        for expected in [255, 1] {
            output.send_to(target, &[42; 512]).unwrap();
            let (length, _) = receiver.recv_from(&mut buffer).unwrap();
            assert_eq!((length, buffer[12], buffer[18]), (530, expected, 42));
        }
    }
}
