//! Reads fixtures from the Open Fixture Library (<https://open-fixture-library.org>).
//!
//! The format is described in `docs/fixture-format.md` of that project.

use crate::draft::{finish, keep_in_reach, middle, says, value_at, Draft, DraftAlternative, OTHER};
use hertz_model::{Attribute, Channel, FixtureProfile, Level, Mode, Pixel, Range, Source};
use indexmap::IndexMap;
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub const LIBRARY: &str = "Open Fixture Library";
const LICENCE: &str = "MIT";
const MAX_PIXELS: usize = 4096;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    name: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    meta: Meta,
    #[serde(default)]
    wheels: BTreeMap<String, Wheel>,
    #[serde(default)]
    available_channels: IndexMap<String, Value>,
    #[serde(default)]
    template_channels: IndexMap<String, Value>,
    #[serde(default)]
    matrix: Option<MatrixJson>,
    modes: Vec<ModeJson>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Meta {
    authors: Vec<String>,
    last_modify_date: String,
}

#[derive(Debug, Deserialize)]
struct Wheel {
    slots: Vec<Slot>,
}

#[derive(Debug, Deserialize)]
struct Slot {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    colors: Vec<String>,
    #[serde(default)]
    resource: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatrixJson {
    pixel_count: Option<[usize; 3]>,
    pixel_keys: Option<Vec<Vec<Vec<Option<String>>>>>,
    #[serde(default)]
    pixel_groups: IndexMap<String, Group>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Group {
    All(String),
    Keys(Vec<String>),
    Where(Constraints),
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Constraints {
    x: Vec<String>,
    y: Vec<String>,
    z: Vec<String>,
    name: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ModeJson {
    name: String,
    channels: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Entry {
    Key(Option<String>),
    #[serde(rename_all = "camelCase")]
    Insert {
        repeat_for: Repeat,
        channel_order: String,
        template_channels: Vec<Option<String>>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Repeat {
    Order(String),
    Keys(Vec<String>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChannelJson {
    name: Option<String>,
    #[serde(default)]
    fine_channel_aliases: Vec<String>,
    dmx_value_resolution: Option<String>,
    default_value: Option<Value>,
    highlight_value: Option<Value>,
    #[serde(default)]
    constant: bool,
    capability: Option<Capability>,
    #[serde(default)]
    capabilities: Vec<Capability>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capability {
    #[serde(default)]
    dmx_range: Option<[u32; 2]>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    switch_channels: BTreeMap<String, Option<String>>,
    #[serde(flatten)]
    more: Map<String, Value>,
}

/// Another name for a fixture that is described elsewhere in the library.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Redirect {
    pub name: String,
    pub redirect_to: String,
}

/// Turns one fixture file into a profile. `key` is the fixture's own name in the library, such as
/// "american-dj/auto-spot-150".
pub fn read(json: &[u8], key: &str, manufacturer: &str) -> Result<FixtureProfile, String> {
    let fixture: Fixture = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let matrix = fixture.matrix.as_ref().map(Matrix::new).transpose()?;
    let channels = Channels::new(&fixture, matrix.as_ref())?;
    let modes = fixture
        .modes
        .iter()
        .map(|mode| read_mode(mode, &channels, matrix.as_ref(), &fixture.wheels))
        .collect::<Result<_, _>>()?;
    let mut profile = FixtureProfile {
        id: format!("ofl/{key}"),
        manufacturer: manufacturer.to_owned(),
        name: fixture.name,
        aliases: Vec::new(),
        categories: fixture.categories,
        modes,
        source: Some(Source {
            library: LIBRARY.into(),
            licence: LICENCE.into(),
            version: fixture.meta.last_modify_date,
            url: format!("https://open-fixture-library.org/{key}"),
            authors: fixture.meta.authors,
        }),
    };
    profile.find_zones();
    profile.find_tubes();
    Ok(profile)
}

fn read_mode(
    mode: &ModeJson,
    channels: &Channels,
    matrix: Option<&Matrix>,
    wheels: &BTreeMap<String, Wheel>,
) -> Result<Mode, String> {
    let keys = channel_keys(mode, matrix)?;
    let mut pixels = Pixels {
        matrix,
        used: Vec::new(),
    };
    let mut drafts = Vec::with_capacity(keys.len());
    for key in &keys {
        let Some(key) = key else {
            drafts.push(Draft::unused(0.0));
            continue;
        };
        if let Some(found) = channels.find(key) {
            drafts.push(found.draft(&mut pixels, wheels));
            continue;
        }
        // The slot changes function with another channel.
        let trigger = keys.iter().enumerate().find_map(|(slot, other)| {
            let found = channels.find(other.as_deref()?)?;
            let switches = |c: &Capability| c.switch_channels.contains_key(key);
            (found.byte == 0 && found.channel.all_capabilities().any(switches))
                .then_some((slot, found))
        });
        let (slot, trigger) = trigger.ok_or_else(|| format!("channel \"{key}\" is missing"))?;
        drafts.push(switching_draft(
            key,
            slot,
            &trigger,
            channels,
            &mut pixels,
            wheels,
        )?);
    }
    let name = if mode.name.chars().all(|c| c.is_ascii_digit()) {
        format!("{} channel", mode.name)
    } else {
        mode.name.clone()
    };
    let pixels = pixels.used.into_iter().map(|(_, pixel)| pixel).collect();
    Ok(finish(name, drafts, pixels))
}

fn switching_draft(
    alias: &str,
    slot: usize,
    trigger: &Found,
    channels: &Channels,
    pixels: &mut Pixels,
    wheels: &BTreeMap<String, Wheel>,
) -> Result<Draft, String> {
    let resting = trigger
        .channel
        .raw_value(trigger.channel.default_value.as_ref())
        .unwrap_or(0.0);
    let resting = (resting * 255.0) as u8;
    let mut result: Option<Draft> = None;
    let mut alternatives: Vec<DraftAlternative> = Vec::new();
    for (from, to, capability) in trigger.channel.byte_ranges() {
        let Some(target) = capability.switch_channels.get(alias) else {
            continue;
        };
        let draft = match target {
            None => Draft::unused(0.0),
            Some(target) => channels
                .find(target)
                .ok_or_else(|| format!("channel \"{target}\" is missing"))?
                .draft(pixels, wheels),
        };
        if (from..=to).contains(&resting) {
            result = Some(draft.clone());
        }
        match alternatives.last_mut() {
            Some(last)
                if last.draft.key == draft.key
                    && last.draft.channel == draft.channel
                    && from <= last.to.saturating_add(1) =>
            {
                last.to = to;
            }
            _ => alternatives.push(DraftAlternative {
                slot: slot as u16,
                from,
                to,
                draft,
            }),
        }
    }
    let mut result = result
        .or_else(|| alternatives.first().map(|a| a.draft.clone()))
        .ok_or_else(|| format!("channel \"{alias}\" is missing"))?;
    alternatives.retain(|a| a.draft.key != result.key || a.draft.channel != result.channel);
    result.alternatives = alternatives;
    Ok(result)
}

fn channel_keys(mode: &ModeJson, matrix: Option<&Matrix>) -> Result<Vec<Option<String>>, String> {
    let mut keys = Vec::new();
    for entry in &mode.channels {
        let (repeat_for, order, templates) = match entry {
            Entry::Key(key) => {
                keys.push(key.clone());
                continue;
            }
            Entry::Insert {
                repeat_for,
                channel_order,
                template_channels,
            } => (repeat_for, channel_order, template_channels),
        };
        let matrix = matrix.ok_or("the pixel layout is missing")?;
        let pixels = match repeat_for {
            Repeat::Keys(keys) => keys.clone(),
            Repeat::Order(order) => matrix.ordered(order)?,
        };
        let resolve = |template: &Option<String>, pixel: &str| {
            template.as_ref().map(|t| t.replace("$pixelKey", pixel))
        };
        if order == "perPixel" {
            for pixel in &pixels {
                keys.extend(templates.iter().map(|t| resolve(t, pixel)));
            }
        } else {
            for template in templates {
                keys.extend(pixels.iter().map(|p| resolve(template, p)));
            }
        }
    }
    Ok(keys)
}

/// Finds channels by any of the names a mode can use for them.
struct Channels {
    list: Vec<Known>,
    /// Name of a channel or one of its fine bytes, to its place in `list` and the byte.
    names: BTreeMap<String, (usize, u8)>,
}

struct Known {
    key: String,
    name: String,
    channel: ChannelJson,
    pixel: Option<String>,
}

struct Found<'a> {
    key: &'a str,
    name: &'a str,
    channel: &'a ChannelJson,
    pixel: Option<&'a str>,
    byte: u8,
}

impl Channels {
    fn new(fixture: &Fixture, matrix: Option<&Matrix>) -> Result<Self, String> {
        let mut result = Self {
            list: Vec::new(),
            names: BTreeMap::new(),
        };
        for (key, json) in &fixture.available_channels {
            result.add(key.clone(), key, json.clone(), None)?;
        }
        for (template, json) in &fixture.template_channels {
            let matrix = matrix.ok_or("the pixel layout is missing")?;
            for pixel in matrix.keys.iter().chain(matrix.groups.keys()) {
                let mut json = json.clone();
                fill_in(&mut json, pixel);
                let name = template.replace("$pixelKey", pixel);
                result.add(template.clone(), &name, json, Some(pixel.clone()))?;
            }
        }
        Ok(result)
    }

    /// A channel that is listed by itself comes first and wins over the template for that pixel.
    fn add(
        &mut self,
        key: String,
        name: &str,
        json: Value,
        pixel: Option<String>,
    ) -> Result<(), String> {
        let channel: ChannelJson =
            serde_json::from_value(json).map_err(|e| format!("channel \"{name}\": {e}"))?;
        if let Some((existing, 0)) = self.names.get(name) {
            self.list[*existing].pixel = pixel;
            return Ok(());
        }
        let index = self.list.len();
        self.names.insert(name.to_owned(), (index, 0));
        for (byte, alias) in (1..).zip(&channel.fine_channel_aliases) {
            self.names.entry(alias.clone()).or_insert((index, byte));
        }
        self.list.push(Known {
            key,
            name: name.to_owned(),
            channel,
            pixel,
        });
        Ok(())
    }

    fn find(&self, name: &str) -> Option<Found<'_>> {
        let (index, byte) = *self.names.get(name)?;
        let known = &self.list[index];
        Some(Found {
            key: &known.key,
            name: &known.name,
            channel: &known.channel,
            pixel: known.pixel.as_deref(),
            byte,
        })
    }
}

/// Puts the name of a pixel in every text of a template.
fn fill_in(json: &mut Value, pixel: &str) {
    match json {
        Value::String(text) => *text = text.replace("$pixelKey", pixel),
        Value::Array(list) => list.iter_mut().for_each(|v| fill_in(v, pixel)),
        Value::Object(map) => {
            *map = std::mem::take(map)
                .into_iter()
                .map(|(key, mut value)| {
                    fill_in(&mut value, pixel);
                    (key.replace("$pixelKey", pixel), value)
                })
                .collect();
        }
        _ => {}
    }
}

impl ChannelJson {
    fn all_capabilities(&self) -> impl Iterator<Item = &Capability> {
        self.capability.iter().chain(&self.capabilities)
    }

    /// Number of bytes that the values in the file are written with.
    fn value_bytes(&self) -> u32 {
        let given = self
            .dmx_value_resolution
            .as_deref()
            .and_then(|r| r.strip_suffix("bit")?.parse::<u32>().ok())
            .map(|bits| bits / 8);
        given
            .unwrap_or(self.fine_channel_aliases.len() as u32 + 1)
            .clamp(1, 4)
    }

    /// A DMX value from the file as a position from 0.0 to 1.0.
    fn raw_value(&self, value: Option<&Value>) -> Option<f32> {
        let position = match value? {
            Value::String(text) => text.strip_suffix('%')?.parse::<f64>().ok()? / 100.0,
            number => {
                let highest = (1u64 << (8 * self.value_bytes())) - 1;
                number.as_f64()? / highest as f64
            }
        };
        Some(position.clamp(0.0, 1.0) as f32)
    }

    /// Every capability with its range in the coarse byte.
    fn byte_ranges(&self) -> Vec<(u8, u8, &Capability)> {
        let shift = 8 * (self.value_bytes() - 1);
        self.all_capabilities()
            .map(|capability| match capability.dmx_range {
                Some([from, to]) => {
                    let byte = |v: u32| (v >> shift).min(255) as u8;
                    (byte(from), byte(to.max(from)), capability)
                }
                None => (0, 255, capability),
            })
            .collect()
    }
}

impl Found<'_> {
    fn draft(&self, pixels: &mut Pixels, wheels: &BTreeMap<String, Wheel>) -> Draft {
        let mut channel = if self.byte == 0 {
            self.coarse(wheels)
        } else {
            // A fine byte follows its coarse channel, so it only needs to know which one that is.
            Channel {
                fine: self.byte.min(2),
                ..Channel::new(self.main_attribute(wheels))
            }
        };
        channel.pixel = self.pixel.and_then(|p| pixels.index(p));
        Draft::new(self.key, channel)
    }

    fn main_attribute(&self, wheels: &BTreeMap<String, Wheel>) -> Attribute {
        if self.channel.constant {
            return Attribute::Unused;
        }
        let ranges = self.channel.byte_ranges();
        let span = |wanted: &dyn Fn(&Capability) -> bool| -> u32 {
            ranges
                .iter()
                .filter(|(_, _, c)| wanted(c))
                .map(|(from, to, _)| u32::from(to - from) + 1)
                .sum()
        };
        // A real dimmer on a shared channel must be found, or the masters could not control it.
        let dims = |c: &&(u8, u8, &Capability)| {
            c.2.kind == "Intensity" && c.1 - c.0 >= 16 && {
                let (start, end) = c.2.amount("brightness", 0.0, 1.0);
                start != end
            }
        };
        if ranges.iter().any(|r| dims(&r)) {
            return Attribute::Dimmer;
        }
        let used = span(&|c| c.kind != "NoFunction");
        if used == 0 {
            return Attribute::Unused;
        }
        if span(&|c| c.kind == "ShutterStrobe" || c.kind == "StrobeSpeed") * 2 >= used {
            let is = |wanted: &str| {
                let effect = |c: &Capability| c.text("shutterEffect") == Some(wanted);
                ranges.iter().any(|(_, _, c)| effect(c))
            };
            let steady = is("Open") || span(&|c| c.kind == "NoFunction") > 0;
            return if is("Closed") && steady {
                Attribute::Shutter
            } else {
                Attribute::Strobe
            };
        }
        let mut spans: Vec<(Attribute, u32)> = Vec::new();
        for (from, to, capability) in &ranges {
            if capability.kind == "NoFunction" {
                continue;
            }
            let attribute = capability.attribute(self.name, wheels);
            let width = u32::from(to - from) + 1;
            match spans.iter_mut().find(|(a, _)| *a == attribute) {
                Some((_, total)) => *total += width,
                None => spans.push((attribute, width)),
            }
        }
        let widest = spans.iter().map(|(_, width)| *width).max();
        spans
            .iter()
            .find(|(_, width)| Some(*width) == widest)
            .map_or(OTHER, |(attribute, _)| *attribute)
    }

    fn coarse(&self, wheels: &BTreeMap<String, Wheel>) -> Channel {
        let attribute = self.main_attribute(wheels);
        let mut channel = Channel::new(attribute);
        let name = self.channel.name.as_deref().unwrap_or(self.name);
        if attribute == Attribute::Unused || !says(attribute, name) {
            channel.label = name.to_owned();
        }
        let raw = self
            .channel
            .raw_value(self.channel.default_value.as_ref())
            .unwrap_or(0.0);
        if attribute == Attribute::Unused {
            channel.default = raw;
            return channel;
        }

        let ranges = self.channel.byte_ranges();
        channel.degrees = degrees(attribute, &ranges);
        channel.ranges = ranges
            .iter()
            .map(|(from, to, c)| c.range(*from, *to, self.name, wheels))
            .collect();
        add_levels(attribute, &ranges, &mut channel.ranges);
        let highlight = self
            .channel
            .raw_value(self.channel.highlight_value.as_ref())
            .and_then(|raw| value_at(&channel, raw));
        if matches!(attribute, Attribute::ColourWheel | Attribute::Gobo) {
            let open = ranges.iter().find(|(_, _, c)| {
                let slot = c.slot(self.name, wheels);
                slot.is_some_and(|(_, slots)| matches!(slots[..], [slot] if slot.kind == "Open"))
            });
            channel.highlight = open.map(|(from, to, _)| middle(*from, *to));
        } else if matches!(
            attribute,
            Attribute::Zoom | Attribute::Focus | Attribute::Iris | Attribute::Prism
        ) {
            channel.highlight = highlight;
        }
        channel.default = match value_at(&channel, raw) {
            // No default in the file means a DMX value of 0, which would leave an iris closed.
            _ if attribute == Attribute::Iris && self.channel.default_value.is_none() => 1.0,
            _ if matches!(attribute, Attribute::Pan | Attribute::Tilt)
                && self.channel.default_value.is_none() =>
            {
                0.5
            }
            Some(value) => value,
            None => Channel::new(attribute).default,
        };
        // One range without a level says nothing that the attribute does not say.
        if let [range] = &channel.ranges[..] {
            if range.level.is_none() && range.hertz.is_none() {
                channel.ranges.clear();
            }
        }
        channel
    }
}

fn degrees(attribute: Attribute, ranges: &[(u8, u8, &Capability)]) -> Option<[f32; 2]> {
    let kind = match attribute {
        Attribute::Pan => "Pan",
        Attribute::Tilt => "Tilt",
        Attribute::Zoom => "Zoom",
        _ => return None,
    };
    let mut matching = ranges.iter().filter(|(_, _, c)| c.kind == kind);
    let (Some((from, to, capability)), None) = (matching.next(), matching.next()) else {
        return None;
    };
    // Pan and tilt get a level when they share the channel. Zoom does not, so its angles would
    // only be right if it has the channel to itself.
    if kind == "Zoom" && (*from, *to) != (0, 255) {
        return None;
    }
    let angle = |name: &str| {
        let text = capability.text(name).or(capability.text("angle"))?;
        text.strip_suffix("deg")?.parse().ok()
    };
    Some([angle("angleStart")?, angle("angleEnd")?])
}

/// Says which attribute each range controls, for channels where the plain position would mix up
/// different functions.
fn add_levels(attribute: Attribute, sources: &[(u8, u8, &Capability)], ranges: &mut [Range]) {
    let shared = sources.len() > 1;
    let level = |attribute, start, end| {
        Some(Level {
            attribute,
            start,
            end,
        })
    };
    let has_open = sources
        .iter()
        .any(|(_, _, c)| c.text("shutterEffect") == Some("Open"));
    let has_programs = sources.iter().any(|(_, _, c)| c.kind == "Effect");
    let light = matches!(
        attribute,
        Attribute::Dimmer | Attribute::Shutter | Attribute::Strobe
    );
    let mut strobe_found = false;
    for ((_, _, capability), range) in sources.iter().zip(&mut *ranges) {
        let effect = capability.text("shutterEffect");
        range.level = match capability.kind.as_str() {
            "Intensity" if attribute == Attribute::Dimmer => {
                let (start, end) = capability.amount("brightness", 0.0, 1.0);
                (shared || start > end)
                    .then(|| level(attribute, start, end))
                    .flatten()
            }
            "ColorIntensity" if attribute == capability.attribute("", &BTreeMap::new()) => {
                let (start, end) = capability.amount("brightness", 0.0, 1.0);
                (shared || start > end)
                    .then(|| level(attribute, start, end))
                    .flatten()
            }
            "Iris" if attribute == Attribute::Iris => {
                let (start, end) = capability.amount("openPercent", 0.0, 1.0);
                level(attribute, start, end)
            }
            "Pan" | "Tilt" if shared && attribute == capability.attribute("", &BTreeMap::new()) => {
                level(attribute, 0.0, 1.0)
            }
            "BeamPosition"
                if shared
                    && attribute == capability.attribute("", &BTreeMap::new())
                    && ["horizontalAngleStart", "verticalAngleStart"]
                        .iter()
                        .any(|name| capability.text(name).is_some()) =>
            {
                level(attribute, 0.0, 1.0)
            }
            // Lasers change the size by themselves on the rest of the channel.
            "Zoom" if attribute == Attribute::Zoom && has_programs => {
                let (start, end) = capability.amount("angle", 0.0, 1.0);
                level(attribute, start, end)
            }
            "ShutterStrobe" if light && effect == Some("Closed") => match attribute {
                Attribute::Dimmer | Attribute::Shutter => level(attribute, 0.0, 0.0),
                _ => None,
            },
            "ShutterStrobe" if light && effect == Some("Open") => match attribute {
                Attribute::Strobe => level(attribute, 0.0, 0.0),
                _ => level(attribute, 1.0, 1.0),
            },
            // Pulses, random strobes and the like are extra buttons. The fader is for the first
            // normal strobe.
            "ShutterStrobe" | "StrobeSpeed"
                if !strobe_found
                    && matches!(effect, None | Some("Strobe"))
                    && !capability.flag("randomTiming")
                    && !capability.flag("soundControlled") =>
            {
                strobe_found = true;
                let (start, end) = capability.amount("speed", 1.0, 1.0);
                let moving = match start.total_cmp(&end) {
                    Ordering::Less => Some((0.0, 1.0)),
                    Ordering::Greater => Some((1.0, 0.0)),
                    Ordering::Equal => None,
                };
                match moving {
                    Some((start, end)) if shared || start > end => {
                        level(Attribute::Strobe, start, end)
                    }
                    None if shared => level(Attribute::Strobe, 1.0, 1.0),
                    _ => None,
                }
            }
            "NoFunction" if !has_open => match attribute {
                Attribute::Strobe => level(attribute, 0.0, 0.0),
                Attribute::Shutter => level(attribute, 1.0, 1.0),
                _ => None,
            },
            _ => None,
        };
    }
    keep_in_reach(attribute, ranges);
}

impl Capability {
    fn text(&self, name: &str) -> Option<&str> {
        self.more.get(name)?.as_str()
    }

    fn flag(&self, name: &str) -> bool {
        self.more.get(name).and_then(Value::as_bool) == Some(true)
    }

    /// Start and end of a property such as `brightness`, where 1.0 is 100%.
    fn amount(&self, name: &str, start: f32, end: f32) -> (f32, f32) {
        let read = |name: &str| self.text(name).and_then(amount);
        if let Some(value) = read(name) {
            return (value, value);
        }
        match (read(&format!("{name}Start")), read(&format!("{name}End"))) {
            (Some(start), Some(end)) => {
                // Units such as Hz and lumen only tell which end is higher.
                let highest = start.max(end).max(1.0);
                (
                    (start / highest).clamp(0.0, 1.0),
                    (end / highest).clamp(0.0, 1.0),
                )
            }
            _ => (start, end),
        }
    }

    /// A property as text, such as "stop" or "slow to fast".
    fn span(&self, name: &str) -> Option<String> {
        if let Some(text) = self.text(name) {
            return Some(text.to_owned());
        }
        let start = self.text(&format!("{name}Start"))?;
        Some(format!("{start} to {}", self.text(&format!("{name}End"))?))
    }

    fn attribute(&self, channel: &str, wheels: &BTreeMap<String, Wheel>) -> Attribute {
        match self.kind.as_str() {
            "Intensity" => Attribute::Dimmer,
            "ShutterStrobe" | "StrobeSpeed" => Attribute::Strobe,
            "ColorIntensity" => match self.text("color").unwrap_or_default() {
                "Red" => Attribute::Red,
                "Green" => Attribute::Green,
                "Blue" => Attribute::Blue,
                "Cyan" => Attribute::Cyan,
                "Magenta" => Attribute::Magenta,
                "Yellow" => Attribute::Yellow,
                "Amber" => Attribute::Amber,
                "White" => Attribute::White,
                "Warm White" => Attribute::WarmWhite,
                "Cold White" => Attribute::ColdWhite,
                "UV" => Attribute::Uv,
                "Lime" => Attribute::Lime,
                "Indigo" => Attribute::Indigo,
                _ => OTHER,
            },
            "ColorPreset" => Attribute::ColourPreset,
            "ColorTemperature" => Attribute::ColourTemperature,
            "Pan" => Attribute::Pan,
            "Tilt" => Attribute::Tilt,
            "PanContinuous" => Attribute::PanRotation,
            "TiltContinuous" => Attribute::TiltRotation,
            "PanTiltSpeed" => Attribute::PanTiltSpeed,
            "WheelSlot" | "WheelShake" | "WheelRotation" => {
                match self.wheel_kind(channel, wheels) {
                    Some("Color") => Attribute::ColourWheel,
                    Some("Gobo") => Attribute::Gobo,
                    Some("Prism") => Attribute::Prism,
                    _ => OTHER,
                }
            }
            "WheelSlotRotation" => match self.wheel_kind(channel, wheels) {
                Some("Gobo") => Attribute::GoboRotation,
                Some("Prism") => Attribute::PrismRotation,
                _ => OTHER,
            },
            "Effect" => Attribute::Effect,
            "EffectSpeed" => Attribute::EffectSpeed,
            "SoundSensitivity" => Attribute::SoundSensitivity,
            "Focus" => Attribute::Focus,
            "Zoom" => Attribute::Zoom,
            // Where a laser points its pattern.
            "BeamPosition" if self.span("horizontalAngle").is_some() => Attribute::Pan,
            "BeamPosition" if self.span("verticalAngle").is_some() => Attribute::Tilt,
            "Iris" => Attribute::Iris,
            "Frost" => Attribute::Frost,
            "Prism" => Attribute::Prism,
            "PrismRotation" => Attribute::PrismRotation,
            "Fog" | "FogOutput" => Attribute::Fog,
            "Maintenance" => Attribute::Control,
            _ => OTHER,
        }
    }

    fn wheel<'a>(&self, channel: &str, wheels: &'a BTreeMap<String, Wheel>) -> Option<&'a Wheel> {
        let name = match self.more.get("wheel") {
            Some(Value::String(name)) => name,
            Some(Value::Array(names)) => names.first()?.as_str()?,
            _ => channel,
        };
        wheels.get(name)
    }

    /// What most of the wheel's slots hold.
    fn wheel_kind<'a>(
        &self,
        channel: &str,
        wheels: &'a BTreeMap<String, Wheel>,
    ) -> Option<&'a str> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for slot in &self.wheel(channel, wheels)?.slots {
            let kind = match slot.kind.as_str() {
                "AnimationGoboStart" | "AnimationGoboEnd" => "Gobo",
                kind => kind,
            };
            if !matches!(kind, "Open" | "Closed") {
                *counts.entry(kind).or_default() += 1;
            }
        }
        let most = counts.iter().max_by_key(|(_, count)| **count)?;
        Some(most.0)
    }

    /// The wheel slot this capability selects, or the two slots it stops between.
    fn slot<'a>(
        &self,
        channel: &str,
        wheels: &'a BTreeMap<String, Wheel>,
    ) -> Option<(f64, Vec<&'a Slot>)> {
        let number = self.more.get("slotNumber")?.as_f64()?;
        let slots = &self.wheel(channel, wheels)?.slots;
        let count = slots.len();
        if count == 0 || number < 0.0 {
            return None;
        }
        // Slot 1 is the first. One past the last is the first again, and 0 is the last.
        let get = |n: f64| &slots[(n as usize + count - 1) % count];
        let found = if number.fract() == 0.0 {
            vec![get(number)]
        } else {
            vec![get(number.floor()), get(number.ceil())]
        };
        Some((number, found))
    }

