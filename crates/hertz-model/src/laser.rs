//! Boundaries that a laser never crosses, whatever the show asks for.
//!
//! They work on the finished DMX values, because one channel of a laser often holds both a
//! position and a movement that would ignore any limit on the position.

use crate::{Attribute, Channel, Mode, Range};
use serde::{Deserialize, Serialize};

/// Worse than any distance, for values that no limit can hold.
const UNCONTROLLED: f32 = 10.0;
/// Forgives rounding, and is far smaller than one DMX step.
const ROUNDING: f32 = 0.0005;

/// Values from 0.0 to 1.0, as they are sent to the laser.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaserLimits {
    pub size: f32,
    pub size_direction: SizeDirection,
    pub brightness: f32,
    /// Lowest and highest.
    pub pan: [f32; 2],
    pub tilt: [f32; 2],
    /// Allows programs and movements of the laser itself, which ignore the size and the area.
    pub programs: bool,
}

/// Manuals often leave out which end of the size channel is the large one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SizeDirection {
    /// The limit holds both ways, so the size stays around the middle.
    #[default]
    Unknown,
    HigherIsLarger,
    HigherIsSmaller,
}

impl Default for LaserLimits {
    fn default() -> Self {
        Self {
            size: 0.5,
            size_direction: SizeDirection::Unknown,
            brightness: 0.5,
            pan: [0.25, 0.75],
            tilt: [0.25, 0.75],
            programs: false,
        }
    }
}

impl LaserLimits {
    pub fn is_valid(&self) -> bool {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        let area = |[low, high]: [f32; 2]| unit(low) && unit(high) && low <= high;
        unit(self.size) && unit(self.brightness) && area(self.pan) && area(self.tilt)
    }

    /// How far a value is outside the limits. 0.0 or less is inside.
    fn excess(&self, attribute: Attribute, value: f32) -> f32 {
        let outside = |[low, high]: [f32; 2]| (low - value).max(value - high);
        match attribute {
            Attribute::Zoom | Attribute::Zoom2 => match self.size_direction {
                SizeDirection::HigherIsLarger => value - self.size,
                SizeDirection::HigherIsSmaller => 1.0 - value - self.size,
                SizeDirection::Unknown => value.max(1.0 - value) - self.size,
            },
            Attribute::Pan | Attribute::Pan2 => outside(self.pan),
            Attribute::Tilt | Attribute::Tilt2 => outside(self.tilt),
            _ => 0.0,
        }
    }
}

fn is_limited(attribute: Attribute) -> bool {
    use Attribute::*;
    matches!(attribute, Zoom | Zoom2 | Pan | Pan2 | Tilt | Tilt2)
}

fn range_at(channel: &Channel, byte: u8) -> Option<&Range> {
    let mut ranges = channel.ranges.iter();
    ranges.find(|r| (r.from..=r.to).contains(&byte))
}

/// True for the part of a channel that turns the laser off.
fn is_off(range: &Range) -> bool {
    let label = range.label.to_lowercase();
    let off = ["laser off", "beam off", "light off", "blackout"];
    off.iter().any(|words| label.contains(words))
}

impl Mode {
    /// Changes every byte that would cross a limit to the nearest one that does not.
    pub fn limit(&self, bytes: &mut [u8], limits: &LaserLimits) {
        // Changing one slot can change what another slot does, so this looks again until nothing
        // changes. Slots do not depend on each other in circles, except in a damaged profile.
        for _ in 0..4 {
            let before = bytes.to_vec();
            for (slot, channel) in self.active(&before).into_iter().enumerate() {
                if channel.fine == 0 {
                    bytes[slot] = self.nearest(channel, before[slot], limits);
                }
            }
            if before == bytes {
                break;
            }
        }
        let active = self.active(bytes);
        let coarse = |fine: &Channel| {
            let mut channels = active.iter();
            channels
                .position(|c| c.fine == 0 && c.attribute == fine.attribute && c.pixel == fine.pixel)
        };
        let mut result = bytes.to_vec();
        for (slot, channel) in active.iter().enumerate().filter(|(_, c)| c.fine > 0) {
            // The fine byte reaches up to the next coarse step, which has to be allowed as well.
            let Some(main) = coarse(channel) else {
                continue;
            };
            let next = bytes[main].checked_add(1);
            if next.is_some_and(|next| self.excess(active[main], next, limits) > ROUNDING) {
                result[slot] = 0;
            }
        }
        bytes.copy_from_slice(&result);
    }

    fn nearest(&self, channel: &Channel, byte: u8, limits: &LaserLimits) -> u8 {
        let excess = |byte: u8| self.excess(channel, byte, limits).max(ROUNDING);
        let now = excess(byte);
        if now <= ROUNDING {
            return byte;
        }
        // A forbidden program has no nearest value that means the same, so the channel rests.
        let rest = channel.resting_byte();
        if now >= UNCONTROLLED && excess(rest) <= ROUNDING {
            return rest;
        }
        let best = (0..=u8::MAX).min_by(|a, b| {
            let order = excess(*a).total_cmp(&excess(*b));
            order.then(a.abs_diff(byte).cmp(&b.abs_diff(byte)))
        });
        best.filter(|best| excess(*best) < UNCONTROLLED)
            .unwrap_or(rest)
    }

    fn excess(&self, channel: &Channel, byte: u8, limits: &LaserLimits) -> f32 {
        let range = range_at(channel, byte);
        if !limits.programs && range.is_some_and(|r| r.moves) {
            return UNCONTROLLED;
        }
        let split = channel.ranges.iter().any(|r| r.level.is_some());
        let main = channel.attribute;
        let (attribute, value) = match range.and_then(|r| Some((r, r.level?))) {
            Some((range, level)) => (level.attribute, level.at(range, byte)),
            None if split => {
                // The manual does not say what the laser does here.
                return f32::from(is_limited(main) && !limits.programs) * UNCONTROLLED;
            }
            None => (main, f32::from(byte) / 255.0),
        };
        if is_limited(main) && attribute != main {
            return f32::from(!limits.programs) * UNCONTROLLED;
        }
        let lights =
            attribute == Attribute::Dimmer || (attribute.is_colour() && !self.is_dimmed(attribute));
        if lights {
            value - limits.brightness
        } else if main == Attribute::Dimmer {
            // A strobe on the dimmer channel flashes at full light.
            1.0 - limits.brightness
        } else {
            limits.excess(attribute, value)
        }
    }

    /// Turns the laser off on every channel that says how. The values must already be dark by
    /// every means that `apply_master` knows.
    pub fn switch_off(&self, bytes: &mut [u8]) {
        for (slot, channel) in self.active(bytes).into_iter().enumerate() {
            let mut off = channel.ranges.iter().filter(|r| is_off(r));
            if let Some(range) = off.next().filter(|_| channel.fine == 0) {
                bytes[slot] = range.from;
            }
        }
    }

    /// True if a channel is at a place that turns the laser off.
    pub fn is_switched_off(&self, bytes: &[u8]) -> bool {
        let channels = self.active(bytes);
        let mut slots = channels.iter().zip(bytes).filter(|(c, _)| c.fine == 0);
        slots.any(|(channel, byte)| range_at(channel, *byte).is_some_and(is_off))
    }
}
