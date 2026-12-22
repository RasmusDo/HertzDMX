use crate::learn::{LearnStep, Learner};
use crate::mapper::{Input, Mapper, Stage};
use crate::midi::Message as Midi;
use crate::ports::{find_port, MidiSink, MidiSystem, Port};
use hertz_engine::{Command, Engine, LiveBeat, LiveFrame, LiveScene, Snapshot};
use hertz_model::{Attribute, Control, FixtureId, LayerId, MasterId, SceneId};
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// How often to look for controllers that were plugged in or out.
const SCAN: Duration = Duration::from_millis(500);
/// How often lights and motor faders are brought up to date.
const FEEDBACK: Duration = Duration::from_millis(50);
/// Fader movements reach the engine at most this often. DMX itself is slower.
const LEVELS: Duration = Duration::from_millis(20);

/// Choices that belong to this computer, so they stay out of the project file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ControlSettings {
    /// The port to use for a controller in the project, for when the names do not match.
    pub ports: BTreeMap<String, String>,
}

/// A controller that the project uses.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    pub device: String,
    /// The port it is connected to. Empty while the controller is missing.
    pub port: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlStatus {
    pub devices: Vec<DeviceStatus>,
    /// Every MIDI input on this computer.
    pub ports: Vec<String>,
    /// Layers that are on. The last one wins.
    pub layers: Vec<LayerId>,
    /// Empty when no control is being learned.
    pub learn: Option<LearnStep>,
}

enum Message {
    Midi { connection: u64, message: Midi },
    Key { code: String, pressed: bool },
    ReleaseKeys,
    ShowChanged(Arc<Snapshot>),
    Live(Vec<LiveScene>, Vec<LiveBeat>),
    Reset,
    SetSettings(ControlSettings),
    SetLayer { layer: LayerId, on: bool },
    Learn(bool),
    Status(Sender<ControlStatus>),
    Stop,
}

/// Handle to the running control thread. Dropping it stops the thread.
pub struct Controls {
    messages: Sender<Message>,
}

impl Controls {
    /// Starts listening. `on_status` runs on the control thread whenever the status changes.
    pub fn start<M: MidiSystem>(
        engine: Engine,
        midi: impl FnOnce() -> M + Send + 'static,
        settings: ControlSettings,
        on_status: impl Fn(&ControlStatus) + Send + 'static,
    ) -> Self {
        let (messages, inbox) = channel();
        let sender = messages.clone();
        thread::Builder::new()
            .name("hertz-control".into())
            .spawn(move || Worker::new(engine, midi(), settings, on_status, sender).run(inbox))
            .expect("could not start the control thread");
        Self { messages }
    }

    /// Call this for every key on the window's keyboard, except while the user types.
    pub fn key(&self, code: String, pressed: bool) {
        self.tell(Message::Key { code, pressed });
    }

    /// Call this when the window loses the keyboard, because releases no longer arrive then.
    pub fn release_keys(&self) {
        self.tell(Message::ReleaseKeys);
    }

    /// Call this for every change the engine reports. The mappings come from the snapshot.
    pub fn show_changed(&self, show: Arc<Snapshot>) {
        self.tell(Message::ShowChanged(show));
    }

    /// Call this for every frame the engine reports. Buttons and lights need the running scenes.
    pub fn live(&self, frame: &LiveFrame) {
        self.tell(Message::Live(frame.scenes.clone(), frame.beats.clone()));
    }

    /// Call this after another project is opened. Switches all layers off.
    pub fn reset(&self) {
        self.tell(Message::Reset);
    }

    pub fn set_settings(&self, settings: ControlSettings) {
        self.tell(Message::SetSettings(settings));
    }

    pub fn set_layer(&self, layer: LayerId, on: bool) {
        self.tell(Message::SetLayer { layer, on });
    }

    /// Starts waiting for the user to touch a control, or stops. Mappings pause until then.
    pub fn learn(&self, on: bool) {
        self.tell(Message::Learn(on));
    }