    fn range(&self, from: u8, to: u8, channel: &str, wheels: &BTreeMap<String, Wheel>) -> Range {
        let slot = self.slot(channel, wheels);
        let slots = slot.as_ref().map_or(&[][..], |(_, slots)| slots);
        let mut colours: Vec<String> = slots
            .iter()
            .filter_map(|slot| slot.colors.first().cloned())
            .collect();
        let on_colour_wheel = self.wheel_kind(channel, wheels) == Some("Color");
        if matches!(slots, [slot] if slot.kind == "Open") && on_colour_wheel {
            colours.push("#ffffff".into());
        }
        if colours.is_empty() {
            let list = self.more.get("colors").or(self.more.get("colorsStart"));
            let list = list.and_then(Value::as_array).into_iter().flatten();
            colours.extend(list.filter_map(|c| c.as_str().map(str::to_owned)));
        }
        let gobo = match slots {
            [slot] => slot.resource.as_deref(),
            _ => None,
        };
        Range {
            from,
            to,
            label: self.label(slot.as_ref()),
            level: None,
            colours,
            gobo: gobo.map(|r| r.trim_start_matches("gobos/").to_owned()),
            moves: self.moves(),
            hertz: self.hertz(),
        }
    }

    /// The speed of a strobe, when the file gives it as a number.
    fn hertz(&self) -> Option<[f32; 2]> {
        if !matches!(self.kind.as_str(), "ShutterStrobe" | "StrobeSpeed") {
            return None;
        }
        let read = |name: &str| {
            let text = self.text(name).or(self.text("speed"))?;
            match text.strip_suffix("bpm") {
                Some(bpm) => Some(bpm.parse::<f32>().ok()? / 60.0),
                None => text.strip_suffix("Hz")?.parse().ok(),
            }
        };
        Some([read("speedStart")?, read("speedEnd")?])
    }

