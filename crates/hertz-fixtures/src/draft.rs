//! Shared last step of every import: turns loosely matched channels into a usable mode.

use hertz_model::{Alternative, Attribute, Channel, Level, Mode, OtherId, Pixel, Range};
use std::collections::{BTreeMap, BTreeSet};

/// Stands for "no known attribute" until `finish` gives the channel a number of its own.
pub const OTHER: Attribute = Attribute::Other(OtherId(0));

/// A channel on its way to becoming part of a mode.
#[derive(Clone)]
pub struct Draft {
    /// Tells channels apart. The fine bytes of a channel, and the same channel on other pixels,
    /// share its key.
    pub key: String,
    pub channel: Channel,
    pub alternatives: Vec<DraftAlternative>,
}

#[derive(Clone)]
pub struct DraftAlternative {
    pub slot: u16,
    pub from: u8,
    pub to: u8,
    pub draft: Draft,
}

impl Draft {
    pub fn new(key: impl Into<String>, channel: Channel) -> Self {
        Self {
            key: key.into(),
            channel,
            alternatives: Vec::new(),
        }
    }

    pub fn unused(default: f32) -> Self {
        Self::new(
            "",
            Channel {
                default,
                ..Channel::new(Attribute::Unused)
            },
        )
    }
}

/// Hands out attributes, so that two different channels only share one when that makes sense.
#[derive(Default)]
struct Names {
    given: BTreeMap<String, Attribute>,
    taken: BTreeSet<Attribute>,
    others: u8,
}

impl Names {
    fn name(&mut self, key: &str, wanted: Attribute) -> Attribute {
        // Two dimmers or two reds follow the same fader. Two gobo wheels need one each.
        if wanted == Attribute::Unused || is_shared(wanted) {
            return wanted;
        }
        if let Some(attribute) = self.given.get(key) {
            return *attribute;
        }
        let second = match wanted {
            Attribute::ColourWheel => Some(Attribute::ColourWheel2),
            Attribute::Gobo => Some(Attribute::Gobo2),
            Attribute::GoboRotation => Some(Attribute::GoboRotation2),
            _ => None,
        };
        let free = Some(wanted)
            .filter(|a| *a != OTHER)
            .into_iter()
            .chain(second)
            .find(|a| !self.taken.contains(a));
        let attribute = free.unwrap_or_else(|| {
            self.others = self.others.saturating_add(1);
            Attribute::Other(OtherId(self.others))
        });
        self.taken.insert(attribute);
        self.given.insert(key.to_owned(), attribute);
        attribute
    }

    fn apply(&mut self, draft: &mut Draft) {
        let wanted = draft.channel.attribute;
        let main = self.name(&draft.key, wanted);
        draft.channel.attribute = main;
        for range in &mut draft.channel.ranges {
            if let Some(level) = &mut range.level {
                level.attribute = if level.attribute == wanted {
                    main
                } else {
                    self.name(
                        &format!("{}/{:?}", draft.key, level.attribute),
                        level.attribute,
                    )
                };
            }
        }
    }
}

/// Attributes that several channels of one light may follow together.
fn is_shared(attribute: Attribute) -> bool {
    use Attribute::*;
    attribute.is_colour()
        || attribute.is_filter()
        || matches!(
            attribute,
            Dimmer | Shutter | Strobe | Pan | Tilt | PanRotation | TiltRotation | PanTiltSpeed
        )
}

/// Tells cyan, magenta and yellow lamps from filters. Filters always come as a set of three, and
/// not next to red, green and blue lamps.
fn tell_lamps_from_filters(drafts: &mut [Draft]) {
    use Attribute::*;
    let has = |attribute| {
        let all = drafts
            .iter()
            .flat_map(|d| std::iter::once(d).chain(d.alternatives.iter().map(|a| &a.draft)));
        all.into_iter().any(|d| d.channel.attribute == attribute)
    };
    if [Cyan, Magenta, Yellow].into_iter().all(has) && !(has(Red) && has(Green) && has(Blue)) {
        return;
    }
    let lamp = |attribute: &mut Attribute| {
        *attribute = match *attribute {
            Cyan => AddCyan,
            Magenta => AddMagenta,
            Yellow => AddYellow,
            other => other,
        };
    };
    for draft in drafts {
        let alternatives = draft.alternatives.iter_mut().map(|a| &mut a.draft.channel);
        for channel in std::iter::once(&mut draft.channel).chain(alternatives) {
            lamp(&mut channel.attribute);
            let levels = channel.ranges.iter_mut().filter_map(|r| r.level.as_mut());
            levels.for_each(|level| lamp(&mut level.attribute));
        }
    }
}

