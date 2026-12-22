//! The mixer thread, and the handles to it.

use crate::mixer::Mixer;
use crate::speaker::{Chunk, Shared, Speaker, CHUNK_FRAMES, SILENCE};
use crate::FindMedia;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use hertz_model::{ClipContent, Heard, Playing, Shared as Part, SoundOutput, Timeline};
use rtrb::Producer;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// How often the mixer checks whether the sound card needs more.
const TICK: Duration = Duration::from_millis(5);
/// The sound card is let go after this time without sound.
const IDLE: Duration = Duration::from_secs(30);
/// A sound card that has not asked for sound for this long has stopped working.
const STALLED: Duration = Duration::from_millis(700);
/// Some sound cards fail right after they open and work the next time, so the first attempts follow
/// each other at once.
const QUICK_TRIES: u32 = 3;
/// Time between attempts after that, for a sound card that is missing.
const RETRY: Duration = Duration::from_secs(2);

/// Settings of this computer. They do not belong in the project file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundSettings {
    /// The system's own choice when empty.
    pub device: Option<String>,
    /// From 0.0 to 1.0.
    pub volume: f32,
    /// Makes the lights later, for speakers that are far away or wireless. Below zero makes them
    /// earlier.
    pub light_delay_ms: f32,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            device: None,
            volume: 1.0,
            light_delay_ms: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundStatus {
    /// The name of the sound card in use. Empty while no sound is needed.
    pub device: Option<String>,
    pub error: Option<String>,
}

enum Message {
    Play {
        session: u64,
        timeline: Part<Timeline>,
        at_ms: f64,
    },
    Edit(Part<Timeline>),
    Stop,
    Settings(SoundSettings),
    Devices(Sender<Vec<SoundDevice>>),
    /// The sound card stopped working.
    Lost(String),
}

/// Changes the sound settings from the interface.
#[derive(Clone)]
pub struct Sound {
    messages: Sender<Message>,
    shared: Arc<Shared>,
}

impl Sound {
    /// Starts the mixer. The sound card stays closed until a timeline with sound plays. Give the
    /// player to the engine.
    pub fn start(
        settings: SoundSettings,
        find: FindMedia,
        on_status: impl Fn(SoundStatus) + Send + 'static,
    ) -> (Self, SoundPlayer) {
        let (messages, inbox) = channel();
        let shared = Arc::new(Shared::default());
        shared.set_volume(settings.volume);
        let worker = Worker {
            shared: shared.clone(),
            messages: messages.clone(),
            settings: settings.clone(),
            find,
            on_status: Box::new(on_status),
            status: SoundStatus::default(),
            card: None,
            mixer: None,
            idle_since: Instant::now(),
        };
        thread::Builder::new()
            .name("hertz-audio".into())
            .spawn(move || worker.run(&inbox))
            .expect("could not start the audio thread");
        shared.set_light_delay(settings.light_delay_ms);
        let sound = Self {
            messages: messages.clone(),
            shared: shared.clone(),
        };
        (sound, SoundPlayer::new(messages, shared))
    }

    pub fn set_settings(&self, settings: SoundSettings) {
        self.shared.set_volume(settings.volume);
        self.shared.set_light_delay(settings.light_delay_ms);
        let _ = self.messages.send(Message::Settings(settings));
    }

    /// The sound cards that are connected now.
    pub fn devices(&self) -> Vec<SoundDevice> {
        let (reply, answer) = channel();
        let _ = self.messages.send(Message::Devices(reply));
        answer.recv().unwrap_or_default()
    }
}

/// Follows the engine's timeline. All methods return at once.
pub struct SoundPlayer {
    messages: Sender<Message>,
    shared: Arc<Shared>,
    sessions: u64,
    now: Option<Session>,
}

struct Session {
    number: u64,
    /// The start of playback it belongs to.
    start: u64,
    timeline: Part<Timeline>,
    from_ms: f64,
    /// It joins a timeline that is already running, so the lights do not wait for it.
    joins: bool,
    begun: bool,
    /// Failed attempts to open the sound card just before this one.
    failures: u32,
    asked_at: Instant,
}

impl SoundPlayer {
    fn new(messages: Sender<Message>, shared: Arc<Shared>) -> Self {
        Self {
            messages,
            shared,
            sessions: SILENCE,
            now: None,
        }
    }

