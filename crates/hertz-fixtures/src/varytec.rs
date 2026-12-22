//! Lights from Varytec that are in no library, written down from their manuals.

use hertz_model::{
    Attribute, Attribute::*, Channel, FixtureProfile, Level, Mode, OtherId, Pixel, Range, Source,
};

/// The white bar in the middle. It is the first zone in every mode.
const BAR: Option<u16> = Some(0);
/// The colour LEDs, in the modes where all of them do the same.
const WASH: Option<u16> = Some(1);
/// Channels for all segments together.
const ALL: Option<u16> = None;

/// A strobe with a white bar between two rows of colour segments. The dimmer of the bar is its
/// white, so that a colour for the whole light does not turn the bar white as well.
pub fn nerve_strobe() -> FixtureProfile {
    let short = vec![bar_dimmer(), strobe(BAR), macros(WASH)];
    let mut simple = vec![bar_dimmer(), strobe(BAR), dimmer(WASH), macros(WASH)];
    simple.extend(patterns(WASH));

    let bar = || vec![bar_dimmer(), strobe(BAR), pulse()];
    let mut colour = bar();
    colour.extend([dimmer(WASH), strobe(WASH)]);
    colour.extend(rgbw(WASH));
    colour.push(macros(WASH));
    colour.extend(patterns(WASH));

    let mut halves = bar();
    halves.extend([dimmer(ALL), strobe(ALL)]);
    halves.extend([1, 2].into_iter().flat_map(|half| rgbw(Some(half))));
    halves.push(macros(ALL));
    halves.extend(patterns(ALL));

    let segments = |own_dimmers: bool| {
        let mut all = bar();
        all.extend([dimmer(ALL), strobe(ALL), macros(ALL)]);
        all.extend(patterns(ALL));
        for segment in 1..=12 {
            all.extend(own_dimmers.then(|| Channel {
                // The dimmer for all segments is in front of it.
                default: 1.0,
                ..dimmer(Some(segment))
            }));
            all.extend(rgbw(Some(segment)));
        }
        all
    };

    FixtureProfile {
        id: "varytec/colors-nervestrobe-hp".into(),
        manufacturer: "Varytec".into(),
        name: "Colors NerveStrobe HP".into(),
        aliases: vec!["Nerve Strobe".into()],
        categories: vec!["Strobe".into()],
        modes: vec![
            mode(short, around()),
            mode(simple, around()),
            mode(colour, around()),
            mode(
                halves,
                rows(["Segments 1-6".into(), "Segments 7-12".into()]),
            ),
            mode(segments(false), rows(numbers())),
            mode(segments(true), rows(numbers())),
        ],
        source: Some(Source {
            library: "Varytec manual".into(),
            url: "https://www.thomann.de".into(),
            ..Source::default()
        }),
    }
}

fn numbers() -> [String; 12] {
    std::array::from_fn(|i| format!("Segment {}", i + 1))
}

fn mode(channels: Vec<Channel>, pixels: Vec<Pixel>) -> Mode {
    Mode {
        name: format!("{} channel", channels.len()),
        channels,
        pixels,
    }
}

/// The bar, which has a dimmer of its own.
fn bar() -> Pixel {
    Pixel {
        label: "White bar".into(),
        x: 2.5,
        y: 1.0,
        width: 6.0,
        apart: true,
        ..Pixel::default()
    }
}

/// The bar in front of colours that all do the same.
fn around() -> Vec<Pixel> {
    let colours = Pixel {
        label: "Colors".into(),
        height: 3.0,
        apart: false,
        ..bar()
    };
    vec![bar(), colours]
}

/// The bar, with half of the segments above it and the other half below.
fn rows<const N: usize>(labels: [String; N]) -> Vec<Pixel> {
    let across = N / 2;
    let width = 6.0 / across as f32;
    let segments = labels.into_iter().enumerate().map(|(i, label)| Pixel {
        label,
        x: (i % across) as f32 * width + (width - 1.0) / 2.0,
        y: (i / across) as f32 * 2.0,
        width,
        ..Pixel::default()
    });
    std::iter::once(bar()).chain(segments).collect()
}

fn channel(attribute: Attribute, label: &str, pixel: Option<u16>) -> Channel {
    Channel {
        label: label.into(),
        default: 0.0,
        pixel,
        ..Channel::new(attribute)
    }
}

fn bar_dimmer() -> Channel {
    Channel {
        default: 1.0,
        ..channel(White, "White bar", BAR)
    }
}

fn dimmer(pixel: Option<u16>) -> Channel {
    channel(Dimmer, "Dimmer", pixel)
}

/// How long each flash of a constant strobe is, from 7 to 650 ms.
fn pulse() -> Channel {
    channel(Other(OtherId(1)), "Flash length", BAR)
}