    /// True for programs that run by themselves or with the sound.
    fn moves(&self) -> bool {
        let name = self.text("effectName").unwrap_or_default().to_lowercase();
        let program = ["auto", "sound", "movement", "moving", "angle", "zoom"];
        self.flag("soundControlled")
            || (self.kind == "Effect" && program.iter().any(|word| name.contains(word)))
    }

    fn label(&self, slot: Option<&(f64, Vec<&Slot>)>) -> String {
        let comment = self.text("comment");
        if let Some((number, slots)) = slot {
            let names: Vec<String> = slots
                .iter()
                .enumerate()
                .map(|(i, slot)| match &slot.name {
                    Some(name) => name.clone(),
                    None if matches!(slot.kind.as_str(), "Open" | "Closed") => slot.kind.clone(),
                    // The first slot is nearly always open, so slot 2 is called gobo 1.
                    None => format!("{} {}", words(&slot.kind), number.floor() as usize + i - 1),
                })
                .collect();
            let name = names.join(" / ");
            return match (self.kind.as_str(), comment) {
                ("WheelShake", _) => format!("{name} shake"),
                ("WheelSlotRotation", _) => format!("{name} rotation"),
                (_, Some(comment)) if slots.iter().all(|s| s.name.is_none()) => comment.into(),
                _ => name,
            };
        }
        let amount = [
            "speed",
            "angle",
            "duration",
            "parameter",
            "colorTemperature",
            "distance",
        ]
        .iter()
        .find_map(|name| self.span(name));
        let main = match self.kind.as_str() {
            "WheelSlotRotation" | "PrismRotation" => Some("Rotation".into()),
            "Effect" | "IrisEffect" | "FrostEffect" => self
                .text("effectName")
                .or(self.text("effectPreset"))
                .map(words),
            "ShutterStrobe" => self.text("shutterEffect").map(words),
            "NoFunction" => Some("No function".into()),
            "ColorIntensity" => self.text("color").map(str::to_owned),
            "Generic" | "Maintenance" | "ColorPreset" => comment.map(str::to_owned),
            _ => None,
        }
        .unwrap_or_else(|| words(&self.kind));
        let main = match amount {
            Some(amount) => format!("{main} {amount}"),
            None => main,
        };
        match comment {
            Some(comment) if comment != main => format!("{main} ({comment})"),
            _ => main,
        }
    }
}