    pub fn status(&self) -> Result<ControlStatus, String> {
        const STOPPED: &str = "MIDI and keyboard control has stopped. Restart Hertz.";
        let (reply, answer) = channel();
        self.tell(Message::Status(reply));
        answer.recv().map_err(|_| STOPPED.into())
    }

    fn tell(&self, message: Message) {
        // Only fails when the thread has crashed, which `status` reports.
        let _ = self.messages.send(message);
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        self.tell(Message::Stop);
    }
}

struct Connection {
    id: u64,
    /// The name used in the project, or the port's own name while learning.
    device: String,
    port: Port,
    /// Listens for as long as it exists.
    _input: Box<dyn Any>,
    output: Option<Box<dyn MidiSink>>,
}

struct Worker<M, F> {
    engine: Engine,
    midi: M,
    settings: ControlSettings,
    on_status: F,
    messages: Sender<Message>,
    stage: Stage,
    mapper: Mapper,
    learner: Option<Learner>,
    connections: Vec<Connection>,
    next_connection: u64,
    status: ControlStatus,
    reported: ControlStatus,
    /// Level changes on their way to the engine. A newer one replaces an older one.
    levels: Vec<Command>,
    levels_sent: Instant,
    next_scan: Instant,
    next_feedback: Instant,
}

impl<M: MidiSystem, F: Fn(&ControlStatus)> Worker<M, F> {
    fn new(
        engine: Engine,
        midi: M,
        settings: ControlSettings,
        on_status: F,
        messages: Sender<Message>,
    ) -> Self {
        let now = Instant::now();
        let show = engine.snapshot().map(Arc::new);
        Self {
            engine,
            midi,
            settings,
            on_status,
            messages,
            stage: Stage {
                show: show.unwrap_or_else(|_| Arc::new(hertz_engine::Show::default().snapshot())),
                scenes: Vec::new(),
                beats: Vec::new(),
            },
            mapper: Mapper::new(now),
            learner: None,
            connections: Vec::new(),
            next_connection: 0,
            status: ControlStatus::default(),
            reported: ControlStatus::default(),
            levels: Vec::new(),
            levels_sent: now,
            next_scan: now,
            next_feedback: now,
        }
    }

