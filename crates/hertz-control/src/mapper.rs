use crate::midi::{self, Message, MAX_FINE};
use hertz_engine::{Command, Snapshot};
use hertz_model::{
    Action, ActionShape, ButtonMode, Control, ControlKind, Feedback, LayerId, Mapping, MappingId,
    MidiAddress,
};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How close a fader must be to the current level to take over.
const PICKUP: f32 = 2.0 / 127.0;
/// Movements closer together than this are one undo step.
const GESTURE_GAP: Duration = Duration::from_millis(500);
/// One step of an endless knob. 128 steps cover the whole range.
const STEP: f32 = 1.0 / 128.0;
/// A motor fader is left alone for this long after the user moved it.
const HANDS_OFF: Duration = Duration::from_millis(300);
const BLINK: Duration = Duration::from_millis(400);
/// Keeps gestures apart from those of the interface, which count up from the current time.
const FIRST_GESTURE: u64 = 1 << 63;

#[derive(Debug, Clone, Copy)]
pub enum Input<'a> {
    Key { code: &'a str, pressed: bool },
    Midi { device: &'a str, message: Message },
}

enum Signal {
    Press(bool),
    Position(f32),
    Steps(i32),
}

/// A place on a controller, whatever it is mapped to.
type Place = (String, MidiAddress);

/// What a control on a controller shows now, from 0 to `MAX_FINE`.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    value: u16,
    /// Lights go out when their mapping goes. A fader stays where it is.
    is_light: bool,
}

struct Held {
    mapping: Mapping,
    /// The level to return to when a held button is released.
    restore: Option<f32>,
}

/// Level changes that follow each other closely.
struct Gesture {
    id: u64,
    last: Instant,
    /// Newer than the snapshot, which can lag behind a fast movement.
    levels: Vec<(Action, f32)>,
}

/// Turns input into commands. It has no clock, threads or devices of its own.
pub struct Mapper {
    /// The layer switched on last comes last and wins.
    layers: Vec<LayerId>,
    held: Vec<Held>,
    positions: HashMap<Place, f32>,
    /// The level each fader set last, while it is in step with the show.
    in_step: HashMap<MappingId, f32>,
    /// First halves of fine values, waiting for the second.
    high_bytes: HashMap<Place, u8>,
    gesture: Option<Gesture>,
    next_gesture: u64,
    shown: HashMap<Place, Shown>,
    moved: HashMap<Place, Instant>,
    started: Instant,
}

impl Mapper {
    pub fn new(now: Instant) -> Self {
        Self {
            layers: Vec::new(),
            held: Vec::new(),
            positions: HashMap::new(),
            in_step: HashMap::new(),
            high_bytes: HashMap::new(),
            gesture: None,
            next_gesture: FIRST_GESTURE,
            shown: HashMap::new(),
            moved: HashMap::new(),
            started: now,
        }
    }

    pub fn layers(&self) -> &[LayerId] {
        &self.layers
    }

    pub fn set_layer(&mut self, layer: LayerId, on: bool) {
        self.layers.retain(|id| *id != layer);
        if on {
            self.layers.push(layer);
        }
    }

    /// Forgets layers that are no longer in the show.
    pub fn show_changed(&mut self, show: &Snapshot) {
        let known = &show.project.controls.layers;
        self.layers.retain(|id| known.iter().any(|l| l.id == *id));
    }

