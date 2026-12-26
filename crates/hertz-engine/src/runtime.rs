use crate::clock::LiveBeat;
use crate::lasers::Left;
use crate::outputs::Open;
use crate::playback::LiveScene;
use crate::show::{Command, LiveEffect, LiveFixture, Show, Snapshot};
use crate::timeline::LiveTimeline;
use crate::visuals::{LiveVisuals, ReadRig};
use hertz_model::{
    DmxOutput, Listener, Look, Music, OutputHealth, Project, SoundOutput, TempoSource, Universe,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// 40 frames a second. A full DMX universe cannot go much faster than 44.
const FRAME: Duration = Duration::from_millis(25);
/// The screen gets every second frame.
const PREVIEW_EVERY: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputStatus {
    pub label: String,
    pub universe: u16,
    #[serde(flatten)]
    pub health: OutputHealth,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveFrame {
    pub fixtures: Vec<LiveFixture>,
    pub universes: BTreeMap<u16, Vec<u8>>,
    /// One digit per channel: 0 for the default, 1 for a scene, 2 for the programmer and 3 for
    /// highlight or a held button. Text, because it is much shorter than a list in JSON.
    pub sources: BTreeMap<u16, String>,
    pub outputs: Vec<OutputStatus>,
    pub scenes: Vec<LiveScene>,
    pub effects: Vec<LiveEffect>,
    pub beats: Vec<LiveBeat>,
    pub timelines: Vec<LiveTimeline>,
    /// What the microphone hears. Empty while nothing listens.
    pub music: Option<Music>,
    /// The tempo that was found in it.
    pub music_bpm: Option<f32>,
    /// What the lights do with it, while they react to it.
    pub visuals: Option<LiveVisuals>,
}

pub enum Event {
    Changed(Box<Snapshot>),
    Frame(Box<LiveFrame>),
}

enum Message {
    Apply(Command, Sender<Result<(), String>>),
    Edit(Box<Project>, Vec<Command>, Sender<Result<bool, String>>),
    Load(Box<Show>),
    MarkSaved(Box<Project>),
    Project(Sender<Project>),
    Snapshot(Sender<Snapshot>),
    SetOutputs(Vec<Box<dyn DmxOutput>>),
    CloseOutputs(Sender<()>),
    SetSound(Box<dyn SoundOutput>),
    SetTempoSource(Box<dyn TempoSource>),
    SetListener(Box<dyn Listener>, ReadRig),
}

/// Handle to the running engine. The engine stops when every handle is dropped.
#[derive(Clone)]
pub struct Engine {
    messages: Sender<Message>,
}

impl Engine {
    /// Starts the engine. `on_event` runs on its own thread, so a slow listener cannot delay DMX.
    pub fn start(mut on_event: impl FnMut(Event) + Send + 'static) -> Self {
        let (messages, inbox) = channel();
        let (events, event_inbox) = channel();
        let preview_waiting = Arc::new(AtomicBool::new(false));

        let waiting = preview_waiting.clone();
        thread::Builder::new()
            .name("hertz-events".into())
            .spawn(move || {
                for event in event_inbox {
                    let is_frame = matches!(event, Event::Frame(_));
                    on_event(event);
                    if is_frame {
                        waiting.store(false, Ordering::Release);
                    }
                }
            })
            .expect("could not start the event thread");
        thread::Builder::new()
            .name("hertz-engine".into())
            .spawn(move || run(inbox, events, preview_waiting))
            .expect("could not start the engine thread");
        Self { messages }
    }

    pub fn apply(&self, command: Command) -> Result<(), String> {
        self.ask(|reply| Message::Apply(command, reply))?
    }

    /// Applies edits that were worked out from `project` as one undo step. False means that the
    /// project is another one by now, and that nothing was done.
    pub fn edit(&self, project: Project, edits: Vec<Command>) -> Result<bool, String> {
        self.ask(|reply| Message::Edit(Box::new(project), edits, reply))?
    }

    pub fn project(&self) -> Result<Project, String> {
        self.ask(Message::Project)
    }

    pub fn snapshot(&self) -> Result<Snapshot, String> {
        self.ask(Message::Snapshot)
    }

    /// Replaces the show. The project must already be validated.
    pub fn load(&self, project: Project) -> Result<(), String> {
        self.tell(Message::Load(Box::new(Show::new(project))))
    }

    /// Replaces the show with unsaved work. `saved` is the version on disk. Both projects must
    /// already be validated.
    pub fn restore(
        &self,
        project: Project,
        programmer: Look,
        saved: Project,
    ) -> Result<(), String> {
        let show = Show::restore(project, programmer, saved);
        self.tell(Message::Load(Box::new(show)))
    }

    pub fn mark_saved(&self, project: Project) -> Result<(), String> {
        self.tell(Message::MarkSaved(Box::new(project)))
    }

    /// Turns the lasers off and closes every output. Returns once that has been sent. Other lights
    /// keep the values they have.
    pub fn close_outputs(&self) -> Result<(), String> {
        self.ask(Message::CloseOutputs)
    }

    /// Outputs that are gone or go somewhere else get a few frames with the lasers off first.
    pub fn set_outputs(&self, outputs: Vec<Box<dyn DmxOutput>>) -> Result<(), String> {
        self.tell(Message::SetOutputs(outputs))
    }

    /// Plays the sound of timelines here. Without it, timelines run silently.
    pub fn set_sound(&self, sound: Box<dyn SoundOutput>) -> Result<(), String> {
        self.tell(Message::SetSound(sound))
    }

    /// The main tempo follows this whenever it has a beat.
    pub fn set_tempo_source(&self, source: Box<dyn TempoSource>) -> Result<(), String> {
        self.tell(Message::SetTempoSource(source))
    }

    /// Hears the music in the room. The main tempo follows it while no tempo source has a beat, and
    /// the lights that `read` finds can react to it.
    pub fn set_listener(&self, listener: Box<dyn Listener>, read: ReadRig) -> Result<(), String> {
        self.tell(Message::SetListener(listener, read))
    }

    fn tell(&self, message: Message) -> Result<(), String> {
        self.messages
            .send(message)
            .map_err(|_| "The lighting engine has stopped. Restart Hertz.".into())
    }

    fn ask<T>(&self, message: impl FnOnce(Sender<T>) -> Message) -> Result<T, String> {
        let (reply, answer) = channel();
        self.tell(message(reply))?;
        answer
            .recv()
            .map_err(|_| "The lighting engine has stopped. Restart Hertz.".into())
    }
}

/// What the show follows.
#[derive(Default)]
struct Sources {
    sound: Option<Box<dyn SoundOutput>>,
    tempo: Option<Box<dyn TempoSource>>,
    listener: Option<Box<dyn Listener>>,
}

fn run(inbox: Receiver<Message>, events: Sender<Event>, preview_waiting: Arc<AtomicBool>) {
    ask_for_exact_timing();
    let mut show = Show::default();
    let mut outputs = Open::default();
    let mut left = Left::default();
    let mut sources = Sources::default();
    let start = Instant::now();
    let mut next_frame = start;
    let mut frame = 0u32;
    loop {
        let wait = next_frame.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            match inbox.recv_timeout(wait) {
                Ok(message) => {
                    show.advance(start.elapsed());
                    if handle(message, &mut show, &mut outputs, &mut sources) {
                        let _ = events.send(Event::Changed(Box::new(show.snapshot())));
                    }
                    if let Some(sound) = &mut sources.sound {
                        show.follow_sound(&mut **sound);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }

        show.advance(start.elapsed());
        let listener = sources.listener.as_mut();
        let music = listener.and_then(|listener| listener.hear(show.wants_music()));
        show.hear(music);
        let outside = sources.tempo.as_mut().and_then(|tempo| tempo.follow());
        // A DJ player knows its beat better than a microphone.
        show.follow_tempo(outside.or(music.and_then(|music| music.beat)));
        if let Some(sound) = &mut sources.sound {
            show.follow_sound(&mut **sound);
        }
        let mut rendered = show.render();
        left.follow(&mut rendered.universes, &rendered.lasers, show.project());
        outputs.send(&rendered);
        // Skip the preview while the screen is still busy with the last one.
        if frame.is_multiple_of(PREVIEW_EVERY) && !preview_waiting.swap(true, Ordering::AcqRel) {
            let universes = rendered.universes.iter();
            let digits = |slots: &Universe| slots.iter().map(|s| char::from(b'0' + s)).collect();
            let marks = rendered.sources.iter();
            let statuses = outputs.current.iter().map(|output| OutputStatus {
                label: output.label(),
                universe: output.universe(),
                health: output.status(),
            });
            let _ = events.send(Event::Frame(Box::new(LiveFrame {
                fixtures: rendered.fixtures.clone(),
                universes: universes.map(|(u, data)| (*u, data.to_vec())).collect(),
                sources: marks.map(|(u, slots)| (*u, digits(slots))).collect(),
                outputs: statuses.collect(),
                scenes: rendered.scenes.clone(),
                effects: rendered.effects.clone(),
                beats: rendered.beats.clone(),
                timelines: rendered.timelines.clone(),
                music,
                music_bpm: music.and_then(|music| Some(music.beat?.bpm)),
                visuals: rendered.visuals,
            })));
        }
        frame = frame.wrapping_add(1);

        next_frame = after(next_frame, Instant::now());
    }
}

/// The next frame time that has not passed yet. Late frames are skipped, but the rhythm stays the
/// same, so one late frame does not delay the ones after it.
fn after(frame: Instant, now: Instant) -> Instant {
    let missed = now.saturating_duration_since(frame).as_nanos() / FRAME.as_nanos();
    // A pause this long means that the computer was asleep, so a new rhythm can start.
    match u32::try_from(missed) {
        Ok(missed) if missed < 1000 => frame + FRAME * (missed + 1),
        _ => now + FRAME,
    }
}

/// macOS delays the timers of ordinary threads to save power, which would make lights stutter.
#[cfg(target_os = "macos")]
fn ask_for_exact_timing() {
    // SAFETY: only changes the scheduling class of the calling thread.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn ask_for_exact_timing() {}

/// Returns true when the interface needs a new snapshot.
fn handle(message: Message, show: &mut Show, outputs: &mut Open, sources: &mut Sources) -> bool {
    match message {
        Message::Apply(command, reply) => {
            let result = show.apply(command);
            let changed = result.is_ok();
            let _ = reply.send(result);
            changed
        }
        Message::Edit(project, edits, reply) => {
            let result = if *project == *show.project() {
                show.apply_together(edits).map(|()| true)
            } else {
                Ok(false)
            };
            let changed = result == Ok(true);
            let _ = reply.send(result);
            changed
        }
        Message::Load(new) => {
            let read = show.rig_reader();
            *show = *new;
            show.set_rig_reader(read);
            true
        }
        Message::MarkSaved(project) => {
            show.mark_saved(*project);
            true
        }
        Message::Project(reply) => {
            let _ = reply.send(show.project().clone());
            false
        }
        Message::Snapshot(reply) => {
            let _ = reply.send(show.snapshot());
            false
        }
        Message::SetOutputs(new) => {
            outputs.replace(new);
            false
        }
        Message::CloseOutputs(reply) => {
            outputs.close(reply);
            false
        }
        Message::SetSound(new) => {
            sources.sound = Some(new);
            false
        }
        Message::SetTempoSource(new) => {
            sources.tempo = Some(new);
            false
        }
        Message::SetListener(listener, read) => {
            sources.listener = Some(listener);
            show.set_rig_reader(Some(read));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_model::{Group, OutputState};
    use std::sync::Mutex;

    struct Recorder(Arc<Mutex<Vec<(Instant, u8)>>>);

    impl DmxOutput for Recorder {
        fn label(&self) -> String {
            "Recorder".into()
        }
        fn universe(&self) -> u16 {
            1
        }
        fn send(&mut self, data: &Universe) {
            self.0.lock().unwrap().push((Instant::now(), data[0]));
        }
        fn status(&self) -> OutputHealth {
            OutputHealth::new(OutputState::Sending, "")
        }
    }

    #[test]
    fn edits_from_outside_are_all_or_nothing_and_never_lose_other_work() {
        let engine = Engine::start(|_| {});
        let group = |name: &str| Command::SaveGroup {
            group: Group {
                id: 0,
                name: name.into(),
                fixtures: Vec::new(),
                folder: String::new(),
            },
        };
        let first = engine.project().unwrap();
        let edits = vec![group("A"), group("B")];
        assert_eq!(engine.edit(first.clone(), edits), Ok(true));
        let second = engine.project().unwrap();
        assert_eq!(second.groups.len(), 2);
        // The user was faster.
        assert_eq!(engine.edit(first.clone(), vec![group("C")]), Ok(false));
        let unknown = Command::SaveGroup {
            group: Group {
                id: 99,
                ..second.groups[0].clone()
            },
        };
        let edits = vec![group("C"), unknown];
        assert!(engine.edit(second.clone(), edits).is_err());
        assert_eq!(engine.project().unwrap(), second);
        engine.apply(Command::Undo).unwrap();
        assert_eq!(engine.project().unwrap(), first);
    }

    #[test]
    fn output_keeps_running_while_the_interface_is_stuck() {
        // The listener never returns within the test, like a frozen window.
        let engine = Engine::start(|_| thread::sleep(Duration::from_secs(60)));
        let sent = Arc::new(Mutex::new(Vec::new()));
        engine
            .set_outputs(vec![Box::new(Recorder(sent.clone()))])
            .unwrap();
        engine
            .apply(Command::Patch {
                profile: Box::new(hertz_fixtures::builtin().remove(0)),
                mode: 0,
                name: String::new(),
                count: 1,
                place: crate::Place {
                    universe: 1,
                    address: Some(1),
                    gap: 0,
                    overflow: false,
                },
            })
            .unwrap();
        engine
            .apply(Command::SetValues {
                fixtures: [1].into(),
                values: [(hertz_model::Attribute::Dimmer, 1.0)].into(),
                gesture: 1,
            })
            .unwrap();
        // Virtual build machines can sleep far too long, so the engine is compared with plain sleeps.
        let start = Instant::now();
        let mut sleeps = 0;
        while start.elapsed() < Duration::from_secs(1) {
            thread::sleep(FRAME);
            sleeps += 1;
        }
        let sent = sent.lock().unwrap().clone();
        assert_eq!(sent.last().unwrap().1, 255);
        assert!(
            sent.len() + 8 >= sleeps && sent.len() <= 45,
            "{} frames during {sleeps} sleeps",
            sent.len()
        );
    }

    #[test]
    fn late_frames_are_skipped_without_losing_the_rhythm() {
        let start = Instant::now();
        let late = |ms| after(start, start + Duration::from_millis(ms)) - start;
        assert_eq!(late(1), FRAME);
        assert_eq!(late(30), FRAME * 2);
        assert_eq!(late(60), FRAME * 3);
        let hour = Duration::from_secs(3600);
        assert_eq!(after(start, start + hour) - start, hour + FRAME);
    }
}
