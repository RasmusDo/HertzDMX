//! What a light can do, and how attribute values become DMX.

use crate::UNIVERSE_SIZE;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// What a channel does. Shows store values by attribute, never by channel number, so a fixture
/// can be moved or swapped without rebuilding the show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Attribute {
    Dimmer,
    /// 0.0 is closed and dark, 1.0 is open.
    Shutter,
    /// 0.0 is steady light. Above that, slow to fast.
    Strobe,
    Red,
    Green,
    Blue,
    White,
    WarmWhite,
    ColdWhite,
    Amber,
    Uv,
    Lime,
    Indigo,
    /// Cyan, magenta and yellow lamps, which add light. Most lights have the filters below instead.
    AddCyan,
    AddMagenta,
    AddYellow,
    /// Cyan, magenta and yellow are filters: 0.0 lets all light through.
    Cyan,
    Magenta,
    Yellow,
    ColourTemperature,
    ColourWheel,
    ColourWheel2,
    /// Built-in colours and colour programs chosen by value.
    ColourPreset,
    Pan,
    Tilt,
    /// Position and size of the second pattern of a laser.
    Pan2,
    Tilt2,
    PanRotation,
    TiltRotation,
    PanTiltSpeed,
    Zoom,
    Zoom2,
    Focus,
    Iris,
    Frost,
    Gobo,
    Gobo2,
    GoboRotation,
    GoboRotation2,
    Prism,
    PrismRotation,
    /// Built-in programs.
    Effect,
    EffectSpeed,
    SoundSensitivity,
    Fog,
    /// Reset, lamp and other settings of the light itself.
    Control,
    /// Takes up an address and always sends its default.
    Unused,
    /// Anything else. The channel's label says what it is.
    #[serde(untagged)]
    Other(OtherId),
}

/// Written as "other1", "other2" and so on, so that attributes can be keys in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct OtherId(pub u8);

impl Serialize for OtherId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("other{}", self.0))
    }
}

impl<'de> Deserialize<'de> for OtherId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.strip_prefix("other")
            .and_then(|number| number.parse().ok())
            .map(Self)
            .ok_or_else(|| de::Error::custom(format!("unknown attribute \"{text}\"")))
    }
}

impl Attribute {
    /// A colour that adds light.
    pub fn is_colour(self) -> bool {
        self.rgb().is_some()
    }

    /// A colour filter that removes light.
    pub fn is_filter(self) -> bool {
        matches!(self, Self::Cyan | Self::Magenta | Self::Yellow)
    }

    /// False when a value between two others means something else, so a fade must jump.
    pub fn fades(self) -> bool {
        self.is_colour()
            || self.is_filter()
            || matches!(
                self,
                Self::Dimmer
                    | Self::ColourTemperature
                    | Self::Pan
                    | Self::Tilt
                    | Self::Pan2
                    | Self::Tilt2
                    | Self::PanRotation
                    | Self::TiltRotation
                    | Self::Zoom
                    | Self::Zoom2
                    | Self::Focus
                    | Self::Iris
                    | Self::Frost
                    | Self::GoboRotation
                    | Self::GoboRotation2
                    | Self::PrismRotation
                    | Self::Fog
            )
    }

    /// White light of any kind.
    pub fn is_white(self) -> bool {
        matches!(self, Self::White | Self::WarmWhite | Self::ColdWhite)
    }

    /// Roughly how a colour looks on screen.
    fn rgb(self) -> Option<[f32; 3]> {
        Some(match self {
            Self::Red => [1.0, 0.0, 0.0],
            Self::Green => [0.0, 1.0, 0.0],
            Self::Blue => [0.0, 0.0, 1.0],
            Self::White | Self::ColdWhite => [1.0, 1.0, 1.0],
            Self::WarmWhite => [1.0, 0.8, 0.6],
            Self::Amber => [1.0, 0.6, 0.0],
            Self::Uv => [0.4, 0.0, 1.0],
            Self::Lime => [0.7, 1.0, 0.0],
            Self::Indigo => [0.3, 0.0, 1.0],
            Self::AddCyan => [0.0, 1.0, 1.0],
            Self::AddMagenta => [1.0, 0.0, 1.0],
            Self::AddYellow => [1.0, 1.0, 0.0],
            _ => return None,
        })
    }