    pub fn handle(&mut self, input: Input, now: Instant, show: &Snapshot) -> Vec<Command> {
        let high_byte = self.remember_high_byte(input);
        let mut signals = Vec::new();
        for mapping in &show.project.controls.mappings {
            if let Some(signal) = signal(&mapping.control, input, high_byte) {
                signals.push((mapping, signal));
            }
        }

        let mut commands = Vec::new();
        // A release belongs to whatever the press started, even if the mappings changed since.
        if is_release(input) || matches!(input, Input::Midi { .. }) {
            let touched = |control: &Control| is_button_signal(control, input, high_byte);
            commands.extend(self.release_where(touched, now));
        } else if self
            .held
            .iter()
            .any(|h| is_button_signal(&h.mapping.control, input, high_byte))
        {
            // The system repeats a key that is held down.
            return commands;
        }

        let top = signals
            .iter()
            .filter_map(|(mapping, _)| self.rank(mapping))
            .max();
        signals.retain(|(mapping, _)| top.is_some() && self.rank(mapping) == top);
        for (mapping, signal) in &signals {
            match *signal {
                Signal::Press(true) => commands.extend(self.press(mapping, now, show)),
                Signal::Press(false) => {}
                Signal::Position(position) => {
                    commands.extend(self.slide(mapping, position, now, show));
                }
                Signal::Steps(steps) => commands.extend(self.turn(mapping, steps, now, show)),
            }
        }
        for (mapping, signal) in signals {
            let Some(place) = place(&mapping.control) else {
                continue;
            };
            match signal {
                // The controller may have changed its own light, so it is sent again.
                Signal::Press(_) => {
                    self.shown.remove(&place);
                }
                Signal::Position(position) => {
                    let shown = Shown {
                        value: fine(position),
                        is_light: false,
                    };
                    self.shown.insert(place.clone(), shown);
                    self.moved.insert(place.clone(), now);
                    self.positions.insert(place, position);
                }
                Signal::Steps(_) => {}
            }
        }
        commands
    }

    /// Lets go of every held key. Needed when the window loses the keyboard while a key is down.
    pub fn release_keys(&mut self, now: Instant) -> Vec<Command> {
        self.release_where(|control| matches!(control, Control::Key { .. }), now)
    }

    /// Lets go of everything held on a controller and forgets what it showed.
    pub fn release_device(&mut self, name: &str, now: Instant) -> Vec<Command> {
        self.forget_shown(name);
        self.positions.retain(|(device, _), _| device != name);
        self.release_where(
            |control| matches!(control, Control::Midi { device, .. } if device == name),
            now,
        )
    }

    /// Sends everything to this controller again at the next `feedback`.
    pub fn forget_shown(&mut self, name: &str) {
        self.shown.retain(|(device, _), _| device != name);
    }

    /// Messages that bring the lights and motor faders of all controllers up to date.
    pub fn feedback(&mut self, now: Instant, show: &Snapshot) -> Vec<(String, [u8; 3])> {
        let mut wanted: HashMap<Place, (u32, Shown)> = HashMap::new();
        for mapping in &show.project.controls.mappings {
            let (Some(rank), Some(feedback), Some(place)) = (
                self.rank(mapping),
                mapping.feedback,
                place(&mapping.control),
            ) else {
                continue;
            };
            if wanted.get(&place).is_some_and(|(other, _)| *other >= rank) {
                continue;
            }
            let shown = Shown {
                value: self.shown_value(mapping, feedback, now, show),
                is_light: !is_fader(&mapping.control),
            };
            wanted.insert(place, (rank, shown));
        }

        let mut messages = Vec::new();
        let mut send = |place: &Place, value| {
            let bytes = midi::show(place.1, value);
            messages.extend(bytes.into_iter().map(|b| (place.0.clone(), b)));
        };
        self.shown.retain(|place, shown| {
            let keep = wanted.contains_key(place) || !shown.is_light;
            if !keep && shown.value != 0 {
                send(place, 0);
            }
            keep
        });
        for (place, (_, shown)) in wanted {
            let hands_on = self
                .moved
                .get(&place)
                .is_some_and(|at| now.duration_since(*at) < HANDS_OFF);
            if hands_on || self.shown.get(&place) == Some(&shown) {
                continue;
            }
            send(&place, shown.value);
            self.shown.insert(place, shown);
        }
        messages
    }

    /// Higher wins. Empty when the mapping's layer is off.
    fn rank(&self, mapping: &Mapping) -> Option<u32> {
        match mapping.layer {
            None => Some(0),
            Some(layer) => {
                let index = self.layers.iter().position(|id| *id == layer)?;
                Some(index as u32 + 1)
            }
        }
    }