    fn run(mut self, inbox: Receiver<Message>) {
        loop {
            let mut wake = self.next_scan;
            let shows_feedback = self.connections.iter().any(|c| c.output.is_some());
            if shows_feedback {
                wake = wake.min(self.next_feedback);
            }
            if !self.levels.is_empty() {
                wake = wake.min(self.levels_sent + LEVELS);
            }
            match inbox.recv_timeout(wake.saturating_duration_since(Instant::now())) {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(message) => self.handle(message, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
            }

            let now = Instant::now();
            if now >= self.levels_sent + LEVELS {
                self.send_levels(now);
            }
            if now >= self.next_scan {
                self.scan(now);
                self.next_scan = Instant::now() + SCAN;
            }
            if shows_feedback && now >= self.next_feedback {
                self.send_feedback(now);
                self.next_feedback = Instant::now() + FEEDBACK;
            }
            self.status.layers = self.mapper.layers().to_vec();
            if self.status != self.reported {
                (self.on_status)(&self.status);
                self.reported = self.status.clone();
            }
        }
    }

    fn handle(&mut self, message: Message, now: Instant) {
        match message {
            Message::Midi {
                connection,
                message,
            } => self.midi_in(connection, message, now),
            Message::Key { code, pressed } => {
                if self.learner.is_some() {
                    if pressed {
                        self.learned(LearnStep::Learned {
                            control: Control::Key { code },
                        });
                    }
                    return;
                }
                let input = Input::Key {
                    code: &code,
                    pressed,
                };
                let commands = self.mapper.handle(input, now, &self.stage);
                self.send(commands, now);
            }
            Message::ReleaseKeys => {
                let commands = self.mapper.release_keys(now, &self.stage);
                self.send(commands, now);
            }
            Message::ShowChanged(show) => {
                if devices(&show) != devices(&self.stage.show) {
                    self.next_scan = now;
                }
                self.mapper.show_changed(&show);
                self.stage.show = show;
            }
            Message::Live(scenes, beats) => {
                self.stage.scenes = scenes;
                self.stage.beats = beats;
            }
            Message::Reset => {
                for layer in self.mapper.layers().to_vec() {
                    self.mapper.set_layer(layer, false);
                }
            }
            Message::SetSettings(settings) => {
                self.settings = settings;
                self.next_scan = now;
            }
            Message::SetLayer { layer, on } => {
                let known = &self.stage.show.project.controls.layers;
                if known.iter().any(|l| l.id == layer) {
                    self.mapper.set_layer(layer, on);
                }
            }
            Message::Learn(on) => {
                self.learner = on.then(Learner::default);
                self.status.learn = on.then_some(LearnStep::Waiting);
                self.next_scan = now;
                // A control that is held now would send its release to the learner.
                let mut commands = self.mapper.release_keys(now, &self.stage);
                for connection in &self.connections {
                    commands.extend(self.mapper.release_device(
                        &connection.device,
                        now,
                        &self.stage,
                    ));
                }
                self.send(commands, now);
            }
            Message::Status(reply) => {
                let mut status = self.status.clone();
                status.layers = self.mapper.layers().to_vec();
                let _ = reply.send(status);
            }
            Message::Stop => {}
        }
    }

    fn midi_in(&mut self, connection: u64, message: Midi, now: Instant) {
        let Some(from) = self.connections.iter().find(|c| c.id == connection) else {
            return;
        };
        if let Some(learner) = &mut self.learner {
            if let Some(step) = learner.hear(&from.device, message) {
                self.learned(step);
            }
            return;
        }
        let input = Input::Midi {
            device: &from.device,
            message,
        };
        let commands = self.mapper.handle(input, now, &self.stage);
        self.send(commands, now);
    }

    fn learned(&mut self, step: LearnStep) {
        if matches!(step, LearnStep::Learned { .. }) {
            self.learner = None;
            self.next_scan = Instant::now();
        }
        self.status.learn = Some(step);
    }

    fn send(&mut self, commands: Vec<Command>, now: Instant) {
        for command in commands {
            if level_target(&command).is_none() {
                self.send_levels(now);
                self.apply(command);
                continue;
            }
            let waiting = self
                .levels
                .iter_mut()
                .find(|c| level_target(c) == level_target(&command));
            match waiting {
                Some(waiting) => *waiting = command,
                None => self.levels.push(command),
            }
        }
    }

    fn send_levels(&mut self, now: Instant) {
        if self.levels.is_empty() {
            return;
        }
        for command in std::mem::take(&mut self.levels) {
            self.apply(command);
        }
        self.levels_sent = now;
    }

    fn apply(&self, command: Command) {
        // Refusals are things like "nothing to undo". A window that pops up for a button on a
        // controller would be in the way.
        let _ = self.engine.apply(command);
    }

    /// Connects the controllers that the project uses. Others are left alone, because on Windows
    /// a connected controller is often blocked for other programs, such as DJ software.
    fn scan(&mut self, now: Instant) {
        let inputs = self.midi.inputs();
        let mut wanted: Vec<(String, Port)> = Vec::new();
        let mut statuses = Vec::new();
        for device in devices(&self.stage.show) {
            let name = self.settings.ports.get(&device).unwrap_or(&device);
            let port = find_port(name, &inputs)
                .filter(|port| !wanted.iter().any(|(_, taken)| taken.id == port.id));
            if let Some(port) = port {
                wanted.push((device.clone(), port.clone()));
            }
            statuses.push(DeviceStatus {
                port: port.map(|p| p.name.clone()),
                device,
                error: None,
            });
        }
        if self.learner.is_some() {
            for port in &inputs {
                if !wanted.iter().any(|(_, taken)| taken.id == port.id) {
                    wanted.push((port.name.clone(), port.clone()));
                }
            }
        }

        let mut commands = Vec::new();
        let (mapper, stage) = (&mut self.mapper, &self.stage);
        self.connections.retain(|connection| {
            let keep = wanted.iter().any(|(device, port)| {
                *device == connection.device && port.id == connection.port.id
            });
            if !keep {
                commands.extend(mapper.release_device(&connection.device, now, stage));
            }
            keep
        });
        self.send(commands, now);

        let mut outputs = None;
        for (device, port) in wanted {
            let existing = self.connections.iter().position(|c| c.port.id == port.id);
            let index = match existing {
                Some(index) => index,
                None => match self.listen(&device, &port) {
                    Ok(()) => self.connections.len() - 1,
                    Err(error) => {
                        if let Some(status) = statuses.iter_mut().find(|s| s.device == device) {
                            status.port = None;
                            status.error = Some(error);
                        }
                        continue;
                    }
                },
            };
            let connection = &mut self.connections[index];
            if connection.output.is_none() && wants_feedback(&self.stage.show, &device) {
                let outputs = outputs.get_or_insert_with(|| self.midi.outputs());
                // A controller without lights has no output, which is fine.
                connection.output = find_port(&port.name, outputs)
                    .and_then(|output| self.midi.open_output(output).ok());
                self.mapper.forget_shown(&device);
            }
        }
        self.status.devices = statuses;
        self.status.ports = inputs.into_iter().map(|p| p.name).collect();
    }

    fn listen(&mut self, device: &str, port: &Port) -> Result<(), String> {
        self.next_connection += 1;
        let id = self.next_connection;
        let messages = self.messages.clone();
        let input = self.midi.listen(
            port,
            Box::new(move |bytes| {
                if let Some(message) = Midi::parse(bytes) {
                    let _ = messages.send(Message::Midi {
                        connection: id,
                        message,
                    });
                }
            }),
        )?;
        self.connections.push(Connection {
            id,
            device: device.to_owned(),
            port: port.clone(),
            _input: input,
            output: None,
        });
        Ok(())
    }

    fn send_feedback(&mut self, now: Instant) {
        for (device, bytes) in self.mapper.feedback(now, &self.stage) {
            let Some(connection) = self.connections.iter_mut().find(|c| c.device == device) else {
                continue;
            };
            let sent = connection.output.as_mut().map(|output| output.send(&bytes));
            if let Some(Err(_)) = sent {
                // The next scan opens it again, and then everything is sent again.
                connection.output = None;
                self.mapper.forget_shown(&device);
            }
        }
    }
}

/// The controllers a project uses, in the order they first appear.
fn devices(show: &Snapshot) -> Vec<String> {
    let mut names = Vec::new();
    for mapping in &show.project.controls.mappings {
        if let Control::Midi { device, .. } = &mapping.control {
            if !names.contains(device) {
                names.push(device.clone());
            }
        }
    }
    names
}

fn wants_feedback(show: &Snapshot, name: &str) -> bool {
    let mut mappings = show.project.controls.mappings.iter();
    mappings.any(|m| {
        m.feedback.is_some() && matches!(&m.control, Control::Midi { device, .. } if device == name)
    })
}

/// What a level command changes. A newer command for the same target makes an older one pointless.
fn level_target(command: &Command) -> Option<LevelTarget<'_>> {
    match command {
        Command::SetGrandMaster { .. } => Some(LevelTarget::GrandMaster),
        Command::SetGroupMaster { master, .. } => Some(LevelTarget::GroupMaster(*master)),
        Command::SetSpeed { master, .. } => Some(LevelTarget::Speed(*master)),
        Command::SetSceneLevel { scene, .. } => Some(LevelTarget::Scene(*scene)),
        Command::SetValues {
            fixtures,
            values,
            gesture,
        } => Some(LevelTarget::Values(
            fixtures,
            values.keys().collect(),
            *gesture,
        )),
        _ => None,
    }
}

#[derive(PartialEq)]
enum LevelTarget<'a> {
    GrandMaster,
    GroupMaster(MasterId),
    Speed(MasterId),
    Scene(SceneId),
    Values(&'a BTreeSet<FixtureId>, Vec<&'a Attribute>, u64),
}