/// "RampUpDown" becomes "Ramp up down". Text that already has spaces is kept.
fn words(name: &str) -> String {
    if name.contains(' ') {
        return name.to_owned();
    }
    let mut result = String::new();
    let mut previous = None;
    for c in name.chars() {
        let new_word = c.is_uppercase() && previous.is_some_and(char::is_lowercase);
        if new_word {
            result.push(' ');
            result.extend(c.to_lowercase());
        } else {
            result.push(c);
        }
        previous = Some(c);
    }
    result
}

/// A number with a unit, or a word that stands for a percentage. 100% is 1.0.
fn amount(text: &str) -> Option<f32> {
    let percent = match text.trim_end_matches(" CW").trim_end_matches(" CCW") {
        "off" | "stop" | "closed" | "instant" | "out" => 0.0,
        "slow" | "dark" | "low" | "small" | "short" | "near" | "narrow" | "weak" => 1.0,
        "fast" | "bright" | "high" | "big" | "long" | "far" | "wide" | "strong" | "in" | "open" => {
            100.0
        }
        other => {
            if let Some(percent) = other.strip_suffix('%') {
                percent.parse().ok()?
            } else {
                let end = other.find(|c: char| !matches!(c, '0'..='9' | '.' | '-'))?;
                return other[..end].parse().ok();
            }
        }
    };
    Some(percent / 100.0)
}