    /// Stores the first half of a fine value. Returns the stored half when `input` is the second.
    fn remember_high_byte(&mut self, input: Input) -> Option<u8> {
        let Input::Midi {
            device,
            message:
                Message::Cc {
                    channel,
                    controller,
                    value,
                },
        } = input
        else {
            return None;
        };
        let place = |controller| {
            let address = MidiAddress::Cc14 {
                channel,
                controller,
            };
            (device.to_owned(), address)
        };
        match controller {
            0..=31 => {
                self.high_bytes.insert(place(controller), value);
                None
            }
            32..=63 => self.high_bytes.get(&place(controller - 32)).copied(),
            _ => None,
        }
    }

    fn press(&mut self, mapping: &Mapping, now: Instant, show: &Snapshot) -> Option<Command> {
        let action = &mapping.action;
        let hold = mapping.button == ButtonMode::Hold;
        let current = self.current(action, now, show);
        let mut restore = None;
        let command = match (action.shape(), current) {
            (ActionShape::Trigger, _) => self.fire(action),
            (_, None) => None,
            (ActionShape::Switch, Some(level)) => {
                self.set(action, f32::from(hold || level < 0.5), now)
            }
            (ActionShape::Level, Some(level)) if hold => {
                // With two buttons on the same light, the second one must not remember the
                // level that the first one made.
                let first = self.held.iter().find(|h| is_hold(&h.mapping, action));
                restore = Some(first.and_then(|h| h.restore).unwrap_or(level));
                self.set(action, mapping.high, now)
            }
            (ActionShape::Level, Some(level)) => {
                let is_on = (level - mapping.high).abs() < PICKUP;
                self.set(action, if is_on { mapping.low } else { mapping.high }, now)
            }
        };
        self.held.push(Held {
            mapping: mapping.clone(),
            restore,
        });
        command
    }

    fn release_where(&mut self, matches: impl Fn(&Control) -> bool, now: Instant) -> Vec<Command> {
        let mut commands = Vec::new();
        while let Some(index) = self.held.iter().position(|h| matches(&h.mapping.control)) {
            let Held { mapping, restore } = self.held.remove(index);
            if let Some(place) = place(&mapping.control) {
                self.shown.remove(&place);
            }
            let action = &mapping.action;
            let still_held = self.held.iter().any(|h| is_hold(&h.mapping, action));
            if !is_hold(&mapping, action) || still_held {
                continue;
            }
            let level = match action.shape() {
                ActionShape::Trigger => None,
                ActionShape::Switch => Some(0.0),
                ActionShape::Level => restore,
            };
            commands.extend(level.and_then(|level| self.set(action, level, now)));
        }
        commands
    }

    fn slide(
        &mut self,
        mapping: &Mapping,
        position: f32,
        now: Instant,
        show: &Snapshot,
    ) -> Option<Command> {
        let action = &mapping.action;
        let previous = self.positions.get(&place(&mapping.control)?).copied();
        if action.shape() != ActionShape::Level {
            // A fader acts like a button when it passes the middle.
            let was_on = previous? >= 0.5;
            let is_on = position >= 0.5;
            if was_on == is_on {
                return None;
            }
            return match action.shape() {
                ActionShape::Trigger if is_on => self.fire(action),
                ActionShape::Trigger => None,
                _ => self.set(action, f32::from(is_on), now),
            };
        }
        let current = self.current(action, now, show)?;
        let level = |position: f32| mapping.low + position * (mapping.high - mapping.low);
        let next = level(position);
        let takes_over = !mapping.pickup
            || (next - current).abs() <= PICKUP
            || self
                .in_step
                .get(&mapping.id)
                .is_some_and(|last| (last - current).abs() <= PICKUP)
            || previous.is_some_and(|p| (level(p) - current) * (next - current) <= 0.0);
        if !takes_over {
            self.in_step.remove(&mapping.id);
            return None;
        }
        self.in_step.insert(mapping.id, next);
        self.set(action, next, now)
    }

    fn turn(
        &mut self,
        mapping: &Mapping,
        steps: i32,
        now: Instant,
        show: &Snapshot,
    ) -> Option<Command> {
        if mapping.action.shape() != ActionShape::Level {
            return None;
        }
        let (low, high) = (mapping.low, mapping.high);
        let next = self.current(&mapping.action, now, show)? + steps as f32 * STEP * (high - low);
        self.set(
            &mapping.action,
            next.clamp(low.min(high), low.max(high)),
            now,
        )
    }