    /// Resting value when nothing else is known.
    fn rest(self) -> f32 {
        match self {
            Self::Shutter => 1.0,
            Self::Pan | Self::Tilt | Self::Pan2 | Self::Tilt2 => 0.5,
            _ => 0.0,
        }
    }

    /// Value that makes a light easy to find, or nothing if the value should stay.
    fn highlight(self) -> Option<f32> {
        match self {
            Self::Dimmer
            | Self::Shutter
            | Self::Red
            | Self::Green
            | Self::Blue
            | Self::White
            | Self::WarmWhite
            | Self::ColdWhite => Some(1.0),
            Self::Strobe
            | Self::Amber
            | Self::Uv
            | Self::Lime
            | Self::Indigo
            | Self::AddCyan
            | Self::AddMagenta
            | Self::AddYellow
            | Self::Cyan
            | Self::Magenta
            | Self::Yellow
            | Self::ColourPreset
            | Self::Effect
            | Self::Prism
            | Self::Frost => Some(0.0),
            _ => None,
        }
    }
}

/// Attribute values from 0.0 to 1.0.
pub type Values = BTreeMap<Attribute, f32>;

/// One DMX slot of a mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub attribute: Attribute,
    /// 0 for a normal channel, 1 for the low byte of a 16-bit value, 2 for the third byte of a
    /// 24-bit value.
    #[serde(default)]
    pub fine: u8,
    /// Resting value of the attribute from 0.0 to 1.0.
    #[serde(default)]
    pub default: f32,
    /// Name in the manual, when the attribute does not say it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Replaces the usual value while the light is highlighted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<f32>,
    /// Pan, tilt or zoom angle at 0.0 and at 1.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degrees: Option<[f32; 2]>,
    /// Which of the mode's pixels this channel belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<Range>,
    /// What this slot does instead, depending on the value of another slot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Alternative>,
}

/// Part of a channel, as printed in the light's manual. Values are 0 to 255, also for channels
/// with fine bytes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Range {
    pub from: u8,
    pub to: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// Set when the range controls an attribute smoothly. Without it, the range is only a label
    /// and the attribute's value is the plain position on the channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    /// Colours such as "#ff0000". Two for a split colour.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<String>,
    /// Key of the gobo picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gobo: Option<String>,
    /// Flashes per second at `from` and at `to`, for a strobe with a known speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hertz: Option<[f32; 2]>,
    /// The light moves by itself here, so no limit on its size or position can hold.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moves: bool,
}

/// The attribute a range controls, with its value at each end of the range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    pub attribute: Attribute,
    pub start: f32,
    pub end: f32,
}

/// Replaces a channel while the channel at index `slot` is between `from` and `to`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alternative {
    pub slot: u16,
    pub from: u8,
    pub to: u8,
    pub channel: Channel,
}

/// A part of the light that can have its own colour. Positions are in grid units, with y down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pixel {
    pub label: String,
    /// The middle of the pixel.
    pub x: f32,
    pub y: f32,
    #[serde(skip_serializing_if = "is_one")]
    pub width: f32,
    #[serde(skip_serializing_if = "is_one")]
    pub height: f32,
    /// The dimmer that the other pixels share does not reach this one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
}

impl Default for Pixel {
    fn default() -> Self {
        Self {
            label: String::new(),
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            apart: false,
        }
    }
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub name: String,
    /// One entry per DMX slot, in order.
    pub channels: Vec<Channel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pixels: Vec<Pixel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureProfile {
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    /// Other names to find this light by, such as the brand it is also sold under.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    pub modes: Vec<Mode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

/// Where a profile came from. It stays with the profile inside project files, as credit to the
/// people who made it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Source {
    pub library: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub licence: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
}

impl FixtureProfile {
    pub fn is_laser(&self) -> bool {
        self.categories.iter().any(|c| c == "Laser")
    }

