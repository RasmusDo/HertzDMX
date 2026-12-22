//! The PRO DJ LINK messages that Hertz reads, and the only one it sends. The layouts come from
//! https://djl-analysis.deepsymmetry.org and were compared with recordings of an XDJ-AZ.

use std::net::Ipv4Addr;

const MAGIC: &[u8; 10] = b"Qspt1WmJOL";
const KIND: usize = 0x0a;
/// A pitch of 0%.
const NORMAL_PITCH: f32 = 0x10_0000 as f32;
const NAME_LENGTH: usize = 20;

/// Each kind of message has its own port, and the same number means different things on each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Port {
    Announce,
    Beat,
    Status,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Packet {
    /// Every device sends this about every two seconds.
    Hello {
        number: u8,
        name: String,
    },
    /// Another device already uses this number.
    NumberTaken {
        number: u8,
    },
    /// Sent at the moment of the beat. `beat` counts from 1 to 4.
    Beat {
        deck: u8,
        bpm: f32,
        beat: u8,
    },
    Position {
        deck: u8,
        ms: u32,
        length_ms: u32,
    },
    Status {
        deck: u8,
        status: Status,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Status {
    pub playing: bool,
    pub master: bool,
    pub on_air: bool,
    /// Includes the tempo slider. Empty without a track.
    pub bpm: Option<f32>,
    /// How fast the track plays. 1 without any change by the tempo slider.
    pub pitch: f32,
    pub track: Option<TrackId>,
}

/// Where a track comes from, which another player may share over the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackId {
    pub player: u8,
    /// Such as 3 for USB.
    pub slot: u8,
    /// Such as 1 for tracks that rekordbox prepared.
    pub kind: u8,
    /// The number of the track in the rekordbox library.
    pub id: u32,
}

/// Returns `None` for everything that Hertz has no use for, including damaged messages.
pub fn parse(port: Port, bytes: &[u8]) -> Option<Packet> {
    if !bytes.starts_with(MAGIC) {
        return None;
    }
    match (port, *bytes.get(KIND)?) {
        (Port::Announce, 0x06) => Some(Packet::Hello {
            number: *bytes.get(0x24)?,
            name: name(bytes.get(0x0c..0x0c + NAME_LENGTH)?),
        }),
        (Port::Announce, 0x08) => Some(Packet::NumberTaken {
            number: *bytes.get(0x24)?,
        }),
        (Port::Beat, 0x28) => Some(Packet::Beat {
            deck: *bytes.get(0x21)?,
            bpm: tempo(bytes, 0x5a, 0x54)?,
            beat: Some(*bytes.get(0x5c)?).filter(|beat| (1..=4).contains(beat))?,
        }),
        (Port::Beat, 0x0b) => Some(Packet::Position {
            deck: *bytes.get(0x21)?,
            ms: long(bytes, 0x28)?,
            length_ms: long(bytes, 0x24)?.saturating_mul(1000),
        }),
        (Port::Status, 0x0a) => {
            let flags = *bytes.get(0x89)?;
            let track = TrackId {
                player: *bytes.get(0x28)?,
                slot: *bytes.get(0x29)?,
                kind: *bytes.get(0x2a)?,
                id: long(bytes, 0x2c)?,
            };
            Some(Packet::Status {
                deck: *bytes.get(0x21)?,
                status: Status {
                    playing: flags & 0x40 != 0,
                    master: flags & 0x20 != 0,
                    on_air: flags & 0x08 != 0,
                    bpm: tempo(bytes, 0x92, 0x8c),
                    pitch: pitch(bytes, 0x8c)?,
                    track: Some(track).filter(|track| track.id != 0),
                },
            })
        }
        _ => None,
    }
}

/// Tells the players that Hertz is there, as an extra player. Without it, they do not send their
/// status and position.
pub fn hello(number: u8, mac: [u8; 6], ip: Ipv4Addr) -> Vec<u8> {
    const NAME: &[u8] = b"Hertz";
    let mut packet = MAGIC.to_vec();
    packet.extend([0x06, 0x00]);
    packet.extend(NAME);
    packet.resize(0x0c + NAME_LENGTH, 0);
    // The length of the message is in the third and fourth byte.
    packet.extend([0x01, 0x02, 0x00, 0x36, number, 0x01]);
    packet.extend(mac);
    packet.extend(ip.octets());
    packet.extend([0x02, 0x00, 0x00, 0x00, 0x01, 0x64]);
    packet
}

fn name(bytes: &[u8]) -> String {
    let text = bytes.split(|byte| *byte == 0).next().unwrap_or_default();
    String::from_utf8_lossy(text).trim().into()
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

fn pitch(bytes: &[u8], at: usize) -> Option<f32> {
    Some(long(bytes, at)? as f32 / NORMAL_PITCH)
}

/// The tempo of the track, changed by the pitch.
fn tempo(bytes: &[u8], bpm: usize, pitch_at: usize) -> Option<f32> {
    let bpm = u16::from_be_bytes(bytes.get(bpm..bpm + 2)?.try_into().ok()?);
    let tempo = f32::from(bpm) / 100.0 * pitch(bytes, pitch_at)?;
    (bpm != u16::MAX && tempo > 0.0).then_some(tempo)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    // Recorded from an XDJ-AZ in PRO DJ LINK mode. `[00xN]` stands for N zero bytes.
    pub const HELLO: &str =
        "5173707431576d4a4f4c060058444a2d415a[00x14]010300360102000000000000c0a832ae040000000180";
    pub const BEAT: &str = "5173707431576d4a4f4c2858444a2d415a[00x14]010001003c000001ad0000035a00000506000006b300000bb800000d65ffffffffffffffffffffffffffffffffffffffffffffffff00100000000036b002000001";
    pub const POSITION: &str =
        "5173707431576d4a4f4c0b58444a2d415a[00x14]02000100180000016d00008d94[00x14]0578";
    pub const PLAYING: &str = "5173707431576d4a4f4c0a58444a2d415a[00x14]010801045c0100010001030100000007af00000001000000050000005e[00x11]06[00x32]01000604[00x15]03312e3234000000000000000400ecfffa00100000800036b0800036b000100000000901ff0000002f000004[00x15]016c[00x9]10000000100000000000001ff3[00x11]0103010101[00x27]0203010201[00x21]05000006b200000148005914000000000001[00x40]05937336b00000080000010100000008000001[00x12]0100000001ff71000000000000004e20[00x8]01000000000000010102000200010000000007af000000050000005e[00x11]0100000006[00x589]0101010101[00x27]0101010101[00x58]04040004000000000000001b020301020100000000000000010101010100000000000000";
    pub const IDLE: &str = "5173707431576d4a4f4c0a58444a2d415a[00x14]010802045c02[00x67]010004040000000400000004[00x8]312e323400000000000000030080fffa001083127fffffff7fffffff00000000000000ffffffffff01ff[00x16]016c[00x9]108312[00x8]1ff3[00x69]07[00x10]6c000000000001[00x48]01640001000000000164[00x13]01[00x751]04040404000000000000001b[00x24]";
    const ON_AIR: &str = "5173707431576d4a4f4c0358444a2d415a[00x14]010321001101[00x16]";
    /// What the test sent when the XDJ-AZ answered. The name was longer than Hertz.
    const ANNOUNCED: &str = "5173707431576d4a4f4c0600686572747a2d74657374[00x10]010200360701000000000000c0a83268020000000164";

    pub fn bytes(recorded: &str) -> Vec<u8> {
        let hex = |text: &str| -> Vec<u8> {
            let digits = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
            (0..text.len()).step_by(2).map(digits).collect()
        };
        let mut parts = recorded.split('[');
        let mut bytes = hex(parts.next().unwrap());
        for part in parts {
            let (zeros, rest) = part.split_once(']').unwrap();
            let count: usize = zeros.strip_prefix("00x").unwrap().parse().unwrap();
            bytes.resize(bytes.len() + count, 0);
            bytes.extend(hex(rest));
        }
        bytes
    }

    #[test]
    fn recorded_messages_are_understood() {
        let hello = Packet::Hello {
            number: 1,
            name: "XDJ-AZ".into(),
        };
        assert_eq!(parse(Port::Announce, &bytes(HELLO)), Some(hello));
        let beat = Packet::Beat {
            deck: 1,
            bpm: 140.0,
            beat: 2,
        };
        assert_eq!(parse(Port::Beat, &bytes(BEAT)), Some(beat));
        let position = Packet::Position {
            deck: 1,
            ms: 36_244,
            length_ms: 365_000,
        };
        assert_eq!(parse(Port::Beat, &bytes(POSITION)), Some(position));
        let playing = Packet::Status {
            deck: 1,
            status: Status {
                playing: true,
                master: true,
                on_air: true,
                bpm: Some(140.0),
                pitch: 1.0,
                track: Some(TrackId {
                    player: 1,
                    slot: 3,
                    kind: 1,
                    id: 1967,
                }),
            },
        };
        assert_eq!(parse(Port::Status, &bytes(PLAYING)), Some(playing));
        let idle = Packet::Status {
            deck: 2,
            status: Status {
                playing: false,
                master: false,
                on_air: false,
                bpm: None,
                pitch: 1_082_130.0 / NORMAL_PITCH,
                track: None,
            },
        };
        assert_eq!(parse(Port::Status, &bytes(IDLE)), Some(idle));
        assert_eq!(parse(Port::Beat, &bytes(ON_AIR)), None);
    }

    #[test]
    fn the_tempo_slider_changes_the_tempo() {
        let mut beat = bytes(BEAT);
        // +5%.
        beat[0x54..0x58].copy_from_slice(&0x10_cccd_u32.to_be_bytes());
        let Some(Packet::Beat { bpm, .. }) = parse(Port::Beat, &beat) else {
            panic!("not a beat");
        };
        assert!((bpm - 147.0).abs() < 0.001, "{bpm}");
    }

    #[test]
    fn damaged_messages_are_ignored() {
        for (port, whole) in [
            (Port::Announce, HELLO),
            (Port::Beat, BEAT),
            (Port::Beat, POSITION),
            (Port::Status, PLAYING),
        ] {
            let whole = bytes(whole);
            for length in 0..whole.len() {
                // Only must not panic. Some fields at the end are not used.
                let _ = parse(port, &whole[..length]);
            }
            let mut other = whole;
            other[0] = b'X';
            assert_eq!(parse(port, &other), None);
        }
    }

    #[test]
    fn the_announcement_is_the_one_the_xdj_az_answered() {
        let mac = [0; 6];
        let mut recorded = bytes(ANNOUNCED);
        recorded[0x0c..0x20].fill(0);
        recorded[0x0c..0x11].copy_from_slice(b"Hertz");
        assert_eq!(hello(7, mac, [192, 168, 50, 104].into()), recorded);
    }
}