    /// The level of an action, or 1.0 and 0.0 for on and off. Empty when it has nothing to act on.
    fn current(&self, action: &Action, now: Instant, show: &Snapshot) -> Option<f32> {
        let recent = self
            .gesture
            .iter()
            .filter(|g| now.duration_since(g.last) < GESTURE_GAP)
            .flat_map(|g| &g.levels)
            .find(|(a, _)| a == action);
        if let Some((_, level)) = recent {
            return Some(*level);
        }
        match action {
            Action::ClearProgrammer | Action::Undo | Action::Redo => None,
            Action::Blackout => Some(f32::from(show.blackout)),
            Action::Layer { layer } => Some(f32::from(self.layers.contains(layer))),
            Action::GrandMaster => Some(show.grand_master),
            // Fixtures can differ. The first one stands for all of them.
            Action::Level {
                fixtures,
                attribute,
            } => fixtures.iter().find_map(|id| {
                let mode = show.project.mode_of(show.project.fixture(*id)?)?;
                let channel = mode.channels.iter().find(|c| c.attribute == *attribute)?;
                let programmed = show.programmer.get(id).and_then(|v| v.get(attribute));
                Some(programmed.copied().unwrap_or(channel.default))
            }),
        }
    }

    fn fire(&mut self, action: &Action) -> Option<Command> {
        // Levels may be different afterwards, so they are read again.
        self.gesture = None;
        match action {
            Action::ClearProgrammer => Some(Command::ClearProgrammer),
            Action::Undo => Some(Command::Undo),
            Action::Redo => Some(Command::Redo),
            Action::Blackout
            | Action::GrandMaster
            | Action::Level { .. }
            | Action::Layer { .. } => None,
        }
    }

    fn set(&mut self, action: &Action, level: f32, now: Instant) -> Option<Command> {
        let command = match action {
            Action::Blackout => return Some(Command::SetBlackout { on: level >= 0.5 }),
            Action::Layer { layer } => {
                self.set_layer(*layer, level >= 0.5);
                return None;
            }
            Action::ClearProgrammer | Action::Undo | Action::Redo => return None,
            Action::GrandMaster => {
                self.remember(action, level, now);
                Command::SetGrandMaster { value: level }
            }
            Action::Level {
                fixtures,
                attribute,
            } => Command::SetValues {
                fixtures: fixtures.clone(),
                values: [(*attribute, level)].into(),
                gesture: self.remember(action, level, now),
            },
        };
        Some(command)
    }

    /// Adds a level change to the running gesture and returns the gesture's number. Faders moved
    /// together share one, so that undo restores them together.
    fn remember(&mut self, action: &Action, level: f32, now: Instant) -> u64 {
        let running = self
            .gesture
            .take()
            .filter(|g| now.duration_since(g.last) < GESTURE_GAP);
        let mut gesture = running.unwrap_or_else(|| {
            self.next_gesture += 1;
            Gesture {
                id: self.next_gesture,
                last: now,
                levels: Vec::new(),
            }
        });
        gesture.last = now;
        gesture.levels.retain(|(a, _)| a != action);
        gesture.levels.push((action.clone(), level));
        let id = gesture.id;
        self.gesture = Some(gesture);
        id
    }

    fn shown_value(
        &self,
        mapping: &Mapping,
        feedback: Feedback,
        now: Instant,
        show: &Snapshot,
    ) -> u16 {
        let level = self.current(&mapping.action, now, show);
        let range = mapping.high - mapping.low;
        if !matches!(
            mapping.control,
            Control::Midi {
                kind: ControlKind::Button,
                ..
            }
        ) {
            let position = match mapping.action.shape() {
                ActionShape::Level if range != 0.0 => {
                    level.map_or(0.0, |l| (l - mapping.low) / range)
                }
                _ => level.unwrap_or(0.0),
            };
            return fine(position.clamp(0.0, 1.0));
        }
        let is_on = match mapping.action.shape() {
            ActionShape::Trigger => self.held.iter().any(|h| h.mapping.id == mapping.id),
            ActionShape::Switch => level.is_some_and(|l| l >= 0.5),
            ActionShape::Level => level.is_some_and(|l| (l - mapping.high).abs() < PICKUP),
        };
        let blinked_off = feedback.blink
            && (now.duration_since(self.started).as_millis() / BLINK.as_millis()) % 2 == 1;
        let value = if is_on && !blinked_off {
            feedback.on
        } else {
            feedback.off
        };
        u16::from(value) << 7
    }
}