    fn play(&mut self, playing: &Playing, joins: bool, failures: u32) {
        self.sessions += 1;
        self.shared.session.store(self.sessions, Ordering::Release);
        let _ = self.messages.send(Message::Play {
            session: self.sessions,
            timeline: playing.timeline.clone(),
            at_ms: playing.position_ms,
        });
        self.now = Some(Session {
            number: self.sessions,
            start: playing.start,
            timeline: playing.timeline.clone(),
            from_ms: playing.position_ms,
            joins,
            begun: false,
            failures,
            asked_at: Instant::now(),
        });
    }

    fn stop(&mut self) {
        if self.now.take().is_some() {
            self.shared.session.store(SILENCE, Ordering::Release);
            let _ = self.messages.send(Message::Stop);
        }
    }

    fn heard(&mut self, now: Instant) -> Heard {
        let Some(session) = &mut self.now else {
            return Heard::Nothing;
        };
        let waiting = if session.joins {
            Heard::Nothing
        } else {
            Heard::Soon
        };
        let anchor = *self.shared.anchor.lock().unwrap_or_else(|e| e.into_inner());
        let Some(anchor) = anchor.filter(|anchor| anchor.session == session.number) else {
            return waiting;
        };
        if now.saturating_duration_since(anchor.heard_at) > STALLED {
            return Heard::Nothing;
        }
        let Some(at_ms) = anchor.at_ms else {
            return waiting;
        };
        let since = if now >= anchor.heard_at {
            (now - anchor.heard_at).as_secs_f64()
        } else {
            -(anchor.heard_at - now).as_secs_f64()
        };
        let at_ms = at_ms + since * 1000.0 - f64::from(self.shared.light_delay());
        // The first sound is still on its way to the speakers.
        if !session.begun && at_ms < session.from_ms {
            return waiting;
        }
        session.begun = true;
        session.joins = false;
        Heard::At(at_ms)
    }

    /// The same as `follow` at a moment of choice, so that tests do not depend on a fast computer.
    fn follow_at(&mut self, playing: Option<Playing>, now: Instant) -> Heard {
        let Some(playing) = playing.filter(|p| has_sound(p.timeline)) else {
            self.stop();
            return Heard::Nothing;
        };
        let failed = self.shared.failed.load(Ordering::Acquire);
        match &mut self.now {
            Some(session) if session.start == playing.start => {
                if session.number <= failed {
                    let waited = session.asked_at.elapsed() > RETRY;
                    let failures = if waited { 1 } else { session.failures + 1 };
                    if failures >= QUICK_TRIES {
                        return Heard::Nothing;
                    }
                    // Lights that went on without the sound do not stop for it.
                    let joins = session.joins || session.begun || waited;
                    self.play(&playing, joins, failures);
                    return self.heard(now);
                }
                if session.timeline != *playing.timeline {
                    session.timeline = playing.timeline.clone();
                    let edit = Message::Edit(session.timeline.clone());
                    let _ = self.messages.send(edit);
                }
            }
            _ => self.play(&playing, false, 0),
        }
        self.heard(now)
    }
}

impl SoundOutput for SoundPlayer {
    fn follow(&mut self, playing: Option<Playing>) -> Heard {
        self.follow_at(playing, Instant::now())
    }
}

fn has_sound(timeline: &Timeline) -> bool {
    let mut clips = timeline.clips.iter();
    clips.any(|clip| matches!(clip.content, ClipContent::Audio { .. }))
}

/// An open sound card.
struct Card {
    chunks: Producer<Chunk>,
    rate: u32,
    /// Plays until it is dropped. Tests have none.
    _stream: Option<cpal::Stream>,
}

struct Running {
    session: u64,
    mixer: Mixer,
    /// Whether the sound card has been given any of it.
    filling: bool,
}

