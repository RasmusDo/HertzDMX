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
/// Time between attempts to find a sound card that is missing.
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

    fn play(&mut self, playing: &Playing, joins: bool) {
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
}

impl SoundOutput for SoundPlayer {
    fn follow(&mut self, playing: Option<Playing>) -> Heard {
        let Some(playing) = playing.filter(|p| has_sound(p.timeline)) else {
            self.stop();
            return Heard::Nothing;
        };
        let failed = self.shared.failed.load(Ordering::Acquire);
        match &mut self.now {
            Some(session) if session.start == playing.start => {
                if session.number <= failed {
                    // Tries again now and then, in case the sound card comes back.
                    if session.asked_at.elapsed() > RETRY {
                        self.play(&playing, true);
                    }
                    return Heard::Nothing;
                }
                if session.timeline != *playing.timeline {
                    session.timeline = playing.timeline.clone();
                    let edit = Message::Edit(session.timeline.clone());
                    let _ = self.messages.send(edit);
                }
            }
            _ => self.play(&playing, false),
        }
        self.heard(Instant::now())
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
    /// Plays until it is dropped.
    _stream: cpal::Stream,
}

struct Worker {
    shared: Arc<Shared>,
    messages: Sender<Message>,
    settings: SoundSettings,
    find: FindMedia,
    on_status: Box<dyn Fn(SoundStatus) + Send>,
    status: SoundStatus,
    card: Option<Card>,
    /// The running session and what it plays.
    mixer: Option<(u64, Mixer)>,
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
                        self.mixer = Some((session, mixer));
                    }
                    None => self.shared.failed.store(session, Ordering::Release),
                }
            }
            Message::Edit(timeline) => {
                if let Some((_, mixer)) = &mut self.mixer {
                    mixer.set_timeline(timeline);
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
        if let Some((session, _)) = self.mixer.take() {
            self.shared.failed.store(session, Ordering::Release);
        }
    }

    /// Mixes until the sound card has enough for a while.
    fn mix(&mut self) {
        let (Some((session, mixer)), Some(card)) = (&mut self.mixer, &mut self.card) else {
            return;
        };
        while !card.chunks.is_full() && mixer.is_ready() {
            let mut chunk = Chunk {
                session: *session,
                at_ms: mixer.at_ms(),
                frames: [[0.0; 2]; CHUNK_FRAMES],
                len: 0,
            };
            chunk.len = mixer.render(&mut chunk.frames);
            let _ = card.chunks.push(chunk);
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
            _stream: stream,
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