/// The colours start at full, because the dimmer keeps them dark.
fn rgbw(pixel: Option<u16>) -> [Channel; 4] {
    [Red, Green, Blue, White].map(|colour| Channel {
        default: if colour == White { 0.0 } else { 1.0 },
        ..channel(colour, "", pixel)
    })
}

fn range(from: u8, to: u8, label: &str) -> Range {
    Range {
        from,
        to,
        label: label.into(),
        ..Range::default()
    }
}

fn strobe(pixel: Option<u16>) -> Channel {
    let level = |attribute, start, end| {
        Some(Level {
            attribute,
            start,
            end,
        })
    };
    Channel {
        default: 1.0,
        ranges: vec![
            Range {
                level: level(Shutter, 1.0, 1.0),
                ..range(0, 5, "Open")
            },
            Range {
                level: level(Shutter, 0.0, 0.0),
                ..range(6, 10, "Closed")
            },
            range(11, 33, "Pulses, getting faster"),
            range(34, 56, "Random, getting brighter"),
            range(57, 79, "Random, getting darker"),
            range(80, 102, "Random strobe"),
            range(103, 127, "Bursts, 5 s to 1 s"),
            Range {
                level: level(Strobe, 0.0, 1.0),
                hertz: Some([1.0, 20.0]),
                ..range(128, 250, "Strobe")
            },
            // The same as 0 to 5, so it needs no choice of its own.
            range(251, 255, ""),
        ],
        ..channel(Shutter, "Strobe", pixel)
    }
}

/// Fixed colours, which win over red, green, blue and white.
fn macros(pixel: Option<u16>) -> Channel {
    let colours = [
        ("Red", "#ff0000"),
        ("Amber", "#ff7f00"),
        ("Warm yellow", "#ffb000"),
        ("Yellow", "#ffff00"),
        ("Green", "#00ff00"),
        ("Turquoise", "#00ff90"),
        ("Cyan", "#00ffff"),
        ("Blue", "#0000ff"),
        ("Lavender", "#7f60ff"),
        ("Mauve", "#b060ff"),
        ("Magenta", "#ff00ff"),
        ("Pink", "#ff60b0"),
        ("Warm white", "#ffd9a0"),
        ("White", "#ffffff"),
        ("Cold white", "#dfeaff"),
    ];
    let mut ranges = vec![range(0, 5, "Off")];
    ranges.extend(colours.iter().zip(0u8..).map(|((label, colour), i)| Range {
        colours: vec![(*colour).into()],
        ..range(6 + 8 * i, 13 + 8 * i, label)
    }));
    ranges.extend([
        range(126, 127, "Changing colors"),
        range(128, 192, "Changing colors, 1 to 12"),
        range(193, 255, "Fading colors"),
    ]);
    Channel {
        ranges,
        ..channel(ColourPreset, "Color macro", pixel)
    }
}

/// Built-in patterns of the segments, and their speed.
fn patterns(pixel: Option<u16>) -> [Channel; 2] {
    let mut ranges = vec![range(0, 10, "Off")];
    let patterns = (1u8..=16).map(|number| {
        let from = 11 + (number - 1) * 15;
        range(from, from + 14, &format!("Pattern {number}"))
    });
    ranges.extend(patterns);
    // The same as 0 to 10.
    ranges.push(range(251, 255, ""));
    [
        Channel {
            ranges,
            ..channel(Effect, "Pattern", pixel)
        },
        channel(EffectSpeed, "Pattern speed", pixel),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_has_the_channels_of_the_manual() {
        let light = nerve_strobe();
        let counts = [3, 6, 12, 16, 56, 68];
        for (mode, count) in light.modes.iter().zip(counts) {
            assert_eq!(mode.channels.len(), count);
            assert_eq!(mode.name, format!("{count} channel"));
        }
        let at = |mode: usize, channel: usize| {
            let channel = &light.modes[mode].channels[channel - 1];
            (channel.attribute, channel.pixel)
        };
        assert_eq!(at(3, 13), (White, Some(2)));
        assert_eq!(at(3, 14), (ColourPreset, None));
        assert_eq!(at(4, 56), (White, Some(12)));
        assert_eq!(at(5, 64), (Dimmer, Some(12)));
    }

    #[test]
    fn the_segments_sit_above_and_below_the_bar() {
        let light = nerve_strobe();
        for mode in &light.modes[3..] {
            let zones = mode.zones();
            let half = (zones.len() - 1) / 2;
            assert!(zones[0].only_white && zones[0].place[1].abs() < 1e-6);
            let body = mode.body();
            assert!((zones[0].half[0] - body[0]).abs() < 1e-6);
            for (i, zone) in zones[1..].iter().enumerate() {
                assert!(zone.mixes && zone.half[0] <= body[0]);
                assert_eq!(zone.place[1] < 0.0, i < half);
            }
        }
    }
}