    /// A laser shows nothing until someone turns it on, even when it has a shutter but no dimmer.
    pub fn start_dark(&mut self) {
        for mode in &mut self.modes {
            if mode.channels.iter().any(is_whole_dimmer) {
                continue;
            }
            let shutters = mode.channels.iter_mut();
            shutters
                .filter(|c| c.attribute == Attribute::Shutter)
                .for_each(|c| c.default = 0.0);
        }
    }

    /// Makes a version of `old` that the user changed safe to use, with a light that stays dark until
    /// its dimmer is raised. What did not change keeps its resting value.
    pub fn settle_changes(&mut self, old: &Self) {
        for (mode, old) in self.modes.iter_mut().zip(&old.modes) {
            if mode.channels == old.channels && mode.pixels == old.pixels {
                continue;
            }
            let before = mode.clone();
            mode.set_safe_defaults();
            let dimmers = |mode: &Mode| -> Vec<_> {
                let channels = mode.channels.iter().enumerate();
                let dimmers = channels.filter(|(_, c)| c.attribute == Attribute::Dimmer);
                dimmers.map(|(slot, c)| (slot, c.pixel)).collect()
            };
            let same_dimmers = dimmers(mode) == dimmers(old);
            for ((slot, channel), old) in before.channels.iter().enumerate().zip(&old.channels) {
                let apart = channel.pixel.and_then(|p| mode.pixels.get(usize::from(p)));
                let alone = same_dimmers || apart.is_some_and(|pixel| pixel.apart);
                if alone && channel.attribute == old.attribute && channel.pixel == old.pixel {
                    mode.channels[slot] = channel.clone();
                }
            }
        }
    }

    pub fn is_valid(&self) -> bool {
        !self.modes.is_empty() && self.modes.iter().all(Mode::is_valid)
    }
}

impl Channel {
    pub fn new(attribute: Attribute) -> Self {
        Self {
            attribute,
            fine: 0,
            default: attribute.rest(),
            label: String::new(),
            highlight: None,
            degrees: None,
            pixel: None,
            ranges: Vec::new(),
            alternatives: Vec::new(),
        }
    }

    fn levels(&self) -> impl Iterator<Item = (&Range, Level)> {
        self.ranges.iter().filter_map(|r| Some((r, r.level?)))
    }

    /// The attributes this channel controls by itself, starting with the main one.
    pub(crate) fn attributes(&self) -> impl Iterator<Item = Attribute> + '_ {
        std::iter::once(self.attribute)
            .chain(self.levels().map(|(_, level)| level.attribute))
            .filter(|a| *a != Attribute::Unused)
    }

    /// Adds the resting value of everything this channel controls, unless it is there already.
    pub(crate) fn add_defaults(&self, values: &mut Values) {
        for attribute in self.attributes() {
            let value = if attribute == self.attribute {
                self.default
            } else {
                attribute.rest()
            };
            values.entry(attribute).or_insert(value);
        }
    }

    /// Where the channel should be, from 0.0 to 1.0.
    fn position(&self, values: &Values) -> f32 {
        let main = values.get(&self.attribute).copied().unwrap_or(self.default);
        // A closed light stays dark, even when its strobe shares the channel.
        let dark = matches!(self.attribute, Attribute::Dimmer | Attribute::Shutter) && main <= 0.0;
        let raised = self
            .levels()
            .map(|(_, level)| level.attribute)
            .filter(|a| *a != self.attribute && !dark)
            .find_map(|a| Some((a, *values.get(&a).filter(|v| **v > 0.0)?)));
        let (attribute, value) = raised.unwrap_or((self.attribute, main));

        // Fully off uses a fixed "off" range if there is one. Everything else prefers the range
        // that moves, so a dimmer at full does not jump to a separate "full" range.
        let closest = self
            .levels()
            .filter(|(_, level)| level.attribute == attribute)
            .min_by(|(_, a), (_, b)| {
                let rank = |level: &Level| {
                    let fixed = level.start == level.end;
                    (level.distance(value), fixed != (value <= 0.0))
                };
                let ((a, a_second), (b, b_second)) = (rank(a), rank(b));
                a.total_cmp(&b).then(a_second.cmp(&b_second))
            });
        let Some((range, level)) = closest else {
            return value;
        };
        let along = if level.start == level.end {
            // Off is the very start of its range, which is 0 on most lights.
            f32::from(value > 0.0) / 2.0
        } else {
            ((value - level.start) / (level.end - level.start)).clamp(0.0, 1.0)
        };
        let (from, to) = (f32::from(range.from), f32::from(range.to));
        let byte = from + along * (to - from);
        // Fixed ranges use a whole step, so rounding can never leave the range.
        let byte = if level.start == level.end {
            byte.floor()
        } else {
            byte
        };
        byte / 255.0
    }

