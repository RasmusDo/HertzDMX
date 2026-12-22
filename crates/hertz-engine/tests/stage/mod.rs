//! A show on a clock the test controls.

use hertz_engine::{Rendered, Show};
use serde_json::{json, Value};
use std::time::Duration;

pub struct Stage {
    pub show: Show,
    pub now: u64,
}

impl Stage {
    /// Fixtures get the numbers 1, 2, 3 and so on, and follow each other from channel 1.
    pub fn new(profiles: &[&str]) -> Self {
        let mut stage = Self {
            show: Show::default(),
            now: 0,
        };
        stage.show.advance(Duration::ZERO);
        for id in profiles {
            stage.patch(&format!("generic/{id}"), 0, 1);
        }
        stage
    }

    /// Adds lights from the library after the others.
    pub fn patch(&mut self, id: &str, mode: usize, count: usize) {
        let library = hertz_fixtures::builtin();
        let profile = library.iter().find(|p| p.id == id).unwrap();
        self.send(json!({
            "type": "patch", "profile": profile, "mode": mode, "name": "", "count": count,
            "universe": 1, "address": null,
        }));
    }

    pub fn dimmers(count: usize) -> Self {
        Self::new(&vec!["dimmer"; count])
    }

    pub fn try_send(&mut self, command: Value) -> Result<(), String> {
        self.show.apply(serde_json::from_value(command).unwrap())
    }

    pub fn send(&mut self, command: Value) {
        self.try_send(command.clone())
            .unwrap_or_else(|error| panic!("{command}: {error}"));
    }

    pub fn set(&mut self, fixture: u32, values: Value) {
        self.send(
            json!({ "type": "setValues", "fixtures": [fixture], "values": values, "gesture": 0 }),
        );
    }

    pub fn effect(&mut self, effect: Value) {
        self.send(json!({ "type": "saveEffect", "effect": effect }));
    }

    /// Stores a scene from levels of fixture 1, with a fade and a wait for each step, and leaves
    /// the programmer empty.
    pub fn scene(&mut self, settings: Value, steps: &[(f32, Value, Value)]) {
        let scene = self.show.project().scenes.len() + 1;
        for (i, (level, fade, wait)) in steps.iter().enumerate() {
            self.set(1, json!({ "dimmer": level }));
            let timing = json!({ "fade": fade, "wait": wait });
            if i == 0 {
                self.send(json!({ "type": "createScene", "name": "Scene" }));
                self.send(
                    json!({ "type": "setStepTiming", "scene": scene, "step": 1, "timing": timing }),
                );
            } else {
                self.send(json!({ "type": "addStep", "scene": scene, "timing": timing }));
            }
        }
        let mut all = json!({ "name": "Scene", "loop": true, "fadeOut": ms(0) });
        for (key, value) in settings.as_object().unwrap() {
            all[key] = value.clone();
        }
        self.send(json!({ "type": "setSceneSettings", "scene": scene, "settings": all }));
        self.send(json!({ "type": "clearProgrammer" }));
    }

    /// Moves on in frames of 25 ms, like the real engine.
    pub fn wait(&mut self, ms: u64) {
        let end = self.now + ms;
        while self.now < end {
            self.now = (self.now + 25).min(end);
            self.show.advance(Duration::from_millis(self.now));
        }
    }

    pub fn frame(&self) -> Rendered {
        self.show.render()
    }

    pub fn dmx<const N: usize>(&self) -> [u8; N] {
        self.frame().universes[&1][..N].try_into().unwrap()
    }
}

pub fn ms(value: u32) -> Value {
    json!({ "unit": "ms", "value": value })
}

pub fn beats(value: f32) -> Value {
    json!({ "unit": "beats", "value": value })
}
