//! Runs the control thread against a real engine and a controller made of memory.

use hertz_control::{
    ControlSettings, ControlStatus, Controls, LearnStep, MidiSink, MidiSystem, OnMidi, Port,
};
use hertz_engine::{Command, Engine, Event, Snapshot};
use hertz_model::{
    Action, ButtonMode, Control, ControlKind, ControlMap, Feedback, Mapping, MidiAddress,
};
use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Hardware {
    plugged: Vec<&'static str>,
    /// In use by another program.
    busy: bool,
    listeners: HashMap<String, OnMidi>,
    received: Vec<[u8; 3]>,
}

#[derive(Clone, Default)]
struct FakeMidi(Arc<Mutex<Hardware>>);

struct Listening(FakeMidi, String);

impl Drop for Listening {
    fn drop(&mut self) {
        self.0 .0.lock().unwrap().listeners.remove(&self.1);
    }
}

impl FakeMidi {
    fn plug(&self, names: &[&'static str]) {
        self.0.lock().unwrap().plugged = names.to_vec();
    }

    fn play(&self, name: &str, bytes: &[u8]) {
        let mut hardware = self.0.lock().unwrap();
        (hardware.listeners.get_mut(name).expect("not connected"))(bytes);
    }

    fn listeners(&self) -> usize {
        self.0.lock().unwrap().listeners.len()
    }

    fn received(&self) -> Vec<[u8; 3]> {
        self.0.lock().unwrap().received.clone()
    }
}

impl MidiSystem for FakeMidi {
    fn inputs(&mut self) -> Vec<Port> {
        let hardware = self.0.lock().unwrap();
        let ports = hardware.plugged.iter().map(|name| Port {
            id: name.to_string(),
            name: name.to_string(),
        });
        ports.collect()
    }

    fn outputs(&mut self) -> Vec<Port> {
        self.inputs()
    }

    fn listen(&mut self, port: &Port, on_midi: OnMidi) -> Result<Box<dyn Any>, String> {
        let mut hardware = self.0.lock().unwrap();
        if hardware.busy {
            return Err("In use".into());
        }
        hardware.listeners.insert(port.id.clone(), on_midi);
        Ok(Box::new(Listening(self.clone(), port.id.clone())))
    }

    fn open_output(&mut self, _: &Port) -> Result<Box<dyn MidiSink>, String> {
        Ok(Box::new(self.clone()))
    }
}

impl MidiSink for FakeMidi {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let bytes = bytes.try_into().map_err(|_| "Wrong length")?;
        self.0.lock().unwrap().received.push(bytes);
        Ok(())
    }
}

struct Desk {
    engine: Engine,
    controls: Arc<OnceLock<Controls>>,
    midi: FakeMidi,
    reports: Arc<Mutex<Vec<ControlStatus>>>,
}