    pub(crate) fn resting_byte(&self) -> u8 {
        (self.position(&Values::new()) * 255.0).round() as u8
    }

    fn is_valid(&self, slots: usize, pixels: usize) -> bool {
        let unit = |v: &f32| (0.0..=1.0).contains(v);
        self.fine <= 2
            && unit(&self.default)
            && self.highlight.iter().all(unit)
            && self.degrees.iter().flatten().all(|d| d.is_finite())
            && self.pixel.is_none_or(|p| usize::from(p) < pixels)
            && self.ranges.iter().all(|r| {
                r.from <= r.to && r.hertz.iter().flatten().all(|h| h.is_finite() && *h >= 0.0)
            })
            && self
                .levels()
                .all(|(_, level)| unit(&level.start) && unit(&level.end))
            && self.alternatives.iter().all(|a| {
                usize::from(a.slot) < slots && a.from <= a.to && a.channel.is_valid(slots, pixels)
            })
    }
}

impl Level {
    /// The attribute's value at a byte of the range.
    pub(crate) fn at(&self, range: &Range, byte: u8) -> f32 {
        let width = f32::from(range.to.abs_diff(range.from)).max(1.0);
        let along = f32::from(byte.saturating_sub(range.from)) / width;
        self.start + along.min(1.0) * (self.end - self.start)
    }

    fn distance(&self, value: f32) -> f32 {
        let (low, high) = (self.start.min(self.end), self.start.max(self.end));
        (low - value).max(value - high).max(0.0)
    }
}

impl Mode {
    pub fn footprint(&self) -> u16 {
        self.channels.len() as u16
    }

    pub fn has(&self, attribute: Attribute) -> bool {
        self.all_channels()
            .any(|c| c.attributes().any(|a| a == attribute))
    }

    /// Every channel, followed by everything its slot can turn into.
    pub(crate) fn all_channels(&self) -> impl Iterator<Item = &Channel> {
        let alternatives = self.channels.iter().flat_map(|c| &c.alternatives);
        self.channels.iter().chain(alternatives.map(|a| &a.channel))
    }

    pub fn is_valid(&self) -> bool {
        (1..=usize::from(UNIVERSE_SIZE)).contains(&self.channels.len())
            && self.pixels.iter().all(|p| {
                let sizes = [p.width, p.height];
                p.x.is_finite()
                    && p.y.is_finite()
                    && sizes.iter().all(|s| *s > 0.0 && s.is_finite())
            })
            && self
                .channels
                .iter()
                .all(|c| c.is_valid(self.channels.len(), self.pixels.len()))
    }

    /// A light must stay dark when it is patched, and show light when its dimmer is raised.
    pub fn set_safe_defaults(&mut self) {
        use Attribute::*;
        let white: &[Attribute] = if self.has(Red) && self.has(Green) && self.has(Blue) {
            &[Red, Green, Blue]
        } else if [White, WarmWhite, ColdWhite].iter().any(|a| self.has(*a)) {
            &[White, WarmWhite, ColdWhite]
        } else {
            &[
                Red, Green, Blue, Amber, Uv, Lime, Indigo, AddCyan, AddMagenta, AddYellow,
            ]
        };
        let behind_dimmer = white.iter().all(|a| self.is_dimmed(*a)) && self.has(Dimmer);
        let set = |channel: &mut Channel| {
            let attribute = channel.attribute;
            if attribute == Dimmer {
                channel.default = 0.0;
            } else if attribute == Shutter {
                channel.default = 1.0;
            } else if attribute.is_colour() {
                channel.default = f32::from(behind_dimmer && white.contains(&attribute));
            }
        };
        for channel in &mut self.channels {
            set(channel);
            for alternative in &mut channel.alternatives {
                set(&mut alternative.channel);
            }
        }
    }