/// How the pixels of a light are named and arranged.
struct Matrix {
    /// In natural order: 1, 2, 10, a, b.
    keys: Vec<String>,
    places: BTreeMap<String, [usize; 3]>,
    groups: IndexMap<String, Vec<String>>,
    height: usize,
}

impl Matrix {
    fn new(json: &MatrixJson) -> Result<Self, String> {
        let mut places = BTreeMap::new();
        let height;
        match (&json.pixel_keys, json.pixel_count) {
            (Some(layers), _) => {
                height = layers.iter().map(Vec::len).max().unwrap_or(0);
                for (z, rows) in layers.iter().enumerate() {
                    for (y, row) in rows.iter().enumerate() {
                        for (x, key) in row.iter().enumerate() {
                            if let Some(key) = key {
                                places.insert(key.clone(), [x + 1, y + 1, z + 1]);
                            }
                        }
                    }
                }
            }
            (None, Some(count)) => {
                let total = count.iter().try_fold(1usize, |all, n| all.checked_mul(*n));
                if !total.is_some_and(|total| total <= MAX_PIXELS) {
                    return Err("it has too many pixels".into());
                }
                height = count[1];
                for z in 1..=count[2] {
                    for y in 1..=count[1] {
                        for x in 1..=count[0] {
                            let place = [x, y, z];
                            let used: Vec<String> = place
                                .iter()
                                .zip(count)
                                .filter(|(_, count)| *count > 1)
                                .map(|(n, _)| n.to_string())
                                .collect();
                            let key = match &used[..] {
                                [] => "1".into(),
                                [one] => one.clone(),
                                more => format!("({})", more.join(", ")),
                            };
                            places.insert(key, place);
                        }
                    }
                }
            }
            (None, None) => return Err("the pixel layout is missing".into()),
        }
        let mut keys: Vec<String> = places.keys().cloned().collect();
        keys.sort_by(|a, b| natural_order(a, b));
        let mut matrix = Self {
            keys,
            places,
            groups: IndexMap::new(),
            height,
        };
        for (name, group) in &json.pixel_groups {
            let members = matrix.members(group)?;
            matrix.groups.insert(name.clone(), members);
        }
        Ok(matrix)
    }

