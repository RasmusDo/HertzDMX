//! Turns projects from older versions of Hertz into the current shape.

use crate::ProjectError;
use hertz_model::PROJECT_VERSION;
use serde::de::Error;
use serde_json::Value;

/// The first step takes version 1 to 2, the next one 2 to 3, and so on. Leave a step empty when old
/// projects already fit. Never change a step once it is in use, because shows on disk rely on it.
/// Before raising the version, save a show with the old one in `tests/shows`.
const STEPS: [fn(&mut Value); PROJECT_VERSION as usize - 1] = [
    count_fine_bytes,
    timelines_are_new,
    palettes_are_new,
    laser_limits_are_new,
    touch_pages_are_new,
    random_effects_are_new,
    patterns_are_new,
    sizes_are_new,
    zones_are_new,
    patterns_inside_are_new,
    visuals_are_new,
];

pub fn upgrade(show: &mut Value) -> Result<(), ProjectError> {
    let version = show["version"]
        .as_u64()
        .filter(|version| *version > 0)
        .ok_or_else(|| serde_json::Error::custom("the version is missing"))?;
    if version > u64::from(PROJECT_VERSION) {
        return Err(ProjectError::TooNew);
    }
    for step in &STEPS[version as usize - 1..] {
        step(show);
    }
    show["version"] = PROJECT_VERSION.into();
    Ok(())
}

/// The very first build only said whether a channel was a fine byte. Later builds say which one.
fn count_fine_bytes(show: &mut Value) {
    for profile in items(&mut show["profiles"]) {
        for mode in items(&mut profile["modes"]) {
            for channel in items(&mut mode["channels"]) {
                if let Some(fine) = channel.get_mut("fine") {
                    if let Some(is_fine) = fine.as_bool() {
                        *fine = u8::from(is_fine).into();
                    }
                }
            }
        }
    }
}

/// Version 3 added timelines, and older shows have none.
fn timelines_are_new(_: &mut Value) {}

/// Version 4 added palettes, and older shows have none.
fn palettes_are_new(_: &mut Value) {}

/// Version 5 added laser limits. The engine gives them to every laser that has none.
fn laser_limits_are_new(_: &mut Value) {}

/// Version 6 added touch pages, and older shows have none.
fn touch_pages_are_new(_: &mut Value) {}

/// Version 7 added curves that pick lights at random, and older shows have none.
fn random_effects_are_new(_: &mut Value) {}

/// Version 8 added patterns to effects. Older effects travel in the order their lights were picked.
fn patterns_are_new(_: &mut Value) {}

/// Version 9 added a size to every light on the stage. Without one it is drawn as large as before.
fn sizes_are_new(_: &mut Value) {}

/// Version 10 can use the zones of a light by themselves. Older shows only have whole lights, which
/// still set all of their zones. Scenes can also say which of their colours a palette replaces, which
/// is found by itself in older ones.
fn zones_are_new(_: &mut Value) {}

/// Version 11 can run a pattern inside each light, and play an effect only during a part of a loop.
/// Older effects run over all zones as one picture, and play all the time.
fn patterns_inside_are_new(_: &mut Value) {}

/// Version 12 has buttons that let the lights react to music, and older shows have none.
fn visuals_are_new(_: &mut Value) {}

fn items(list: &mut Value) -> impl Iterator<Item = &mut Value> {
    let objects = list.as_array_mut().into_iter().flatten();
    // Writing a key into anything but an object would panic. Damaged data is reported later.
    objects.filter(|item| item.is_object())
}