    /// Resting value of every attribute the mode can control.
    pub fn defaults(&self) -> Values {
        let mut values = Values::new();
        for channel in self.all_channels().filter(|c| c.fine == 0) {
            channel.add_defaults(&mut values);
        }
        values
    }

    /// Changes the values so that the light is easy to find.
    pub fn highlight(&self, values: &mut Values) {
        self.highlight_in(None, values);
    }

    /// The same for the values of one zone.
    pub fn highlight_in(&self, zone: Option<u16>, values: &mut Values) {
        let pixel = zone.map(|zone| zone - 1);
        for (attribute, value) in values {
            let own = self
                .all_channels()
                .filter(|c| pixel.is_none() || c.pixel == pixel)
                .find(|c| c.attribute == *attribute && c.highlight.is_some())
                .and_then(|c| c.highlight);
            if let Some(highlight) = own.or(attribute.highlight()) {
                *value = highlight;
            }
        }
    }

    /// True if a dimmer sits in front of every channel with this attribute. A dimmer that is not
    /// always on its slot does not count.
    pub fn is_dimmed(&self, attribute: Attribute) -> bool {
        self.all_channels()
            .filter(|c| c.attributes().any(|a| a == attribute))
            .all(|colour| {
                let pixel = colour.pixel.and_then(|p| self.pixels.get(usize::from(p)));
                let apart = pixel.is_some_and(|pixel| pixel.apart);
                self.channels.iter().any(|c| {
                    (is_whole_dimmer(c) && !apart)
                        || (c.attribute == Attribute::Dimmer && c.pixel == colour.pixel)
                })
            })
    }

    /// Scales the light output. At 0.0 the light goes dark by every means it has.
    pub fn apply_master(&self, values: &mut Values, master: f32) {
        if master <= 0.0 {
            self.go_dark(values);
        }
        for (attribute, value) in values {
            match *attribute {
                Attribute::Dimmer => *value *= master,
                a if a.is_colour() && !self.is_dimmed(a) => *value *= master,
                a if a.is_filter() && !self.is_dimmed(a) => *value = 1.0 - (1.0 - *value) * master,
                _ => {}
            }
        }
    }

    /// Closes what can be closed, and stops what makes light without the dimmer.
    pub(crate) fn go_dark(&self, values: &mut Values) {
        // Programs make their own light, and many simple lights ignore the dimmer while one runs.
        // A moving head follows its dimmer, and stopping its program would move it.
        let stop_programs =
            !(self.has(Attribute::Pan) && self.channels.iter().any(is_whole_dimmer));
        for (attribute, value) in values {
            let stops = match attribute {
                Attribute::Shutter => true,
                Attribute::Effect | Attribute::ColourPreset | Attribute::Strobe => stop_programs,
                _ => false,
            };
            if stops {
                *value = 0.0;
            }
        }
    }

    /// The DMX bytes for these values, one per slot.
    pub fn encode(&self, values: &Values) -> Vec<u8> {
        self.encode_zones(values, &[])
    }

    /// The same for a light with values for each zone, in the order of its pixels.
    pub fn encode_zones(&self, light: &Values, zones: &[Values]) -> Vec<u8> {
        let values = |channel: &Channel| {
            let zone = channel
                .pixel
                .and_then(|pixel| zones.get(usize::from(pixel)));
            zone.unwrap_or(light)
        };
        let base: Vec<&Channel> = self.channels.iter().collect();
        let before = bytes(&base, values);
        if self.channels.iter().all(|c| c.alternatives.is_empty()) {
            return before;
        }
        bytes(&self.active(&before), values)
    }

    /// What each slot does while these bytes are sent.
    pub(crate) fn active(&self, sent: &[u8]) -> Vec<&Channel> {
        let channels = self.channels.iter().map(|channel| {
            let mut alternatives = channel.alternatives.iter();
            let other = alternatives.find(|a| (a.from..=a.to).contains(&sent[usize::from(a.slot)]));
            other.map_or(channel, |a| &a.channel)
        });
        channels.collect()
    }

