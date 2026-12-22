use crate::midi::Message;
use hertz_model::{Control, ControlKind, EncoderSteps, MidiAddress};
use serde::Serialize;
use std::collections::HashMap;

/// A fader must move this far, out of 127, before it counts. A light touch is not enough.
const FADER_TRAVEL: u8 = 24;
const FADER_MESSAGES: usize = 4;
/// Same for a fine fader, out of 16383.
const FINE_TRAVEL: u16 = 512;

/// How far learning has come.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LearnStep {
    /// Press a button or key, or move a fader or knob.
    Waiting,
    /// An endless knob was found. Turn it the other way too.
    TurnBack,
    Learned {
        control: Control,
    },
}

/// Finds out which control the user touches, and what kind it is, from the messages it sends.
#[derive(Default)]
pub struct Learner {
    pressed: Option<(String, MidiAddress)>,
    /// Lowest and highest value of each pitch bend fader.
    bends: HashMap<(String, u8), (u16, u16)>,
    values: HashMap<(String, u8, u8), Vec<u8>>,
    /// The controller number of the last message, to recognise fine faders.
    last: Option<(String, u8, u8)>,
}

enum Guess {
    Unsure,
    Button,
    Fader,
    /// An endless knob that was turned one way only, which leaves two possible kinds.
    HalfKnob,
    Knob(EncoderSteps),
}

impl Learner {
    /// Returns the next step, or nothing when the message changes nothing.
    pub fn hear(&mut self, device: &str, message: Message) -> Option<LearnStep> {
        let learned = |address, kind| {
            Some(LearnStep::Learned {
                control: Control::Midi {
                    device: device.to_owned(),
                    address,
                    kind,
                },
            })
        };
        match message {
            // A button counts when it is released. Motor faders also send a note when touched,
            // and this gives the movement time to arrive first.
            Message::Note {
                channel,
                note,
                velocity,
            } => {
                let address = MidiAddress::Note { channel, note };
                let button = (device.to_owned(), address);
                if velocity > 0 {
                    self.pressed = Some(button);
                    None
                } else if self.pressed.as_ref() == Some(&button) {
                    learned(address, ControlKind::Button)
                } else {
                    None
                }
            }
            Message::PitchBend { channel, value } => {
                let (low, high) = self
                    .bends
                    .entry((device.to_owned(), channel))
                    .or_insert((value, value));
                *low = value.min(*low);
                *high = value.max(*high);
                if *high - *low >= FINE_TRAVEL {
                    learned(MidiAddress::PitchBend { channel }, ControlKind::Fader)
                } else {
                    None
                }
            }
            Message::Cc {
                channel,
                controller,
                value,
            } => {
                let place = (device.to_owned(), channel, controller);
                let last = self.last.replace(place.clone());
                // A fine fader sends its second half right after the first, 32 numbers higher.
                if let Some(first) = controller.checked_sub(32).filter(|c| *c < 32) {
                    if last == Some((device.to_owned(), channel, first)) {
                        let address = MidiAddress::Cc14 {
                            channel,
                            controller: first,
                        };
                        return learned(address, ControlKind::Fader);
                    }
                }
                let values = self.values.entry(place).or_default();
                values.push(value);
                let kind = match guess(values) {
                    Guess::Unsure => return None,
                    Guess::HalfKnob => return Some(LearnStep::TurnBack),
                    Guess::Button => ControlKind::Button,
                    Guess::Fader => ControlKind::Fader,
                    Guess::Knob(steps) => ControlKind::Encoder { steps },
                };
                let address = MidiAddress::Cc {
                    channel,
                    controller,
                };
                learned(address, kind)
            }
        }
    }
}

/// Faders send a new position each time. Endless knobs send the same small steps over and over,
/// around 0, 64 and 127.
fn guess(values: &[u8]) -> Guess {
    if let [.., pressed, 0] = values {
        if *pressed >= 64 && values.iter().all(|v| v == pressed || *v == 0) {
            return Guess::Button;
        }
    }
    let differs = |test: fn(u8) -> bool| {
        values
            .windows(2)
            .any(|pair| test(pair[0].abs_diff(pair[1])))
    };
    let resting = values.iter().any(|v| *v == 0 || *v == 64);
    if !resting && (differs(|d| d == 0) || differs(|d| d > 96)) {
        let any = |range: std::ops::RangeInclusive<u8>| values.iter().any(|v| range.contains(v));
        let seen = (any(1..=32), any(33..=63), any(65..=96), any(97..=127));
        match seen {
            (true, false, false, true) => return Guess::Knob(EncoderSteps::TwosComplement),
            (false, true, true, false) => return Guess::Knob(EncoderSteps::Offset),
            (true, false, true, false) => return Guess::Knob(EncoderSteps::SignBit),
            (true, false, false, false)
            | (false, true, false, false)
            | (false, false, true, false)
            | (false, false, false, true) => return Guess::HalfKnob,
            _ => {}
        }
    }
    let low = values.iter().min().copied().unwrap_or(0);
    let high = values.iter().max().copied().unwrap_or(0);
    if values.len() >= FADER_MESSAGES && high - low >= FADER_TRAVEL {
        return Guess::Fader;
    }
    Guess::Unsure
}

