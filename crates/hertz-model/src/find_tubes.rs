//! Finds the white tube in strobes that also have colours. Files describe it only as a dimmer, and
//! then a dimmer for the whole light would light the tube on top of every colour.
//!
//! The tube becomes a zone that only gives white light, where the dimmer is the white. A colour for
//! the whole light then turns it off, and it can flash while the other zones keep their colours.

use crate::{Attribute, Channel, FixtureProfile, Mode, Pixel};

impl FixtureProfile {
    /// Only for new imports. In a show that has the light already, it would change what looks do.
    pub fn find_tubes(&mut self) {
        let named = self.name.to_lowercase().contains("strobe");
        if self.is_laser() || !(named || self.categories.iter().any(|c| c == "Strobe")) {
            return;
        }
        self.modes.iter_mut().for_each(Mode::find_tubes);
    }
}

/// True for the channels of a strobe that say they are for its tube, called the beam.
fn is_beam(channel: &Channel) -> bool {
    let named = [
        "Beam Intensity",
        "Beam Dimmer",
        "Beam Duration",
        "Beam Rate",
    ];
    channel.pixel.is_none() && named.contains(&channel.label.as_str())
}

impl Mode {
    fn find_tubes(&mut self) {
        if !self.channels.iter().any(|c| c.attribute == Attribute::Red) {
            return;
        }
        let dims = |c: &Channel| c.attribute == Attribute::Dimmer;
        let split = self.channels.iter().any(|c| dims(c) && !is_beam(c))
            && self.channels.iter().any(|c| dims(c) && is_beam(c))
            // The fine byte of a dimmer does not say which one it belongs to.
            && !self.channels.iter().any(|c| dims(c) && c.fine > 0);
        if split {
            self.split_off_the_beam();
        }

        let zones = self.zones().into_iter().filter(|zone| {
            let lamps = |a: &Attribute| {
                a.is_colour()
                    || a.is_filter()
                    || matches!(a, Attribute::ColourWheel | Attribute::ColourPreset)
            };
            zone.dimmer && !zone.resting.keys().any(lamps)
        });
        let tubes: Vec<u16> = zones.map(|zone| zone.number - 1).collect();
        if tubes.is_empty() || !self.zones().iter().any(|zone| zone.mixes) {
            return;
        }
        for channel in &mut self.channels {
            if channel.pixel.is_some_and(|pixel| tubes.contains(&pixel)) && dims(channel) {
                channel.attribute = Attribute::White;
                let levels = channel.ranges.iter_mut().filter_map(|r| r.level.as_mut());
                levels
                    .filter(|level| level.attribute == Attribute::Dimmer)
                    .for_each(|level| level.attribute = Attribute::White);
            }
        }
        self.set_safe_defaults();
        for channel in &mut self.channels {
            let tube = channel.pixel.is_some_and(|pixel| tubes.contains(&pixel));
            if tube && channel.attribute == Attribute::White {
                // The dimmer of the zone keeps it dark.
                channel.default = 1.0;
            }
        }
    }

    /// Makes a zone of the beam, behind the others if there are any.
    fn split_off_the_beam(&mut self) {
        let alone = self.pixels.is_empty();
        let (left, right) = self.sides(|p| (p.x, p.width));
        let (top, bottom) = self.sides(|p| (p.y, p.height));
        let beam = self.pixels.len() as u16;
        self.pixels.push(Pixel {
            label: "Beam".into(),
            x: (left + right) / 2.0,
            y: (top + bottom) / 2.0,
            width: right - left,
            height: 1.0,
            apart: true,
        });
        if alone {
            self.pixels.push(Pixel {
                label: "Plate".into(),
                y: 1.0,
                ..Pixel::default()
            });
        }
        for channel in &mut self.channels {
            let lights = channel.attribute == Attribute::Dimmer || channel.attribute.is_colour();
            if is_beam(channel) {
                channel.pixel = Some(beam);
            } else if alone && lights {
                channel.pixel = Some(beam + 1);
            }
        }
    }

    fn sides(&self, side: fn(&Pixel) -> (f32, f32)) -> (f32, f32) {
        let ends = self.pixels.iter().map(side);
        ends.map(|(middle, size)| (middle - size / 2.0, middle + size / 2.0))
            .reduce(|(low, high), (from, to)| (low.min(from), high.max(to)))
            .unwrap_or((-0.5, 0.5))
    }
}