    /// Red, green and blue from 0.0 to 1.0 as the light would look, before intensity.
    pub fn colour(&self, values: &Values) -> [f32; 3] {
        self.colour_in(None, values)
    }

    /// The same for one pixel, when its values are its own.
    pub fn colour_in(&self, pixel: Option<u16>, values: &Values) -> [f32; 3] {
        let mut light = [0.0f32; 3];
        let mut mixes = false;
        for (attribute, value) in values {
            if let Some(rgb) = attribute.rgb() {
                mixes = true;
                for (total, part) in light.iter_mut().zip(rgb) {
                    *total += part * value;
                }
            }
        }
        if !mixes {
            light = [1.0; 3];
        }
        let filters = [Attribute::Cyan, Attribute::Magenta, Attribute::Yellow]
            .map(|a| 1.0 - values.get(&a).copied().unwrap_or(0.0));
        let wheel = self.wheel_colour(pixel, values).unwrap_or([1.0; 3]);
        std::array::from_fn(|i| light[i].min(1.0) * filters[i] * wheel[i])
    }

    /// The colour a colour wheel shows, from the range its value is in.
    /// Ready-made colours count too in a light without lamps of its own for colours, because in
    /// other lights they take the place of what the lamps would show.
    fn wheel_colour(&self, pixel: Option<u16>, values: &Values) -> Option<[f32; 3]> {
        let mixes = values.keys().any(|a| a.is_colour() || a.is_filter());

        let mut result = None;
        for channel in self.channels.iter().filter(|c| {
            c.fine == 0
                && (pixel.is_none() || c.pixel == pixel)
                && (matches!(
                    c.attribute,
                    Attribute::ColourWheel | Attribute::ColourWheel2
                ) || c.attribute == Attribute::ColourPreset && !mixes)
        }) {
            let byte = (channel.position(values) * 255.0).round() as u8;
            let colour = channel
                .ranges
                .iter()
                .find(|r| (r.from..=r.to).contains(&byte))
                .and_then(|r| parse_colour(r.colours.first()?));
            if let Some(colour) = colour {
                let before = result.unwrap_or([1.0; 3]);
                result = Some(std::array::from_fn(|i| before[i] * colour[i]));
            }
        }
        result
    }
}

fn is_whole_dimmer(channel: &Channel) -> bool {
    channel.attribute == Attribute::Dimmer && channel.pixel.is_none()
}

fn parse_colour(text: &str) -> Option<[f32; 3]> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    let number = u32::from_str_radix(hex, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue].map(|c| f32::from(c) / 255.0))
}