struct Worker {
    shared: Arc<Shared>,
    messages: Sender<Message>,
    settings: SoundSettings,
    find: FindMedia,
    on_status: Box<dyn Fn(SoundStatus) + Send>,
    status: SoundStatus,
    card: Option<Card>,
    mixer: Option<Running>,
    idle_since: Instant,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Message>) {
        loop {
            let wait = match (&self.mixer, &self.card) {
                (Some(_), _) => TICK,
                (None, Some(_)) => IDLE,
                (None, None) => Duration::from_secs(3600),
            };
            match inbox.recv_timeout(wait) {
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while let Ok(message) = inbox.try_recv() {
                self.handle(message);
            }
            self.mix();
            if self.mixer.is_none() && self.card.is_some() && self.idle_since.elapsed() >= IDLE {
                self.card = None;
                self.report(None, None);
            }
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Play {
                session,
                timeline,
                at_ms,
            } => {
                if self.card.is_none() {
                    self.open_card();
                }
                self.mixer = None;
                match &self.card {
                    Some(card) => {
                        let mixer = Mixer::new(card.rate, timeline, at_ms, self.find.clone());
                        self.mixer = Some(Running {
                            session,
                            mixer,
                            filling: false,
                        });
                    }
                    None => self.shared.failed.store(session, Ordering::Release),
                }
            }
            Message::Edit(timeline) => {
                if let Some(running) = &mut self.mixer {
                    running.mixer.set_timeline(timeline);
                }
            }
            Message::Stop => {
                self.mixer = None;
                self.idle_since = Instant::now();
            }
            Message::Settings(settings) => {
                let moved = settings.device != self.settings.device;
                self.settings = settings;
                if moved && self.card.is_some() {
                    self.close_card();
                }
            }
            Message::Devices(reply) => {
                let _ = reply.send(devices());
            }
            Message::Lost(error) => {
                self.close_card();
                self.report(None, Some(error));
            }
        }
    }

    /// Lets go of the sound card. A running session ends too, and the player soon asks again.
    fn close_card(&mut self) {
        self.card = None;
        if let Some(running) = self.mixer.take() {
            self.shared.failed.store(running.session, Ordering::Release);
        }
    }

    /// Mixes until the sound card has enough for a while.
    fn mix(&mut self) {
        let (Some(running), Some(card)) = (&mut self.mixer, &mut self.card) else {
            return;
        };
        let Running {
            session,
            mixer,
            filling,
        } = running;
        // The sound card throws the last session away first. Without waiting for that, only a few
        // chunks would fit, and the new sound would start with a hiccup.
        if !*filling && card.chunks.slots() < card.chunks.buffer().capacity() {
            return;
        }
        while !card.chunks.is_full() && mixer.is_ready() {
            let mut chunk = Chunk {
                session: *session,
                at_ms: mixer.at_ms(),
                frames: [[0.0; 2]; CHUNK_FRAMES],
                len: 0,
            };
            chunk.len = mixer.render(&mut chunk.frames);
            let _ = card.chunks.push(chunk);
            *filling = true;
        }
    }

    fn open_card(&mut self) {
        match self.try_open() {
            Ok((card, name)) => {
                self.card = Some(card);
                self.report(Some(name), None);
            }
            Err(error) => self.report(None, Some(error)),
        }
    }

    fn try_open(&self) -> Result<(Card, String), String> {
        let host = cpal::default_host();
        let wanted = self.settings.device.as_ref().and_then(|id| id.parse().ok());
        // A show made for another sound card is still heard on this one.
        let device = wanted
            .and_then(|id| host.device_by_id(&id))
            .or_else(|| host.default_output_device())
            .ok_or("No sound card was found.")?;
        let name = device.to_string();
        let failed = |e: cpal::Error| format!("{name} could not start: {e}");
        let supported = device.default_output_config().map_err(failed)?;
        let config: StreamConfig = supported.into();
        let (chunks, speaker) = Speaker::new(self.shared.clone(), config.sample_rate);
        let messages = self.messages.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, speaker, messages),
            SampleFormat::F64 => stream::<f64>(&device, config, speaker, messages),
            SampleFormat::I16 => stream::<i16>(&device, config, speaker, messages),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, speaker, messages),
            SampleFormat::I32 => stream::<i32>(&device, config, speaker, messages),
            SampleFormat::U8 => stream::<u8>(&device, config, speaker, messages),
            SampleFormat::U16 => stream::<u16>(&device, config, speaker, messages),
            format => {
                return Err(format!(
                    "{name} uses {format} sound, which Hertz cannot make."
                ))
            }
        };
        let stream = stream.map_err(failed)?;
        stream.play().map_err(failed)?;
        let card = Card {
            chunks,
            rate: config.sample_rate,
            _stream: Some(stream),
        };
        Ok((card, name))
    }

    fn report(&mut self, device: Option<String>, error: Option<String>) {
        let status = SoundStatus { device, error };
        if status != self.status {
            self.status = status.clone();
            (self.on_status)(status);
        }
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut speaker: Speaker,
    messages: Sender<Message>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    device.build_output_stream(
        config,
        move |buffer: &mut [T], info: &cpal::OutputCallbackInfo| {
            let time = info.timestamp();
            let delay = time.playback.saturating_duration_since(time.callback);
            speaker.fill(buffer, channels, Instant::now() + delay);
        },
        move |error: cpal::Error| match error.kind() {
            // The sound goes on after these.
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => {
                let error = format!("The sound card stopped: {error}");
                let _ = messages.send(Message::Lost(error));
            }
        },
        Some(Duration::from_secs(5)),
    )
}