fn fine(level: f32) -> u16 {
    (level * f32::from(MAX_FINE)).round() as u16
}

fn place(control: &Control) -> Option<Place> {
    match control {
        Control::Key { .. } => None,
        Control::Midi {
            device, address, ..
        } => Some((device.clone(), *address)),
    }
}

fn is_fader(control: &Control) -> bool {
    matches!(
        control,
        Control::Midi {
            kind: ControlKind::Fader,
            ..
        }
    )
}

fn is_hold(mapping: &Mapping, action: &Action) -> bool {
    mapping.button == ButtonMode::Hold && mapping.action == *action
}

fn is_release(input: Input) -> bool {
    matches!(input, Input::Key { pressed: false, .. })
}

/// True when the input comes from this control and says that a button went down or up.
fn is_button_signal(control: &Control, input: Input, high_byte: Option<u8>) -> bool {
    matches!(signal(control, input, high_byte), Some(Signal::Press(_)))
}

fn signal(control: &Control, input: Input, high_byte: Option<u8>) -> Option<Signal> {
    let (address, kind, message) = match (control, input) {
        (Control::Key { code }, Input::Key { code: key, pressed }) => {
            return (code == key).then_some(Signal::Press(pressed));
        }
        (
            Control::Midi {
                device,
                address,
                kind,
            },
            Input::Midi {
                device: from,
                message,
            },
        ) if device == from => (*address, *kind, message),
        _ => return None,
    };
    let (value, limit) = match (address, message) {
        (
            MidiAddress::Note { channel, note },
            Message::Note {
                channel: c,
                note: n,
                velocity,
            },
        ) if channel == c && note == n => {
            // Pads are pressed at any velocity.
            if kind == ControlKind::Button {
                return Some(Signal::Press(velocity > 0));
            }
            (u16::from(velocity), 127)
        }
        (
            MidiAddress::Cc {
                channel,
                controller,
            },
            Message::Cc {
                channel: c,
                controller: n,
                value,
            },
        ) if channel == c && controller == n => {
            if let ControlKind::Encoder { steps } = kind {
                return Some(Signal::Steps(midi::steps(value, steps)));
            }
            (u16::from(value), 127)
        }
        (
            MidiAddress::Cc14 {
                channel,
                controller,
            },
            Message::Cc {
                channel: c,
                controller: n,
                value,
            },
        ) if channel == c && controller + 32 == n => (midi::join(high_byte?, value), MAX_FINE),
        (MidiAddress::PitchBend { channel }, Message::PitchBend { channel: c, value })
            if channel == c =>
        {
            (value, MAX_FINE)
        }
        _ => return None,
    };
    let position = f32::from(value) / f32::from(limit);
    match kind {
        ControlKind::Button => Some(Signal::Press(position >= 0.5)),
        ControlKind::Fader => Some(Signal::Position(position)),
        ControlKind::Encoder { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_engine::Show;
    use hertz_model::{Attribute, ControlMap, EncoderSteps, Layer};

    /// A mapper and a real show, joined the way the control thread joins them.
    struct Desk {
        mapper: Mapper,
        show: Show,
        now: Instant,
    }

    impl Desk {
        fn new(mappings: Vec<Mapping>) -> Self {
            let mut show = Show::default();
            show.apply(Command::Patch {
                profile: hertz_fixtures::builtin()
                    .into_iter()
                    .find(|p| p.id == "generic/dimmer")
                    .unwrap(),
                mode: 0,
                name: String::new(),
                count: 2,
                universe: 1,
                address: Some(1),
            })
            .unwrap();
            let layers = [1, 2].map(|id| Layer {
                id,
                name: format!("Layer {id}"),
            });
            show.apply(Command::SetControls {
                controls: ControlMap {
                    layers: layers.into(),
                    mappings,
                },
            })
            .unwrap();
            let now = Instant::now();
            Self {
                mapper: Mapper::new(now),
                show,
                now,
            }
        }

        fn wait(&mut self, millis: u64) {
            self.now += Duration::from_millis(millis);
        }

        fn run(&mut self, commands: Vec<Command>) {
            for command in commands {
                self.show.apply(command).unwrap();
            }
        }

        fn input(&mut self, input: Input) {
            let commands = self.mapper.handle(input, self.now, &self.show.snapshot());
            self.run(commands);
        }

        fn midi(&mut self, bytes: [u8; 3]) {
            let message = Message::parse(&bytes).unwrap();
            self.input(Input::Midi {
                device: "Pad",
                message,
            });
        }

        fn key(&mut self, code: &str, pressed: bool) {
            self.input(Input::Key { code, pressed });
        }

        fn feedback(&mut self) -> Vec<[u8; 3]> {
            let mut messages: Vec<_> = self
                .mapper
                .feedback(self.now, &self.show.snapshot())
                .into_iter()
                .map(|(_, bytes)| bytes)
                .collect();
            messages.sort();
            messages
        }

        fn blackout(&self) -> bool {
            self.show.snapshot().blackout
        }

        fn master(&self) -> f32 {
            self.show.snapshot().grand_master
        }

        fn dmx(&self) -> u8 {
            self.show.render().universes[&1][0]
        }
    }

    fn mapping(id: MappingId, control: Control, action: Action) -> Mapping {
        Mapping {
            id,
            layer: None,
            control,
            action,
            button: ButtonMode::Toggle,
            low: 0.0,
            high: 1.0,
            pickup: true,
            feedback: None,
        }
    }

    fn key(code: &str) -> Control {
        Control::Key { code: code.into() }
    }

    fn cc(controller: u8, kind: ControlKind) -> Control {
        Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Cc {
                channel: 1,
                controller,
            },
            kind,
        }
    }

    fn pad(note: u8) -> Control {
        Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Note { channel: 1, note },
            kind: ControlKind::Button,
        }
    }

    fn dimmer() -> Action {
        Action::Level {
            fixtures: [1, 2].into(),
            attribute: Attribute::Dimmer,
        }
    }

    #[test]
    fn a_toggle_key_ignores_the_repeats_of_a_held_key() {
        let mut desk = Desk::new(vec![mapping(1, key("KeyB"), Action::Blackout)]);
        for _ in 0..4 {
            desk.key("KeyB", true);
        }
        assert!(desk.blackout());
        desk.key("KeyB", false);
        assert!(desk.blackout());
        desk.key("KeyB", true);
        assert!(!desk.blackout());
        desk.key("KeyX", true);
        assert!(!desk.blackout());
    }

    #[test]
    fn a_held_button_lets_go_even_when_its_mapping_is_gone() {
        let mut hold = mapping(1, pad(5), Action::Blackout);
        hold.button = ButtonMode::Hold;
        let mut desk = Desk::new(vec![hold]);
        desk.midi([0x90, 5, 100]);
        assert!(desk.blackout());
        desk.show
            .apply(Command::SetControls {
                controls: ControlMap::default(),
            })
            .unwrap();
        desk.midi([0x80, 5, 0]);
        assert!(!desk.blackout());
    }

    #[test]
    fn unplugging_or_leaving_the_window_releases_held_buttons() {
        let hold = |id, control| Mapping {
            button: ButtonMode::Hold,
            ..mapping(id, control, Action::Blackout)
        };
        let mut desk = Desk::new(vec![hold(1, pad(5)), hold(2, key("KeyB"))]);
        desk.midi([0x90, 5, 100]);
        desk.key("KeyB", true);
        let commands = desk.mapper.release_device("Pad", desk.now);
        desk.run(commands);
        // The key still holds it.
        assert!(desk.blackout());
        let commands = desk.mapper.release_keys(desk.now);
        desk.run(commands);
        assert!(!desk.blackout());
    }

    #[test]
    fn overlapping_flash_buttons_return_to_the_first_level() {
        let flash = |id, note| Mapping {
            button: ButtonMode::Hold,
            ..mapping(id, pad(note), dimmer())
        };
        let mut desk = Desk::new(vec![flash(1, 1), flash(2, 2)]);
        desk.show
            .apply(Command::SetValues {
                fixtures: [1, 2].into(),
                values: [(Attribute::Dimmer, 0.2)].into(),
                gesture: 1,
            })
            .unwrap();
        desk.midi([0x90, 1, 127]);
        desk.midi([0x90, 2, 127]);
        assert_eq!(desk.dmx(), 255);
        desk.midi([0x90, 1, 0]);
        assert_eq!(desk.dmx(), 255);
        desk.midi([0x90, 2, 0]);
        assert_eq!(desk.dmx(), 51);
    }

    #[test]
    fn a_fader_waits_until_it_reaches_the_current_level() {
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(7, ControlKind::Fader),
            Action::GrandMaster,
        )]);
        for value in [10, 60, 120] {
            desk.midi([0xB0, 7, value]);
            assert_eq!(desk.master(), 1.0);
        }
        desk.midi([0xB0, 7, 127]);
        desk.midi([0xB0, 7, 64]);
        assert_eq!(desk.master(), 64.0 / 127.0);

        // Someone changes the level on the screen, so the fader has to pick it up again.
        desk.wait(1000);
        desk.show
            .apply(Command::SetGrandMaster { value: 0.2 })
            .unwrap();
        desk.midi([0xB0, 7, 60]);
        assert_eq!(desk.master(), 0.2);
        // It passes the level between two messages.
        desk.midi([0xB0, 7, 10]);
        assert_eq!(desk.master(), 10.0 / 127.0);
    }

    #[test]
    fn a_fader_can_jump_and_can_be_reversed_or_limited() {
        let mut limited = mapping(1, cc(7, ControlKind::Fader), Action::GrandMaster);
        (limited.pickup, limited.low, limited.high) = (false, 0.8, 0.3);
        let mut desk = Desk::new(vec![limited]);
        desk.midi([0xB0, 7, 0]);
        assert_eq!(desk.master(), 0.8);
        desk.midi([0xB0, 7, 127]);
        assert!((desk.master() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_fine_fader_uses_both_halves() {
        let control = Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Cc14 {
                channel: 1,
                controller: 7,
            },
            kind: ControlKind::Fader,
        };
        let mut fine = mapping(1, control, Action::GrandMaster);
        fine.pickup = false;
        let mut desk = Desk::new(vec![fine]);
        desk.midi([0xB0, 39, 1]);
        desk.midi([0xB0, 7, 64]);
        assert_eq!(desk.master(), 1.0);
        desk.midi([0xB0, 39, 1]);
        assert_eq!(desk.master(), 8193.0 / 16383.0);
    }

    #[test]
    fn faders_moved_together_are_one_undo_step() {
        let level = |id, controller, fixture| Mapping {
            pickup: false,
            ..mapping(
                id,
                cc(controller, ControlKind::Fader),
                Action::Level {
                    fixtures: [fixture].into(),
                    attribute: Attribute::Dimmer,
                },
            )
        };
        let undo = mapping(3, key("KeyU"), Action::Undo);
        let mut desk = Desk::new(vec![level(1, 1, 1), level(2, 2, 2), undo]);
        for value in [40, 80, 127] {
            desk.midi([0xB0, 1, value]);
            desk.midi([0xB0, 2, value]);
            desk.wait(100);
        }
        desk.wait(1000);
        desk.midi([0xB0, 1, 0]);
        assert_eq!(desk.dmx(), 0);
        desk.key("KeyU", true);
        assert_eq!(desk.dmx(), 255);
        desk.key("KeyU", false);
        desk.key("KeyU", true);
        assert_eq!(desk.show.render().universes[&1][..2], [0, 0]);
    }

    #[test]
    fn an_endless_knob_adds_to_the_level_and_stops_at_the_ends() {
        let steps = EncoderSteps::TwosComplement;
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(20, ControlKind::Encoder { steps }),
            dimmer(),
        )]);
        for _ in 0..64 {
            desk.midi([0xB0, 20, 1]);
        }
        assert_eq!(desk.dmx(), 128);
        desk.midi([0xB0, 20, 96]);
        assert_eq!(desk.dmx(), 64);
        for _ in 0..4 {
            desk.midi([0xB0, 20, 65]);
        }
        assert_eq!(desk.dmx(), 0);
    }

    #[test]
    fn a_layer_replaces_the_buttons_it_uses_and_leaves_the_rest() {
        let layer = |id, control| mapping(id, control, Action::Layer { layer: 1 });
        let mut in_layer = mapping(2, pad(5), dimmer());
        in_layer.layer = Some(1);
        let mut desk = Desk::new(vec![
            mapping(1, pad(5), Action::Blackout),
            in_layer,
            layer(3, pad(9)),
            mapping(4, key("KeyB"), Action::Blackout),
        ]);
        desk.midi([0x90, 9, 127]);
        assert_eq!(desk.mapper.layers(), [1]);
        desk.midi([0x90, 5, 127]);
        assert!(!desk.blackout());
        assert_eq!(desk.dmx(), 255);
        desk.key("KeyB", true);
        assert!(desk.blackout());

        desk.midi([0x90, 9, 0]);
        desk.midi([0x90, 9, 127]);
        assert!(desk.mapper.layers().is_empty());
        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        assert!(!desk.blackout());
    }

    #[test]
    fn a_fader_on_a_switch_acts_only_when_it_passes_the_middle() {
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(7, ControlKind::Fader),
            Action::Blackout,
        )]);
        desk.show.apply(Command::SetBlackout { on: true }).unwrap();
        // A first touch must not bring the lights back.
        desk.midi([0xB0, 7, 5]);
        assert!(desk.blackout());
        desk.midi([0xB0, 7, 90]);
        desk.midi([0xB0, 7, 20]);
        assert!(!desk.blackout());
    }

    #[test]
    fn lights_follow_the_show_and_go_out_with_their_mapping() {
        let mut lit = mapping(1, pad(5), Action::Blackout);
        lit.feedback = Some(Feedback {
            off: 1,
            on: 60,
            blink: true,
        });
        let mut desk = Desk::new(vec![lit]);
        assert_eq!(desk.feedback(), [[0x90, 5, 1]]);
        assert!(desk.feedback().is_empty());
        desk.show.apply(Command::SetBlackout { on: true }).unwrap();
        assert_eq!(desk.feedback(), [[0x90, 5, 60]]);
        desk.wait(400);
        assert_eq!(desk.feedback(), [[0x90, 5, 1]]);
        desk.show
            .apply(Command::SetControls {
                controls: ControlMap::default(),
            })
            .unwrap();
        assert_eq!(desk.feedback(), [[0x90, 5, 0]]);
        assert!(desk.feedback().is_empty());
    }

    #[test]
    fn a_motor_fader_follows_the_show_but_never_fights_the_hand() {
        let mut motor = mapping(1, cc(7, ControlKind::Fader), Action::GrandMaster);
        motor.feedback = Some(Feedback {
            off: 0,
            on: 127,
            blink: false,
        });
        let mut desk = Desk::new(vec![motor]);
        assert_eq!(desk.feedback(), [[0xB0, 7, 127]]);
        // Too far away to pick the level up.
        desk.midi([0xB0, 7, 30]);
        assert!(desk.feedback().is_empty());
        desk.wait(400);
        assert_eq!(desk.feedback(), [[0xB0, 7, 127]]);
        // What the user sets does not have to be sent back.
        desk.midi([0xB0, 7, 126]);
        desk.midi([0xB0, 7, 100]);
        desk.wait(400);
        assert!(desk.feedback().is_empty());
        assert_eq!(desk.master(), 100.0 / 127.0);
    }

    #[test]
    fn a_control_without_fixtures_does_nothing() {
        let mut desk = Desk::new(vec![mapping(1, pad(5), dimmer())]);
        desk.show
            .apply(Command::Unpatch {
                fixtures: [1, 2].into(),
            })
            .unwrap();
        desk.midi([0x90, 5, 127]);
        assert!(desk.show.snapshot().programmer.is_empty());
    }
}