    fn members(&self, group: &Group) -> Result<Vec<String>, String> {
        let rules = match group {
            Group::All(all) if all == "all" => return Ok(self.keys.clone()),
            Group::All(other) => return Err(format!("unknown pixel group \"{other}\"")),
            Group::Keys(keys) => return Ok(keys.clone()),
            Group::Where(rules) => rules,
        };
        let names = rules
            .name
            .iter()
            .map(|pattern| Regex::new(pattern).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        let keys = self.keys.iter().filter(|key| {
            let place = self.places[*key];
            let axes = [&rules.x, &rules.y, &rules.z];
            let in_place = axes
                .iter()
                .zip(place)
                .all(|(rules, n)| rules.iter().all(|rule| obeys(n, rule)));
            in_place && names.iter().all(|name| name.is_match(key))
        });
        Ok(keys.cloned().collect())
    }

    /// Pixel names in the order that a mode repeats them, such as "eachPixelXYZ".
    fn ordered(&self, order: &str) -> Result<Vec<String>, String> {
        let axes = match order {
            "eachPixelABC" => return Ok(self.keys.clone()),
            "eachPixelGroup" => return Ok(self.groups.keys().cloned().collect()),
            _ => order.strip_prefix("eachPixel").unwrap_or_default(),
        };
        let axes: Vec<usize> = axes.chars().filter_map(|c| "XYZ".find(c)).collect();
        if axes.len() != 3 {
            return Err(format!("unknown pixel order \"{order}\""));
        }
        let mut keys = self.keys.clone();
        // The first axis changes fastest.
        keys.sort_by_key(|key| {
            let place = self.places[key];
            [place[axes[2]], place[axes[1]], place[axes[0]]]
        });
        Ok(keys)
    }
}

fn obeys(place: usize, rule: &str) -> bool {
    let number = |text: &str| text.parse::<usize>().ok();
    let result = if let Some(rest) = rule.strip_prefix(">=") {
        number(rest).map(|n| place >= n)
    } else if let Some(rest) = rule.strip_prefix("<=") {
        number(rest).map(|n| place <= n)
    } else if let Some(rest) = rule.strip_prefix('=') {
        number(rest).map(|n| place == n)
    } else {
        let rule = match rule {
            "even" => "2n",
            "odd" => "2n+1",
            rule => rule,
        };
        let (every, rest) = rule.split_once('n').unwrap_or((rule, ""));
        let rest = number(rest.trim_start_matches('+')).unwrap_or(0);
        number(every)
            .filter(|n| *n > 0)
            .map(|n| place % n == rest % n)
    };
    result.unwrap_or(false)
}

/// Compares names so that 2 comes before 10.
fn natural_order(a: &str, b: &str) -> Ordering {
    let parts = |text: &str| {
        let mut parts: Vec<(bool, u64, String)> = Vec::new();
        for c in text.chars() {
            let digit = c.to_digit(10);
            match (digit, parts.last_mut()) {
                (Some(d), Some((false, number, _))) => {
                    *number = number.saturating_mul(10).saturating_add(d.into());
                }
                (Some(d), _) => parts.push((false, d.into(), String::new())),
                (None, Some((true, _, word))) => word.extend(c.to_lowercase()),
                (None, _) => parts.push((true, 0, c.to_lowercase().collect())),
            }
        }
        parts
    };
    parts(a).cmp(&parts(b)).then_with(|| a.cmp(b))
}

/// Collects the pixels that a mode really uses.
struct Pixels<'a> {
    matrix: Option<&'a Matrix>,
    used: Vec<(String, Pixel)>,
}

