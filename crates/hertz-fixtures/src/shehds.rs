//! Lights from Shehds that are in no library, written down from their manuals.

use hertz_model::{
    Attribute, Attribute::*, Channel, FixtureProfile, Level, Mode, OtherId, Range, Source,
};

/// The 3W laser with 12 and 25 channels. Pattern A has the channels of the short mode, and the
/// long mode adds a largest size and the same again for pattern B. From channel 22 on, the manual
/// repeats lines of other channels by mistake, so pattern B follows pattern A there.
pub fn laser_3w() -> FixtureProfile {
    let mut short = vec![laser_mode()];
    short.extend(pattern("", [Zoom, Pan, Tilt], 2));
    let mut long = vec![laser_mode()];
    long.extend(pattern(" A", [Zoom, Pan, Tilt], 2));
    long.push(plain(20, "Largest size while zooming A"));
    long.extend(pattern(" B", [Zoom2, Pan2, Tilt2], 30));
    long.push(plain(48, "Largest size while zooming B"));
    FixtureProfile {
        id: "shehds/3w-rgb-laser".into(),
        manufacturer: "Shehds".into(),
        name: "3W RGB laser (12/25 channels)".into(),
        aliases: vec!["3000mW RGB Laser".into()],
        categories: vec!["Laser".into()],
        modes: vec![mode("12 channel", short), mode("25 channel", long)],
        source: Some(Source {
            library: "Shehds manual".into(),
            url: "https://shehds.com".into(),
            ..Source::default()
        }),
    }
}

fn mode(name: &str, channels: Vec<Channel>) -> Mode {
    Mode {
        name: name.into(),
        channels,
        pixels: Vec::new(),
    }
}

fn range(from: u8, to: u8, label: &str) -> Range {
    Range {
        from,
        to,
        label: label.into(),
        ..Range::default()
    }
}

/// A part of the channel in which the laser moves or changes the pattern by itself.
fn program(from: u8, to: u8, label: &str) -> Range {
    Range {
        moves: true,
        ..range(from, to, label)
    }
}

/// Starts at 0, which every channel of this laser has as its resting place.
fn channel(attribute: Attribute, label: &str, ranges: Vec<Range>) -> Channel {
    Channel {
        label: label.into(),
        default: 0.0,
        ranges,
        ..Channel::new(attribute)
    }
}

fn other(number: u8, label: &str, ranges: Vec<Range>) -> Channel {
    channel(Other(OtherId(number)), label, ranges)
}

fn plain(number: u8, label: &str) -> Channel {
    other(number, label, Vec::new())
}

fn laser_mode() -> Channel {
    Channel {
        // Manual control, so that highlighting the laser shows its pattern.
        highlight: Some(62.0 / 255.0),
        ..other(
            1,
            "Laser",
            vec![
                range(0, 41, "Laser off"),
                range(42, 83, "On"),
                program(84, 125, "Auto animations"),
                program(126, 167, "Auto beams"),
                program(168, 209, "Sound beams"),
                program(210, 251, "Sound animations"),
                // The same as 42 to 83, so it needs no choice of its own.
                range(252, 255, ""),
            ],
        )
    }
}

/// A fixed value on the first part of the channel, and movements under a name of their own on the
/// rest.
fn split(
    attribute: Attribute,
    [from, to]: [u8; 2],
    number: u8,
    label: &str,
    movements: &[(u8, u8, &str)],
) -> Channel {
    let level = |attribute, start, end| {
        Some(Level {
            attribute,
            start,
            end,
        })
    };
    let mut ranges = vec![Range {
        level: level(attribute, 0.0, 1.0),
        ..range(from, to, "")
    }];
    ranges.extend(movements.iter().map(|(from, to, label)| Range {
        level: level(
            Other(OtherId(number)),
            f32::from(*from) / 255.0,
            f32::from(*to) / 255.0,
        ),
        ..program(*from, *to, label)
    }));
    Channel {
        default: 0.5,
        ..channel(attribute, label, ranges)
    }
}

/// The eleven channels of one pattern. `first` is the first free number for a function that Hertz
/// has no name for.
fn pattern(which: &str, [size, across, up]: [Attribute; 3], first: u8) -> Vec<Channel> {
    let name = |text: &str| format!("{text}{which}");
    let groups = (0..8u8).map(|i| range(i * 32, i * 32 + 31, &format!("Group {}", i + 1)));
    let patterns = (0..16u8).map(|i| range(i * 16, i * 16 + 15, &format!("Pattern {}", i + 1)));
    let flip = |number, label: &str| {
        other(
            number,
            &name(label),
            vec![
                range(0, 0, "Off"),
                range(1, 127, "Angle"),
                range(128, 255, "Turning"),
            ],
        )
    };
    vec![
        other(first, &name("Pattern group"), groups.collect()),
        other(first + 1, &name("Pattern"), patterns.collect()),
        other(
            first + 2,
            &name("Rotation"),
            vec![
                range(0, 0, "Off"),
                range(1, 127, "Angle"),
                range(128, 191, "Turning, reverse"),
                range(192, 255, "Turning, forward"),
            ],
        ),
        flip(first + 3, "Horizontal flip"),
        flip(first + 4, "Vertical flip"),
        split(
            across,
            [1, 127],
            first + 5,
            &name("Horizontal movement"),
            &[(128, 255, "Moving")],
        ),
        split(
            up,
            [1, 127],
            first + 6,
            &name("Vertical movement"),
            &[(128, 255, "Moving")],
        ),
        split(
            size,
            [0, 63],
            first + 7,
            &name("Size movement"),
            &[
                (64, 127, "Shrinking"),
                (128, 191, "Growing"),
                (192, 255, "Shrinking and growing"),
            ],
        ),
        other(
            first + 8,
            &name("Drawing"),
            vec![range(0, 127, "Drawing 1"), range(128, 255, "Drawing 2")],
        ),
        other(
            first + 9,
            &name("Scan"),
            vec![range(0, 127, "Scan speed"), range(128, 255, "Dots")],
        ),
        other(
            first + 10,
            &name("Color"),
            vec![
                range(0, 63, "Fixed color"),
                range(64, 127, "Changing color"),
                range(128, 191, "Rainbow"),
                range(192, 255, "Drawn colors"),
            ],
        ),
    ]
}