pub fn finish(name: String, mut drafts: Vec<Draft>, pixels: Vec<Pixel>) -> Mode {
    tell_lamps_from_filters(&mut drafts);
    let mut names = Names::default();
    for draft in &mut drafts {
        names.apply(draft);
    }
    for draft in &mut drafts {
        for alternative in &mut draft.alternatives {
            names.apply(&mut alternative.draft);
        }
    }
    let channels = drafts
        .into_iter()
        .map(|draft| Channel {
            alternatives: draft
                .alternatives
                .into_iter()
                .map(|a| Alternative {
                    slot: a.slot,
                    from: a.from,
                    to: a.to,
                    channel: a.draft.channel,
                })
                .collect(),
            ..draft.channel
        })
        .collect();
    let mut mode = Mode {
        name,
        channels,
        pixels,
    };
    set_safe_defaults(&mut mode);
    mode
}

/// A light must stay dark when it is patched, and show light when its dimmer is raised.
pub fn set_safe_defaults(mode: &mut Mode) {
    use Attribute::*;
    let white: &[Attribute] = if mode.has(Red) && mode.has(Green) && mode.has(Blue) {
        &[Red, Green, Blue]
    } else if [White, WarmWhite, ColdWhite].iter().any(|a| mode.has(*a)) {
        &[White, WarmWhite, ColdWhite]
    } else {
        &[
            Red, Green, Blue, Amber, Uv, Lime, Indigo, AddCyan, AddMagenta, AddYellow,
        ]
    };
    let behind_dimmer = white.iter().all(|a| mode.is_dimmed(*a)) && mode.has(Dimmer);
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
    for channel in &mut mode.channels {
        set(channel);
        for alternative in &mut channel.alternatives {
            set(&mut alternative.channel);
        }
    }
}

/// Middle of a range as a position from 0.0 to 1.0.
pub fn middle(from: u8, to: u8) -> f32 {
    (f32::from(from) + f32::from(to - from) / 2.0).floor() / 255.0
}

/// The value of the channel's main attribute at a position, if the main attribute applies there.
pub fn value_at(channel: &Channel, raw: f32) -> Option<f32> {
    if channel.ranges.iter().all(|r| r.level.is_none()) {
        return Some(raw);
    }
    let byte = raw * 255.0;
    let range = channel
        .ranges
        .iter()
        .find(|r| byte >= f32::from(r.from) && byte < f32::from(r.to) + 1.0)?;
    let level = range.level.filter(|l| l.attribute == channel.attribute)?;
    let along = if range.to == range.from {
        0.0
    } else {
        ((byte - f32::from(range.from)) / f32::from(range.to - range.from)).min(1.0)
    };
    Some(level.start + along * (level.end - level.start))
}

/// True if the attribute's own name already says what the channel is called.
pub fn says(attribute: Attribute, name: &str) -> bool {
    let plain = |text: &str| {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_lowercase()
            .replace("color", "colour")
    };
    let name = plain(name);
    name == plain(&format!("{attribute:?}"))
        || matches!(
            (attribute, name.as_str()),
            (Attribute::Dimmer, "masterdimmer" | "intensity")
                | (Attribute::Shutter, "shutterstrobe" | "strobe")
                | (Attribute::Gobo, "gobowheel")
        )
}

/// Gives the ranges without a level an attribute of their own, once the channel's other ranges have
/// levels. Without that, no value of the main attribute could reach them.
pub fn keep_in_reach(attribute: Attribute, ranges: &mut [Range]) {
    let controls = |r: &Range| r.level.is_some_and(|l| l.attribute == attribute);
    if !ranges.iter().any(controls) {
        // The main attribute has no range of its own, so its value has to be the plain position.
        ranges.iter_mut().for_each(|r| r.level = None);
        return;
    }
    for range in ranges.iter_mut().filter(|r| r.level.is_none()) {
        range.level = Some(Level {
            attribute: OTHER,
            start: f32::from(range.from) / 255.0,
            end: f32::from(range.to) / 255.0,
        });
    }
}