#[cfg(test)]
mod tests {
    use super::*;

    const CC: MidiAddress = MidiAddress::Cc {
        channel: 1,
        controller: 7,
    };

    /// Feeds messages until something is learned. Also says whether the other direction was asked.
    fn learn(messages: &[Message]) -> (Option<(MidiAddress, ControlKind)>, bool) {
        let mut learner = Learner::default();
        let mut asked = false;
        for message in messages {
            match learner.hear("Pad", *message) {
                Some(LearnStep::Learned {
                    control:
                        Control::Midi {
                            device,
                            address,
                            kind,
                        },
                }) => {
                    assert_eq!(device, "Pad");
                    return (Some((address, kind)), asked);
                }
                Some(LearnStep::TurnBack) => asked = true,
                _ => {}
            }
        }
        (None, asked)
    }

    fn cc(controller: u8, value: u8) -> Message {
        Message::Cc {
            channel: 1,
            controller,
            value,
        }
    }

    fn ccs(values: &[u8]) -> Vec<Message> {
        values.iter().map(|v| cc(7, *v)).collect()
    }

    fn note(note: u8, velocity: u8) -> Message {
        Message::Note {
            channel: 1,
            note,
            velocity,
        }
    }

    #[test]
    fn a_button_is_learned_when_released() {
        let address = MidiAddress::Note {
            channel: 1,
            note: 5,
        };
        assert_eq!(learn(&[note(5, 90)]).0, None);
        // The release of a button that was already down does not count.
        assert_eq!(learn(&[note(4, 0), note(5, 90)]).0, None);
        assert_eq!(
            learn(&[note(5, 90), note(5, 0)]).0,
            Some((address, ControlKind::Button))
        );
        for values in [&[127, 0][..], &[0, 127, 0], &[100, 0]] {
            assert_eq!(learn(&ccs(values)).0, Some((CC, ControlKind::Button)));
        }
    }

    #[test]
    fn a_fader_must_move_and_may_jitter() {
        for values in [
            &[10, 14, 20, 29, 40][..],
            &[127, 120, 111, 100],
            &[0, 5, 9, 9, 15, 25],
            &[60, 62, 64, 64, 70, 80, 90],
        ] {
            assert_eq!(
                learn(&ccs(values)),
                (Some((CC, ControlKind::Fader)), false),
                "{values:?}"
            );
        }
        assert_eq!(learn(&ccs(&[50, 51, 52, 51, 50])).0, None);
    }

    #[test]
    fn an_endless_knob_is_learned_from_both_directions() {
        for (values, steps) in [
            (&[1, 1, 127][..], EncoderSteps::TwosComplement),
            (&[127, 127, 126, 1], EncoderSteps::TwosComplement),
            (&[1, 127], EncoderSteps::TwosComplement),
            (&[65, 65, 63], EncoderSteps::Offset),
            (&[1, 2, 2, 65], EncoderSteps::SignBit),
        ] {
            assert_eq!(
                learn(&ccs(values)).0,
                Some((CC, ControlKind::Encoder { steps })),
                "{values:?}"
            );
        }
        assert_eq!(learn(&ccs(&[1, 1, 1])), (None, true));
    }

    #[test]
    fn fine_and_motor_faders_are_recognised() {
        assert_eq!(
            learn(&[cc(7, 64), cc(39, 12)]).0,
            Some((
                MidiAddress::Cc14 {
                    channel: 1,
                    controller: 7
                },
                ControlKind::Fader
            ))
        );
        let bend = |value| Message::PitchBend { channel: 3, value };
        // Touching a motor fader sends a note first.
        assert_eq!(
            learn(&[note(104, 127), bend(100), bend(3000), note(104, 0)]).0,
            Some((MidiAddress::PitchBend { channel: 3 }, ControlKind::Fader))
        );
    }
}