impl Desk {
    fn start(mappings: Vec<Mapping>, plugged: &[&'static str]) -> Self {
        let controls: Arc<OnceLock<Controls>> = Arc::default();
        let listener = controls.clone();
        let engine = Engine::start(move |event| {
            let Some(controls) = listener.get() else {
                return;
            };
            match event {
                Event::Changed(show) => controls.show_changed(Arc::from(show)),
                Event::Frame(frame) => controls.live(&frame),
            }
        });
        let midi = FakeMidi::default();
        midi.plug(plugged);
        let reports: Arc<Mutex<Vec<ControlStatus>>> = Arc::default();
        let (hardware, sink) = (midi.clone(), reports.clone());
        let started = Controls::start(
            engine.clone(),
            move || hardware,
            ControlSettings::default(),
            move |status| sink.lock().unwrap().push(status.clone()),
        );
        assert!(controls.set(started).is_ok());
        let desk = Self {
            engine,
            controls,
            midi,
            reports,
        };
        desk.map(mappings);
        desk
    }

    fn map(&self, mappings: Vec<Mapping>) {
        let controls = ControlMap {
            layers: Vec::new(),
            mappings,
        };
        self.engine
            .apply(Command::SetControls { controls })
            .unwrap();
    }

    fn controls(&self) -> &Controls {
        self.controls.get().unwrap()
    }

    fn status(&self) -> ControlStatus {
        self.controls().status().unwrap()
    }

    fn show(&self) -> Snapshot {
        self.engine.snapshot().unwrap()
    }

    /// Waits for something that happens on other threads.
    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{what} never happened: {:?}",
                self.status()
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn pad(device: &str) -> Control {
    Control::Midi {
        device: device.into(),
        address: MidiAddress::Note {
            channel: 1,
            note: 5,
        },
        kind: ControlKind::Button,
    }
}

fn hold_blackout(control: Control) -> Mapping {
    Mapping {
        id: 1,
        layer: None,
        control,
        action: Action::Blackout,
        button: ButtonMode::Hold,
        low: 0.0,
        high: 1.0,
        pickup: true,
        feedback: Some(Feedback {
            off: 0,
            on: 9,
            blink: false,
        }),
    }
}

#[test]
fn a_controller_works_again_after_it_was_unplugged() {
    let desk = Desk::start(vec![hold_blackout(pad("Pad"))], &["Pad", "DJ mixer"]);
    desk.until("connecting", |d| d.midi.listeners() == 1);
    desk.until("the dark light", |d| d.midi.received() == [[0x90, 5, 0]]);
    desk.midi.play("Pad", &[0x90, 5, 100]);
    desk.until("the blackout", |d| d.show().blackout);
    desk.until("the light", |d| {
        d.midi.received().last() == Some(&[0x90, 5, 9])
    });

    // Unplugged with the button down. The blackout must not stay on.
    desk.midi.plug(&["DJ mixer"]);
    desk.until("the release", |d| !d.show().blackout);
    desk.until("the missing controller", |d| {
        d.status().devices[0].port.is_none()
    });

    desk.midi.plug(&["DJ mixer", "Pad"]);
    desk.until("reconnecting", |d| d.midi.listeners() == 1);
    desk.midi.play("Pad", &[0x90, 5, 100]);
    desk.until("the second blackout", |d| d.show().blackout);
}

#[test]
fn learning_listens_to_every_controller_and_pauses_the_mappings() {
    let desk = Desk::start(vec![hold_blackout(pad("Pad"))], &["Pad", "Knobs"]);
    desk.until("connecting", |d| d.midi.listeners() == 1);
    desk.controls().learn(true);
    desk.until("listening to all", |d| d.midi.listeners() == 2);
    desk.midi.play("Pad", &[0x90, 5, 100]);
    assert_eq!(desk.status().learn, Some(LearnStep::Waiting));
    assert!(!desk.show().blackout);

    for value in [10, 20, 30, 40] {
        desk.midi.play("Knobs", &[0xB2, 7, value]);
    }
    let control = Control::Midi {
        device: "Knobs".into(),
        address: MidiAddress::Cc {
            channel: 3,
            controller: 7,
        },
        kind: ControlKind::Fader,
    };
    let learned = Some(LearnStep::Learned { control });
    assert_eq!(desk.status().learn, learned);
    // The controller that the project does not use is let go.
    desk.until("closing", |d| d.midi.listeners() == 1);
    desk.until("the report", |d| {
        d.reports.lock().unwrap().iter().any(|s| s.learn == learned)
    });

    desk.controls().learn(true);
    desk.controls().key("KeyQ".into(), true);
    let control = Control::Key {
        code: "KeyQ".into(),
    };
    assert_eq!(desk.status().learn, Some(LearnStep::Learned { control }));
}

#[test]
fn a_port_can_be_chosen_by_hand_and_a_busy_one_is_reported() {
    let desk = Desk::start(vec![hold_blackout(pad("Pad"))], &["Pad A", "Pad B"]);
    // The first scan can come before the mappings, and then no device is listed yet.
    desk.until("the device", |d| !d.status().devices.is_empty());
    assert_eq!(desk.status().ports, ["Pad A", "Pad B"]);
    assert_eq!(desk.status().devices[0].port, None);

    desk.midi.0.lock().unwrap().busy = true;
    let ports = [("Pad".to_owned(), "Pad B".to_owned())].into();
    desk.controls().set_settings(ControlSettings { ports });
    desk.until("the error", |d| {
        d.status().devices[0].error.as_deref() == Some("In use")
    });
    // The other program closes it.
    desk.midi.0.lock().unwrap().busy = false;
    desk.until("connecting", |d| {
        d.status().devices[0].port.as_deref() == Some("Pad B")
    });
    desk.midi.play("Pad B", &[0x90, 5, 100]);
    desk.until("the blackout", |d| d.show().blackout);
}

#[test]
fn a_fast_fader_ends_where_it_stopped() {
    let control = Control::Midi {
        device: "Pad".into(),
        address: MidiAddress::PitchBend { channel: 1 },
        kind: ControlKind::Fader,
    };
    let mut fader = hold_blackout(control);
    fader.action = Action::GrandMaster;
    fader.pickup = false;
    let desk = Desk::start(vec![fader], &["Pad"]);
    desk.until("connecting", |d| d.midi.listeners() == 1);
    for value in (0..=127u8).rev().cycle().take(128 * 40) {
        desk.midi.play("Pad", &[0xE0, 0, value]);
    }
    desk.until("the end of the movement", |d| d.show().grand_master == 0.0);
}
