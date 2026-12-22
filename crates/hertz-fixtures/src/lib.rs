//! Built-in generic fixtures. Importing real fixture files comes next.

use hertz_model::{Attribute, Attribute::*, Channel, FixtureProfile, Mode};

pub fn builtin() -> Vec<FixtureProfile> {
    vec![
        generic("dimmer", "Dimmer", &[Dimmer]),
        generic("rgb", "RGB", &[Red, Green, Blue]),
        generic("rgbw", "RGBW", &[Red, Green, Blue, White]),
        generic("dimmer-rgb", "Dimmer + RGB", &[Dimmer, Red, Green, Blue]),
        generic(
            "dimmer-rgbw-strobe",
            "Dimmer + RGBW + Strobe",
            &[Dimmer, Red, Green, Blue, White, Strobe],
        ),
        moving_head(),
    ]
}

fn channel(attribute: Attribute, fine: u8) -> Channel {
    Channel {
        fine,
        ..Channel::new(attribute)
    }
}

/// A light with its own dimmer starts white, so raising the dimmer always shows light.
fn white_behind_dimmer(mut channels: Vec<Channel>) -> Vec<Channel> {
    if channels.iter().any(|c| c.attribute == Dimmer) {
        for channel in &mut channels {
            if matches!(channel.attribute, Red | Green | Blue) {
                channel.default = 1.0;
            }
        }
    }
    channels
}

fn generic(id: &str, name: &str, attributes: &[Attribute]) -> FixtureProfile {
    FixtureProfile {
        id: format!("generic/{id}"),
        manufacturer: "Generic".into(),
        name: name.into(),
        aliases: Vec::new(),
        categories: Vec::new(),
        source: None,
        modes: vec![Mode {
            name: format!("{} channel", attributes.len()),
            channels: white_behind_dimmer(attributes.iter().map(|a| channel(*a, 0)).collect()),
            pixels: Vec::new(),
        }],
    }
}

fn moving_head() -> FixtureProfile {
    let mut channels = vec![
        channel(Pan, 0),
        channel(Pan, 1),
        channel(Tilt, 0),
        channel(Tilt, 1),
    ];
    channels.extend([Dimmer, Red, Green, Blue, White].map(|a| channel(a, 0)));
    FixtureProfile {
        id: "generic/moving-head-rgbw".into(),
        manufacturer: "Generic".into(),
        name: "Moving head RGBW (16-bit)".into(),
        aliases: Vec::new(),
        categories: vec!["Moving Head".into()],
        source: None,
        modes: vec![Mode {
            name: "9 channel".into(),
            channels: white_behind_dimmer(channels),
            pixels: Vec::new(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_are_valid_and_unique() {
        let profiles = builtin();
        let ids: std::collections::BTreeSet<_> = profiles.iter().map(|p| &p.id).collect();
        assert_eq!(ids.len(), profiles.len());
        let project = hertz_model::Project {
            profiles,
            ..Default::default()
        };
        project.validate().unwrap();
    }

    #[test]
    fn colour_starts_white_only_behind_a_dimmer() {
        for profile in builtin() {
            let channels = &profile.modes[0].channels;
            let start = |a| {
                channels
                    .iter()
                    .find(|c| c.attribute == a)
                    .map(|c| c.default)
            };
            match (start(Dimmer), start(Red)) {
                (Some(dimmer), Some(red)) => assert_eq!((dimmer, red), (0.0, 1.0)),
                (None, Some(red)) => assert_eq!(red, 0.0),
                _ => {}
            }
        }
    }
}
