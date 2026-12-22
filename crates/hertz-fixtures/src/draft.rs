//! Shared last step of every import: turns loosely matched channels into a usable mode.

use hertz_model::{Alternative, Attribute, Channel, Mode, OtherId, Pixel};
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

pub fn finish(name: String, mut drafts: Vec<Draft>, pixels: Vec<Pixel>) -> Mode {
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
        &[Red, Green, Blue, Amber, Uv, Lime, Indigo]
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