impl Pixels<'_> {
    /// Nothing for a group that covers the whole light, because such a channel is not a pixel.
    fn index(&mut self, key: &str) -> Option<u16> {
        if let Some(index) = self.used.iter().position(|(used, _)| used == key) {
            return Some(index as u16);
        }
        let matrix = self.matrix?;
        let one = [key.to_owned()];
        let members = matrix.groups.get(key).map_or(&one[..], |m| &m[..]);
        if members.is_empty() || (members.len() >= matrix.keys.len() && matrix.keys.len() > 1) {
            return None;
        }
        let (mut x, mut y) = (0.0, 0.0);
        let (mut first, mut last) = ([f32::MAX; 2], [f32::MIN; 2]);
        for member in members {
            let place = matrix.places.get(member)?;
            // Layers behind each other are drawn below each other.
            let down = place[1] - 1 + (place[2] - 1) * (matrix.height + 1);
            let place = [(place[0] - 1) as f32, down as f32];
            x += place[0];
            y += place[1];
            for side in 0..2 {
                first[side] = first[side].min(place[side]);
                last[side] = last[side].max(place[side]);
            }
        }
        let count = members.len() as f32;
        let pixel = Pixel {
            label: key.to_owned(),
            x: x / count,
            y: y / count,
            width: last[0] - first[0] + 1.0,
            height: last[1] - first[1] + 1.0,
            ..Pixel::default()
        };
        self.used.push((key.to_owned(), pixel));
        Some((self.used.len() - 1) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load(json: Value) -> FixtureProfile {
        let profile = read(json.to_string().as_bytes(), "test/light", "Test").unwrap();
        assert!(profile.is_valid());
        profile
    }

    #[test]
    fn pixels_repeat_in_the_order_the_mode_asks_for() {
        let light = |order: &str, repeat: Value| {
            load(json!({
                "name": "Bar",
                "matrix": {
                    "pixelCount": [2, 2, 1],
                    "pixelGroups": { "All": "all", "Left": { "x": ["=1"] }, "Odd": { "y": ["odd"] } }
                },
                "templateChannels": {
                    "Red $pixelKey": { "capability": { "type": "ColorIntensity", "color": "Red" } },
                    "Blue $pixelKey": { "capability": { "type": "ColorIntensity", "color": "Blue" } }
                },
                "modes": [{ "name": "8", "channels": [{
                    "insert": "matrixChannels", "repeatFor": repeat, "channelOrder": order,
                    "templateChannels": ["Red $pixelKey", "Blue $pixelKey"]
                }]}]
            }))
        };
        let layout = |profile: &FixtureProfile| -> Vec<(Attribute, Option<(f32, f32)>)> {
            let mode = &profile.modes[0];
            let place = |c: &Channel| {
                let pixel = &mode.pixels[usize::from(c.pixel?)];
                Some((pixel.x, pixel.y))
            };
            let channels = mode.channels.iter();
            channels.map(|c| (c.attribute, place(c))).collect()
        };
        use Attribute::{Blue, Red};
        let rows = layout(&light("perPixel", json!("eachPixelXYZ")));
        assert_eq!(rows[1], (Blue, Some((0.0, 0.0))));
        assert_eq!(rows[2], (Red, Some((1.0, 0.0))));
        let columns = layout(&light("perChannel", json!("eachPixelYXZ")));
        assert_eq!(columns[1], (Red, Some((0.0, 1.0))));
        assert_eq!(columns[4], (Blue, Some((0.0, 0.0))));
        // A group that covers the whole light is not a pixel.
        let groups = layout(&light("perPixel", json!("eachPixelGroup")));
        let reds: Vec<_> = groups.iter().step_by(2).map(|(_, place)| *place).collect();
        assert_eq!(reds, [None, Some((0.0, 0.5)), Some((0.5, 0.0))]);
    }

    #[test]
    fn a_strobe_knows_its_speed() {
        let profile = load(json!({
            "name": "Strobe",
            "availableChannels": {
                "Strobe": { "capabilities": [
                    { "dmxRange": [0, 9], "type": "ShutterStrobe", "shutterEffect": "Open" },
                    { "dmxRange": [10, 255], "type": "ShutterStrobe", "shutterEffect": "Strobe",
                      "speedStart": "2Hz", "speedEnd": "25Hz" }
                ] },
                "Speed": { "capability": { "type": "StrobeSpeed", "speedStart": "60bpm", "speedEnd": "600bpm" } },
                "Vague": { "capability": { "type": "StrobeSpeed", "speedStart": "slow", "speedEnd": "fast" } }
            },
            "modes": [{ "name": "3", "channels": ["Strobe", "Speed", "Vague"] }]
        }));
        let hertz = |channel: usize| {
            let ranges = profile.modes[0].channels[channel].ranges.iter();
            ranges.map(|r| r.hertz).collect::<Vec<_>>()
        };
        assert_eq!(hertz(0), [None, Some([2.0, 25.0])]);
        assert_eq!(hertz(1), [Some([1.0, 10.0])]);
        assert_eq!(hertz(2), []);
    }

    #[test]
    fn a_slot_can_change_function() {
        let profile = load(json!({
            "name": "Par",
            "availableChannels": {
                "Mode": {
                    "defaultValue": 0,
                    "capabilities": [
                        { "dmxRange": [0, 99], "type": "NoFunction", "switchChannels": { "Slot": "Red" } },
                        { "dmxRange": [100, 199], "type": "Effect", "effectName": "Fade", "switchChannels": { "Slot": "Speed" } },
                        { "dmxRange": [200, 255], "type": "Effect", "effectName": "Jump", "switchChannels": { "Slot": "Speed" } }
                    ]
                },
                "Red": { "capability": { "type": "ColorIntensity", "color": "Red" } },
                "Speed": { "capability": { "type": "EffectSpeed", "speedStart": "slow", "speedEnd": "fast" } }
            },
            "modes": [{ "name": "2ch", "channels": ["Slot", "Mode"] }]
        }));
        let [slot, _] = &profile.modes[0].channels[..] else {
            panic!("two channels expected");
        };
        assert_eq!(slot.attribute, Attribute::Red);
        let [speed] = &slot.alternatives[..] else {
            panic!("equal neighbours should be one range");
        };
        assert_eq!((speed.slot, speed.from, speed.to), (1, 100, 255));
        assert_eq!(speed.channel.attribute, Attribute::EffectSpeed);
    }

    #[test]
    fn ranges_of_16_bit_channels_become_single_bytes() {
        let profile = load(json!({
            "name": "Head",
            "availableChannels": {
                "Iris": {
                    "fineChannelAliases": ["Iris fine"],
                    "capabilities": [
                        { "dmxRange": [0, 33791], "type": "Iris", "openPercentStart": "open", "openPercentEnd": "4%" },
                        { "dmxRange": [33792, 65535], "type": "Iris", "openPercent": "closed" }
                    ]
                }
            },
            "modes": [{ "name": "16 bit", "channels": ["Iris fine", null, "Iris"] }]
        }));
        let mode = &profile.modes[0];
        let ranges = &mode.channels[2].ranges;
        assert_eq!((ranges[0].to, ranges[1].from), (131, 132));
        assert_eq!(mode.channels[0].fine, 1);
        assert_eq!(mode.channels[1].attribute, Attribute::Unused);
        // Open is 1.0 in Hertz, whichever way the light counts.
        let send = |v| mode.encode(&[(Attribute::Iris, v)].into());
        assert_eq!(mode.defaults()[&Attribute::Iris], 1.0);
        assert_eq!(send(1.0), [0, 0, 0]);
        assert_eq!(send(0.0)[2], 132);
    }

    #[test]
    fn broken_files_give_an_error() {
        let refused = |json: Value| read(json.to_string().as_bytes(), "a/b", "A").is_err();
        assert!(refused(json!({})));
        assert!(refused(json!({
            "name": "A", "modes": [{ "name": "1ch", "channels": ["Nowhere"] }]
        })));
        assert!(refused(json!({
            "name": "A", "matrix": { "pixelCount": [99999, 99999, 99999] }, "modes": []
        })));
    }
}
