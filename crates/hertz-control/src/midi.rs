use hertz_model::{EncoderSteps, MidiAddress};

/// The highest value of a fine, 14-bit control.
pub const MAX_FINE: u16 = 0x3FFF;

/// The messages controllers use. Channels are 1 to 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// A released note has velocity 0.
    Note {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    Cc {
        channel: u8,
        controller: u8,
        value: u8,
    },
    PitchBend {
        channel: u8,
        value: u16,
    },
}

impl Message {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let &[status, first, second] = bytes else {
            return None;
        };
        if first > 127 || second > 127 {
            return None;
        }
        let channel = (status & 0x0F) + 1;
        match status & 0xF0 {
            0x80 => Some(Self::Note {
                channel,
                note: first,
                velocity: 0,
            }),
            0x90 => Some(Self::Note {
                channel,
                note: first,
                velocity: second,
            }),
            0xB0 => Some(Self::Cc {
                channel,
                controller: first,
                value: second,
            }),
            0xE0 => Some(Self::PitchBend {
                channel,
                value: join(second, first),
            }),
            _ => None,
        }
    }
}

pub fn join(high: u8, low: u8) -> u16 {
    u16::from(high) << 7 | u16::from(low)
}

/// Messages that show a value from 0 to `MAX_FINE` on a control.
pub fn show(address: MidiAddress, value: u16) -> Vec<[u8; 3]> {
    let (high, low) = ((value >> 7) as u8, (value & 0x7F) as u8);
    match address {
        MidiAddress::Note { channel, note } => vec![[0x90 | (channel - 1), note, high]],
        MidiAddress::Cc {
            channel,
            controller,
        } => vec![[0xB0 | (channel - 1), controller, high]],
        MidiAddress::Cc14 {
            channel,
            controller,
        } => vec![
            [0xB0 | (channel - 1), controller, high],
            [0xB0 | (channel - 1), controller + 32, low],
        ],
        MidiAddress::PitchBend { channel } => vec![[0xE0 | (channel - 1), low, high]],
    }
}

/// How many steps an endless knob turned. Up is positive.
pub fn steps(value: u8, kind: EncoderSteps) -> i32 {
    let value = i32::from(value);
    match kind {
        EncoderSteps::TwosComplement if value > 64 => value - 128,
        EncoderSteps::TwosComplement => value,
        EncoderSteps::Offset => value - 64,
        EncoderSteps::SignBit if value > 64 => 64 - value,
        EncoderSteps::SignBit => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_messages_controllers_send() {
        let note = |velocity| {
            Some(Message::Note {
                channel: 10,
                note: 60,
                velocity,
            })
        };
        assert_eq!(Message::parse(&[0x99, 60, 100]), note(100));
        assert_eq!(Message::parse(&[0x99, 60, 0]), note(0));
        assert_eq!(Message::parse(&[0x89, 60, 64]), note(0));
        assert_eq!(
            Message::parse(&[0xE0, 0x7F, 0x7F]),
            Some(Message::PitchBend {
                channel: 1,
                value: MAX_FINE
            })
        );
        // Clock, pressure, system exclusive, and data that is cut short or damaged.
        for bytes in [
            &[0xF8][..],
            &[0xA0, 1, 2],
            &[0xF0, 1, 2, 0xF7],
            &[0x90, 60],
            &[0xB0, 200, 1],
            &[],
        ] {
            assert_eq!(Message::parse(bytes), None);
        }
    }

    #[test]
    fn what_is_shown_reads_back_as_the_same_value() {
        for value in 0..=127u8 {
            let level = f32::from(value) / 127.0;
            let fine = (level * f32::from(MAX_FINE)).round() as u16;
            let address = MidiAddress::Cc {
                channel: 3,
                controller: 7,
            };
            assert_eq!(show(address, fine), [[0xB2, 7, value]]);
        }
        let bend = show(MidiAddress::PitchBend { channel: 1 }, 5000);
        assert_eq!(
            Message::parse(&bend[0]),
            Some(Message::PitchBend {
                channel: 1,
                value: 5000
            })
        );
    }

    #[test]
    fn knob_steps_have_a_direction() {
        use EncoderSteps::*;
        for (kind, up, down) in [(TwosComplement, 1, 127), (Offset, 65, 63), (SignBit, 1, 65)] {
            assert_eq!((steps(up, kind), steps(down, kind)), (1, -1));
        }
    }
}