fn bytes<'a>(channels: &[&Channel], values: impl Fn(&Channel) -> &'a Values) -> Vec<u8> {
    let same = |a: &Channel, b: &Channel| a.attribute == b.attribute && a.pixel == b.pixel;
    channels
        .iter()
        .map(|channel| {
            // Unused slots have nothing in common, even though they share an attribute.
            if channel.attribute == Attribute::Unused {
                return (channel.default * 255.0).round() as u8;
            }
            let related = channels.iter().filter(|c| same(c, channel));
            let last = related.map(|c| c.fine).max().unwrap_or(0).max(channel.fine);
            let coarse = channels.iter().find(|c| c.fine == 0 && same(c, channel));
            let source = if channel.fine == 0 {
                channel
            } else {
                coarse.unwrap_or(channel)
            };
            let steps = (1u32 << (8 * (u32::from(last) + 1))) - 1;
            let value =
                (f64::from(source.position(values(source))) * f64::from(steps)).round() as u32;
            (value >> (8 * u32::from(last - channel.fine))) as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Attribute::*;
    use super::*;

    fn mode(channels: Vec<Channel>) -> Mode {
        let mode = Mode {
            name: "Test".into(),
            channels,
            pixels: Vec::new(),
        };
        assert!(mode.is_valid());
        mode
    }

    fn range(from: u8, to: u8, attribute: Attribute, start: f32, end: f32) -> Range {
        Range {
            from,
            to,
            level: Some(Level {
                attribute,
                start,
                end,
            }),
            ..Default::default()
        }
    }

    fn with(attribute: Attribute, ranges: Vec<Range>) -> Channel {
        Channel {
            ranges,
            ..Channel::new(attribute)
        }
    }

    /// The bytes with these values set and the masters at `master`.
    fn send(mode: &Mode, set: &[(Attribute, f32)], master: f32) -> Vec<u8> {
        let mut values = mode.defaults();
        values.extend(set.iter().copied());
        mode.apply_master(&mut values, master);
        mode.encode(&values)
    }

    /// 0-7 off, 8-134 dimmer, 135-239 strobe, 240-255 full.
    fn dimmer_with_strobe() -> Mode {
        mode(vec![with(
            Dimmer,
            vec![
                range(0, 7, Dimmer, 0.0, 0.0),
                range(8, 134, Dimmer, 0.0, 1.0),
                range(135, 239, Strobe, 0.0, 1.0),
                range(240, 255, Dimmer, 1.0, 1.0),
            ],
        )])
    }

    #[test]
    fn a_dimmer_that_shares_its_channel_never_strobes_by_accident() {
        let mode = dimmer_with_strobe();
        assert_eq!(send(&mode, &[(Dimmer, 1.0)], 1.0), [134]);
        assert_eq!(send(&mode, &[(Dimmer, 1.0)], 0.8), [109]);
        for step in 0..=100 {
            let byte = send(&mode, &[(Dimmer, 1.0)], step as f32 / 100.0)[0];
            assert!(byte <= 134, "master at {step}% sent {byte}");
        }
        assert_eq!(send(&mode, &[(Dimmer, 1.0), (Strobe, 1.0)], 1.0), [239]);
        assert_eq!(send(&mode, &[(Dimmer, 1.0), (Strobe, 1.0)], 0.0), [0]);
    }

    #[test]
    fn a_shutter_opens_strobes_and_closes() {
        let mode = mode(vec![with(
            Shutter,
            vec![
                range(0, 9, Shutter, 0.0, 0.0),
                range(10, 19, Shutter, 1.0, 1.0),
                range(20, 200, Strobe, 1.0, 0.0),
            ],
        )]);
        assert_eq!(send(&mode, &[], 1.0), [14]);
        assert_eq!(send(&mode, &[(Strobe, 1.0)], 1.0), [20]);
        assert_eq!(send(&mode, &[(Strobe, 1.0)], 0.0), [0]);
    }

    #[test]
    fn fine_bytes_can_be_anywhere() {
        let fine = |attribute, fine| Channel {
            fine,
            ..Channel::new(attribute)
        };
        let mode = mode(vec![
            fine(Pan, 1),
            fine(Dimmer, 0),
            fine(Pan, 0),
            fine(Dimmer, 2),
            fine(Dimmer, 1),
            fine(Tilt, 0),
        ]);
        assert_eq!(
            send(&mode, &[(Pan, 0.25), (Dimmer, 0.5)], 1.0),
            [0x00, 0x80, 0x40, 0x00, 0x00, 128]
        );
    }

    #[test]
    fn blackout_is_dark_without_a_dimmer() {
        let cmy = mode([Cyan, Magenta, Yellow].map(Channel::new).to_vec());
        assert_eq!(send(&cmy, &[(Cyan, 0.5)], 1.0), [128, 0, 0]);
        assert_eq!(send(&cmy, &[(Cyan, 0.5)], 0.5), [191, 128, 128]);
        assert_eq!(send(&cmy, &[(Cyan, 0.5)], 0.0), [255, 255, 255]);

        let program = mode([Red, WarmWhite, Effect].map(Channel::new).to_vec());
        let set = [(Red, 1.0), (WarmWhite, 1.0), (Effect, 0.5)];
        assert_eq!(send(&program, &set, 0.5), [128, 128, 128]);
        assert_eq!(send(&program, &set, 0.0), [0, 0, 0]);
    }

    #[test]
    fn colours_outside_the_dimmed_part_are_dimmed_too() {
        let pixel = |attribute, pixel| Channel {
            pixel: Some(pixel),
            ..Channel::new(attribute)
        };
        let bar = Mode {
            name: "Bar".into(),
            channels: vec![pixel(Dimmer, 0), pixel(White, 0), pixel(Red, 1)],
            pixels: ["Middle", "Ring"]
                .map(|label| Pixel {
                    label: label.into(),
                    ..Pixel::default()
                })
                .to_vec(),
        };
        assert!(bar.is_valid());
        let set = [(Dimmer, 1.0), (White, 1.0), (Red, 1.0)];
        assert_eq!(send(&bar, &set, 0.0), [0, 255, 0]);
    }

    #[test]
    fn a_slot_changes_function_with_another_slot() {
        let mut speed = Channel::new(Dimmer);
        speed.alternatives.push(Alternative {
            slot: 0,
            from: 100,
            to: 255,
            channel: Channel::new(EffectSpeed),
        });
        let mode = mode(vec![Channel::new(Effect), speed]);
        assert!(mode.has(EffectSpeed));
        let set = [(Dimmer, 1.0), (EffectSpeed, 0.2)];
        assert_eq!(send(&mode, &set, 1.0), [0, 255]);
        let set = [(Dimmer, 1.0), (EffectSpeed, 0.2), (Effect, 0.5)];
        assert_eq!(send(&mode, &set, 1.0), [128, 51]);
    }

    #[test]
    fn unused_slots_keep_their_own_value() {
        let fixed = |default| Channel {
            default,
            ..Channel::new(Unused)
        };
        let mode = mode(vec![fixed(0.0), fixed(1.0)]);
        assert_eq!(send(&mode, &[(Unused, 0.5)], 1.0), [0, 255]);
        assert!(!mode.has(Unused) && mode.defaults().is_empty());
    }

    #[test]
    fn the_stage_shows_filters_and_wheels() {
        let slot = |from, to, colour: &str| Range {
            from,
            to,
            colours: vec![colour.into()],
            ..Default::default()
        };
        let wheel = with(
            ColourWheel,
            vec![slot(0, 9, "#ffffff"), slot(10, 19, "#ff0000")],
        );
        let mode = mode(vec![Channel::new(Magenta), wheel]);
        let mut values = mode.defaults();
        assert_eq!(mode.colour(&values), [1.0; 3]);
        values.insert(Magenta, 1.0);
        assert_eq!(mode.colour(&values), [1.0, 0.0, 1.0]);
        values.insert(ColourWheel, 15.0 / 255.0);
        assert_eq!(mode.colour(&values), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn attributes_are_json_keys_and_simple_channels_stay_short() {
        let values: Values = [(ColourWheel2, 0.5), (Other(OtherId(12)), 1.0)].into();
        let json = serde_json::to_string(&values).unwrap();
        assert_eq!(json, r#"{"colourWheel2":0.5,"other12":1.0}"#);
        assert_eq!(serde_json::from_str::<Values>(&json).unwrap(), values);
        assert!(serde_json::from_str::<Values>(r#"{"lazer":1.0}"#).is_err());

        let json = serde_json::to_string(&dimmer_with_strobe()).unwrap();
        assert_eq!(
            serde_json::from_str::<Mode>(&json).unwrap(),
            dimmer_with_strobe()
        );
        assert_eq!(
            serde_json::to_string(&Channel::new(Red)).unwrap(),
            r#"{"attribute":"red","fine":0,"default":0.0}"#
        );
    }

    #[test]
    fn broken_profiles_are_refused() {
        let broken = |change: fn(&mut Channel)| {
            let mut channel = Channel::new(Dimmer);
            change(&mut channel);
            !Mode {
                name: String::new(),
                channels: vec![channel],
                pixels: Vec::new(),
            }
            .is_valid()
        };
        assert!(broken(|c| c.default = f32::NAN));
        assert!(broken(|c| c.fine = 3));
        assert!(broken(|c| c.pixel = Some(0)));
        assert!(broken(|c| c.ranges = vec![range(9, 3, Dimmer, 0.0, 1.0)]));
        assert!(broken(|c| c.alternatives = vec![Alternative {
            slot: 1,
            from: 0,
            to: 0,
            channel: Channel::new(Red),
        }]));
    }
}