fn devices() -> Vec<SoundDevice> {
    let found = cpal::default_host().output_devices();
    let devices = found.into_iter().flatten();
    devices
        .filter_map(|device| {
            Some(SoundDevice {
                id: device.id().ok()?.to_string(),
                name: device.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{data, sweep};
    use hertz_model::{Automation, Clip, Lane, MediaId, TimelineSettings};

    const RATE: u32 = 44_100;
    /// The size of one buffer of the pretend sound card, and how late it is heard.
    const BUFFER: usize = 441;
    const LATENCY: Duration = Duration::from_millis(40);

    fn timeline() -> Part<Timeline> {
        Part::new(Timeline {
            id: 1,
            settings: TimelineSettings::new(String::new()),
            lanes: vec![Lane {
                id: 1,
                name: String::new(),
                muted: false,
            }],
            clips: vec![Clip {
                id: 1,
                lane: 1,
                start_ms: 0.0,
                length_ms: 2500.0,
                offset_ms: 0.0,
                content: ClipContent::Audio {
                    media: MediaId::new([1; 32]),
                    volume: Automation::default(),
                },
            }],
        })
    }

    /// Everything but the sound card.
    struct Rig {
        player: SoundPlayer,
        inbox: Receiver<Message>,
        worker: Worker,
        speaker: Speaker,
        /// What came out, and when it is heard.
        heard: Vec<(Instant, f32)>,
        next_buffer: Instant,
    }

    impl Rig {
        fn new() -> Self {
            let (messages, inbox) = channel();
            let shared = Arc::new(Shared::default());
            shared.set_volume(1.0);
            let (chunks, speaker) = Speaker::new(shared.clone(), RATE);
            let worker = Worker {
                shared: shared.clone(),
                messages: messages.clone(),
                settings: SoundSettings::default(),
                find: Arc::new(|_| Some(data("sweep.flac"))),
                on_status: Box::new(|_| {}),
                status: SoundStatus::default(),
                card: Some(Card {
                    chunks,
                    rate: RATE,
                    _stream: None,
                }),
                mixer: None,
                idle_since: Instant::now(),
            };
            Self {
                player: SoundPlayer::new(messages, shared),
                inbox,
                worker,
                speaker,
                heard: Vec::new(),
                next_buffer: Instant::now(),
            }
        }

        /// Runs the mixer and the card up to `now`, which may lie in the future.
        fn run_until(&mut self, now: Instant) {
            while self.next_buffer <= now {
                for message in self.inbox.try_iter() {
                    self.worker.handle(message);
                }
                // Real time, because files open on real threads.
                let ready = |worker: &mut Worker| {
                    let mixer = worker.mixer.as_mut();
                    mixer.is_none_or(|running| running.mixer.is_ready())
                };
                while !ready(&mut self.worker) {
                    thread::sleep(Duration::from_millis(1));
                }
                self.worker.mix();
                let mut buffer = [0.0f32; BUFFER * 2];
                let heard_at = self.next_buffer + LATENCY;
                self.speaker.fill(&mut buffer, 2, heard_at);
                for (i, frame) in buffer.chunks(2).enumerate() {
                    let wait = Duration::from_secs_f64(i as f64 / f64::from(RATE));
                    self.heard.push((heard_at + wait, frame[0]));
                }
                self.next_buffer += Duration::from_millis(10);
            }
        }

        fn sample_at(&self, moment: Instant) -> f32 {
            let index = self
                .heard
                .partition_point(|(heard_at, _)| *heard_at < moment);
            self.heard[index].1
        }

        fn follow(&mut self, playing: &Playing, now: Instant) -> Heard {
            self.player.follow_at(Some(Playing { ..*playing }), now)
        }
    }

    #[test]
    fn the_reported_position_is_what_comes_out_of_the_speakers() {
        let mut rig = Rig::new();
        let timeline = timeline();
        let start = rig.next_buffer;
        for (start_number, from_ms) in [(1, 0.0), (2, 1200.0)] {
            let playing = Playing {
                timeline: &timeline,
                start: start_number,
                position_ms: from_ms,
            };
            let begin = start + Duration::from_millis((start_number - 1) * 700);
            assert_eq!(rig.follow(&playing, begin), Heard::Soon);
            let mut checked = 0;
            for ms in (0..600).step_by(10) {
                let now = begin + Duration::from_millis(ms);
                rig.run_until(now);
                let heard = rig.follow(&playing, now);
                // The sample heard right now has left the card one latency ago.
                let Heard::At(at_ms) = heard else {
                    assert!(ms <= 60, "still {heard:?} after {ms} ms");
                    continue;
                };
                assert!(at_ms >= from_ms);
                if at_ms > from_ms + 20.0 {
                    let frame = (at_ms * f64::from(RATE) / 1000.0).round() as i64;
                    let sample = rig.sample_at(now);
                    let near = (frame - 2..=frame + 2).map(|f| (sweep(f)[0] - sample).abs());
                    assert!(near.fold(1.0, f32::min) < 0.03, "{ms} ms, frame {frame}");
                    checked += 1;
                }
            }
            assert!(checked > 40);
        }
    }

    #[test]
    fn stopping_and_jumping_never_clicks() {
        let mut rig = Rig::new();
        let timeline = timeline();
        let start = rig.next_buffer;
        for step in 0..40u32 {
            let playing = Playing {
                timeline: &timeline,
                start: 1 + u64::from(step / 5),
                position_ms: f64::from(step) * 30.0,
            };
            let playing = (step % 7 != 6).then_some(playing);
            rig.player.follow(playing);
            rig.run_until(start + Duration::from_millis(u64::from(step) * 25));
        }
        let samples = rig.heard.windows(2);
        let steepest = samples.map(|pair| (pair[1].1 - pair[0].1).abs());
        // The loudest tone itself moves up to 0.15 from one frame to the next.
        assert!(steepest.fold(0.0, f32::max) < 0.2);
        assert!(rig.heard.iter().any(|(_, sample)| sample.abs() > 0.3));
    }

    #[test]
    fn the_timeline_runs_alone_without_sound_or_a_sound_card() {
        let mut rig = Rig::new();
        let timeline_with_sound = timeline();
        let mut silent = timeline();
        silent.edit().clips.clear();
        let mut playing = Playing {
            timeline: &silent,
            start: 1,
            position_ms: 0.0,
        };
        assert_eq!(
            rig.player.follow(Some(Playing { ..playing })),
            Heard::Nothing
        );
        assert!(rig.inbox.try_recv().is_err(), "the card stays closed");

        playing.timeline = &timeline_with_sound;
        assert_eq!(rig.player.follow(Some(Playing { ..playing })), Heard::Soon);
        // It fails for good, so the lights go on after a few quick attempts.
        for attempt in 1..=QUICK_TRIES {
            rig.worker.handle(Message::Lost("Unplugged".into()));
            let session = u64::from(attempt);
            rig.player.shared.failed.store(session, Ordering::Release);
            let expected = if attempt < QUICK_TRIES {
                Heard::Soon
            } else {
                Heard::Nothing
            };
            let heard = rig.player.follow(Some(Playing { ..playing }));
            assert_eq!(heard, expected);
        }
        assert_eq!(rig.worker.status.error.as_deref(), Some("Unplugged"));

        // Later attempts leave the lights alone, whether they work or not.
        let session = rig.player.now.as_mut().unwrap();
        session.asked_at -= RETRY * 2;
        let heard = rig.player.follow(Some(Playing { ..playing }));
        assert_eq!(heard, Heard::Nothing);
        assert_eq!(rig.player.sessions, u64::from(QUICK_TRIES) + 1);
    }

    #[test]
    fn a_card_that_stops_asking_does_not_stop_the_lights() {
        let mut rig = Rig::new();
        let timeline = timeline();
        let playing = Playing {
            timeline: &timeline,
            start: 1,
            position_ms: 0.0,
        };
        let start = rig.next_buffer;
        rig.follow(&playing, start);
        rig.run_until(start + Duration::from_millis(300));
        let later = |ms| start + Duration::from_millis(ms);
        assert!(matches!(rig.follow(&playing, later(400)), Heard::At(_)));
        assert_eq!(rig.follow(&playing, later(2000)), Heard::Nothing);
    }
}
