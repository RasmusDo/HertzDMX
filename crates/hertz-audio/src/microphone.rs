//! Opens a microphone and lets the engine hear what it hears.

use crate::ear::{Ear, Grid};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use hertz_model::{Listener, Music, OutsideBeat};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How often new sound is looked at.
const TICK: Duration = Duration::from_millis(5);
/// Time between attempts to open a microphone that is missing.
const RETRY: Duration = Duration::from_secs(2);
/// A microphone that has sent nothing for this long has stopped working.
const STALLED: Duration = Duration::from_millis(1500);
/// Real microphones always have some noise. Exact silence for this long after the start means that
/// something keeps the sound away. Later it is a cable from a player that has stopped.
const MUTED: Duration = Duration::from_secs(4);

/// Settings of this computer. They do not belong in the project file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MicrophoneSettings {
    /// Listens all the time, so that the tempo follows the music. Otherwise only while the lights
    /// react to the sound.
    pub on: bool,
    /// The system's own choice when empty.
    pub device: Option<String>,
    /// How often strobes may flash in a second when the music drops. 0 is never.
    pub flashes: f32,
}

impl Default for MicrophoneSettings {
    fn default() -> Self {
        Self {
            on: false,
            device: None,
            flashes: 8.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneStatus {
    /// The name of the microphone in use. Empty while nothing listens.
    pub device: Option<String>,
    pub error: Option<String>,
}

enum Message {
    Settings(MicrophoneSettings),
    /// The lights need the sound, or no longer do.
    Wanted,
    Devices(Sender<Vec<MicrophoneDevice>>),
    /// The microphone stopped working.
    Lost(String),
}

/// What was heard last.
#[derive(Clone, Copy)]
struct Heard {
    music: Music,
    grid: Option<Grid>,
    /// The moment that the seconds of the grid count from.
    start: Instant,
    at: Instant,
}

#[derive(Default)]
struct Shared {
    wanted: AtomicBool,
    heard: Mutex<Option<Heard>>,
}

impl Shared {
    fn set(&self, heard: Option<Heard>) {
        *self.heard.lock().unwrap_or_else(PoisonError::into_inner) = heard;
    }
}

/// Changes the settings from the interface.
#[derive(Clone)]
pub struct Microphone {
    messages: Sender<Message>,
}

impl Microphone {
    /// The microphone stays closed until the settings or the engine ask for it. Give the hearing to
    /// the engine.
    pub fn start(
        settings: MicrophoneSettings,
        on_status: impl Fn(MicrophoneStatus) + Send + 'static,
    ) -> (Self, Hearing) {
        let (messages, inbox) = channel();
        let shared = Arc::new(Shared::default());
        let worker = Worker {
            shared: shared.clone(),
            messages: messages.clone(),
            settings,
            on_status: Box::new(on_status),
            status: MicrophoneStatus::default(),
            open: None,
            tried: None,
        };
        thread::Builder::new()
            .name("hertz-microphone".into())
            .spawn(move || worker.run(&inbox))
            .expect("could not start the microphone thread");
        let hearing = Hearing {
            messages: messages.clone(),
            shared,
        };
        (Self { messages }, hearing)
    }

    pub fn set_settings(&self, settings: MicrophoneSettings) {
        let _ = self.messages.send(Message::Settings(settings));
    }

    /// The microphones and other inputs that are connected now.
    pub fn devices(&self) -> Vec<MicrophoneDevice> {
        let (reply, answer) = channel();
        let _ = self.messages.send(Message::Devices(reply));
        answer.recv().unwrap_or_default()
    }
}

/// Tells the engine what is heard. It returns at once.
pub struct Hearing {
    messages: Sender<Message>,
    shared: Arc<Shared>,
}

impl Listener for Hearing {
    fn hear(&mut self, wanted: bool) -> Option<Music> {
        if self.shared.wanted.swap(wanted, Ordering::AcqRel) != wanted {
            let _ = self.messages.send(Message::Wanted);
        }
        let heard = *self
            .shared
            .heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        heard.map(|heard| heard.music_at(Instant::now()))
    }
}

impl Heard {
    fn music_at(&self, now: Instant) -> Music {
        if now.saturating_duration_since(self.at) > STALLED {
            return Music::default();
        }
        let since = now.saturating_duration_since(self.start).as_secs_f64();
        let beat = self.grid.map(|grid| OutsideBeat {
            bpm: grid.bpm as f32,
            bar: ((since - grid.beat) * grid.bpm / 60.0).rem_euclid(4.0),
        });
        Music { beat, ..self.music }
    }
}

/// Works out when the first sample was recorded. Samples arrive in buffers that are often late and
/// never early, so the earliest one is right.
#[derive(Default)]
struct Timing {
    start: Option<Instant>,
    checked: f64,
}

impl Timing {
    /// The clocks of the sound card and the computer drift apart by less than this.
    const DRIFT: f64 = 2e-4;
    /// Later than this, sound was lost.
    const GAP: Duration = Duration::from_millis(250);

    /// `seconds` of sound have arrived when `at` was recorded.
    fn arrived(&mut self, seconds: f64, at: Instant) -> Instant {
        let start = at
            .checked_sub(Duration::from_secs_f64(seconds))
            .unwrap_or(at);
        let drift = Duration::from_secs_f64((seconds - self.checked).max(0.0) * Self::DRIFT);
        self.checked = seconds;
        let start = match self.start {
            Some(known) if start <= known + Self::GAP => start.min(known + drift),
            _ => start,
        };
        *self.start.insert(start)
    }
}

/// The side that runs on the thread of the sound card. It never waits.
struct Recorder {
    samples: Producer<f32>,
    /// How many samples have been recorded, and when the last one was.
    arrived: Arc<Mutex<Option<(u64, Instant)>>>,
    count: u64,
}

impl Recorder {
    fn record<T: SizedSample>(&mut self, buffer: &[T], channels: usize, at: Instant)
    where
        f32: FromSample<T>,
    {
        for frame in buffer.chunks(channels.max(1)) {
            let sum: f32 = frame.iter().map(|s| f32::from_sample(*s)).sum();
            if self.samples.push(sum / frame.len() as f32).is_ok() {
                self.count += 1;
            }
        }
        // Missing one update does not matter.
        if let Ok(mut arrived) = self.arrived.try_lock() {
            *arrived = Some((self.count, at));
        }
    }
}

/// An open microphone.
struct Open {
    samples: Consumer<f32>,
    arrived: Arc<Mutex<Option<(u64, Instant)>>>,
    rate: u32,
    ear: Ear,
    timing: Timing,
    name: String,
    /// When it was opened, until something else than exact silence is heard.
    silent_since: Option<Instant>,
    /// Records until it is dropped. Tests have none.
    _stream: Option<cpal::Stream>,
}

impl Open {
    fn new(rate: u32, name: String) -> (Recorder, Self) {
        // Half a second, in case the computer is busy.
        let (producer, samples) = RingBuffer::new(rate as usize / 2);
        let arrived = Arc::new(Mutex::new(None));
        let recorder = Recorder {
            samples: producer,
            arrived: arrived.clone(),
            count: 0,
        };
        let open = Self {
            samples,
            arrived,
            rate,
            ear: Ear::new(rate),
            timing: Timing::default(),
            name,
            silent_since: Some(Instant::now()),
            _stream: None,
        };
        (recorder, open)
    }

    /// Listens to everything that has arrived. `None` when there was nothing new.
    fn listen(&mut self) -> Option<Heard> {
        let arrived = self.arrived.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, at) = (*arrived)?;
        drop(arrived);
        let waiting = self.samples.slots();
        if waiting == 0 {
            return None;
        }
        let samples = self.samples.read_chunk(waiting).ok()?;
        let mut sounds = false;
        self.ear.listen(samples.into_iter().inspect(|sample| {
            sounds |= *sample != 0.0;
        }));
        if sounds {
            self.silent_since = None;
        }
        let start = self.timing.arrived(count as f64 / f64::from(self.rate), at);
        Some(Heard {
            music: self.ear.music(),
            grid: self.ear.grid(),
            start,
            at,
        })
    }
}

struct Worker {
    shared: Arc<Shared>,
    messages: Sender<Message>,
    settings: MicrophoneSettings,
    on_status: Box<dyn Fn(MicrophoneStatus) + Send>,
    status: MicrophoneStatus,
    open: Option<Open>,
    /// The last failed attempt.
    tried: Option<Instant>,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Message>) {
        loop {
            self.follow_wishes();
            let wait = match (&self.open, self.tried) {
                (Some(_), _) => TICK,
                (None, Some(_)) => RETRY,
                (None, None) => Duration::from_secs(3600),
            };
            match inbox.recv_timeout(wait) {
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.listen();
        }
    }

    /// Opens the microphone when it is needed, and closes it otherwise.
    fn follow_wishes(&mut self) {
        if !self.settings.on && !self.shared.wanted.load(Ordering::Acquire) {
            self.tried = None;
            self.close();
            self.report(None, None);
            return;
        }
        let waits = self.tried.is_some_and(|tried| tried.elapsed() < RETRY);
        if self.open.is_some() || waits {
            return;
        }
        match self.try_open() {
            Ok(open) => {
                self.report(Some(open.name.clone()), None);
                self.open = Some(open);
                self.tried = None;
            }
            Err(error) => {
                self.tried = Some(Instant::now());
                self.report(None, Some(error));
            }
        }
    }

    fn close(&mut self) {
        if self.open.take().is_some() {
            self.shared.set(None);
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Settings(settings) => {
                if settings.device != self.settings.device {
                    self.close();
                    self.tried = None;
                }
                self.settings = settings;
            }
            Message::Wanted => {}
            Message::Devices(reply) => {
                let _ = reply.send(devices());
            }
            Message::Lost(error) => {
                self.close();
                self.tried = Some(Instant::now());
                self.report(None, Some(error));
            }
        }
    }

    fn listen(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        if let Some(mut heard) = open.listen() {
            heard.music.flashes = self.settings.flashes;
            self.shared.set(Some(heard));
        }
        let name = open.name.clone();
        let muted = open
            .silent_since
            .is_some_and(|since| since.elapsed() > MUTED);
        let error = muted.then(|| {
            format!(
                "No sound arrives from {name}. Check that it is not muted, and that the privacy \
                 settings of this computer let Hertz use the microphone."
            )
        });
        self.report(Some(name), error);
    }

    fn try_open(&self) -> Result<Open, String> {
        let host = cpal::default_host();
        let wanted = self.settings.device.as_ref().and_then(|id| id.parse().ok());
        let device = wanted
            .and_then(|id| host.device_by_id(&id))
            .or_else(|| host.default_input_device())
            .ok_or("No microphone was found.")?;
        let name = device.to_string();
        let failed = |e: cpal::Error| format!("{name} could not start: {e}");
        let supported = device.default_input_config().map_err(failed)?;
        let config: StreamConfig = supported.into();
        let (recorder, mut open) = Open::new(config.sample_rate, name.clone());
        let messages = self.messages.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, recorder, messages),
            SampleFormat::F64 => stream::<f64>(&device, config, recorder, messages),
            SampleFormat::I16 => stream::<i16>(&device, config, recorder, messages),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, recorder, messages),
            SampleFormat::I32 => stream::<i32>(&device, config, recorder, messages),
            SampleFormat::U8 => stream::<u8>(&device, config, recorder, messages),
            SampleFormat::U16 => stream::<u16>(&device, config, recorder, messages),
            format => {
                return Err(format!(
                    "{name} uses {format} sound, which Hertz cannot hear."
                ))
            }
        };
        let stream = stream.map_err(failed)?;
        stream.play().map_err(failed)?;
        open._stream = Some(stream);
        Ok(open)
    }

    fn report(&mut self, device: Option<String>, error: Option<String>) {
        let status = MicrophoneStatus { device, error };
        if status != self.status {
            self.status = status.clone();
            (self.on_status)(status);
        }
    }
}

fn stream<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    mut recorder: Recorder,
    messages: Sender<Message>,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    let rate = f64::from(config.sample_rate);
    device.build_input_stream(
        config,
        move |buffer: &[T], info: &cpal::InputCallbackInfo| {
            let time = info.timestamp();
            let age = time.callback.saturating_duration_since(time.capture);
            // The time belongs to the first sample. A wrong one must not count for much.
            let length = (buffer.len() / channels.max(1)) as f64 / rate;
            let late = age.as_secs_f64().min(0.5) - length;
            let now = Instant::now();
            let late = Duration::from_secs_f64(late.max(0.0));
            recorder.record(buffer, channels, now.checked_sub(late).unwrap_or(now));
        },
        move |error: cpal::Error| match error.kind() {
            // The sound goes on after these.
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
            _ => {
                let error = format!("The microphone stopped: {error}");
                let _ = messages.send(Message::Lost(error));
            }
        },
        Some(Duration::from_secs(5)),
    )
}

fn devices() -> Vec<MicrophoneDevice> {
    let found = cpal::default_host().input_devices();
    let devices = found.into_iter().flatten();
    devices
        .filter_map(|device| {
            Some(MicrophoneDevice {
                id: device.id().ok()?.to_string(),
                name: device.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{hat, kick};

    const RATE: u32 = 48_000;
    const BPM: f64 = 126.0;

    /// Plays drums into both channels of a microphone, whose buffers arrive late by the milliseconds
    /// that `late` tells. Returns when the first sample was played, and what was heard at the end.
    fn record(open: &mut Open, recorder: &mut Recorder, late: fn(u32) -> u64) -> (Instant, Heard) {
        let began = Instant::now();
        let beat = 60.0 / BPM;
        let mut heard = None;
        for number in 0..2000 {
            let buffer: Vec<i16> = (number * 480..(number + 1) * 480)
                .flat_map(|i| {
                    let t = f64::from(i) / f64::from(RATE) % beat;
                    let level = kick(t, i) + hat((t + beat / 2.0) % beat, i);
                    [(level * 10_000.0) as i16; 2]
                })
                .collect();
            let end = Duration::from_millis(u64::from(number + 1) * 10 + late(number));
            recorder.record(&buffer, 2, began + end);
            heard = open.listen().or(heard);
        }
        (began, heard.unwrap())
    }

    #[test]
    fn the_beat_is_told_for_the_moment_it_is_asked_for() {
        let (mut recorder, mut open) = Open::new(RATE, String::new());
        let late = |number: u32| u64::from(number.wrapping_mul(2_654_435_761) >> 27);
        let (began, heard) = record(&mut open, &mut recorder, late);
        for ms in [20_000, 20_111, 21_234] {
            let beat = heard.music_at(began + Duration::from_millis(ms)).beat;
            let beat = beat.unwrap();
            assert!((f64::from(beat.bpm) - BPM).abs() < 0.1, "{beat:?}");
            let off = beat.bar - ms as f64 / 60_000.0 * BPM;
            let off = (off - off.round()) * 60_000.0 / BPM;
            assert!(off.abs() < 25.0, "{off} ms off");
        }
        // Nothing has arrived for some time.
        let later = began + Duration::from_secs(25);
        assert_eq!(heard.music_at(later), Music::default());
    }

    #[test]
    fn lost_sound_moves_the_start() {
        let mut timing = Timing::default();
        let began = Instant::now();
        let at = |ms: u64| began + Duration::from_millis(ms);
        assert_eq!(timing.arrived(0.01, at(30)), at(20));
        // Late buffers do not count, and early ones do.
        assert_eq!(timing.arrived(0.02, at(60)).max(at(21)), at(21));
        assert_eq!(timing.arrived(0.03, at(35)), at(5));
        // The computer slept for a second.
        assert_eq!(timing.arrived(0.04, at(1050)), at(1010));
    }

    #[test]
    fn it_listens_only_while_it_is_needed() {
        let settings = MicrophoneSettings::default();
        let (statuses, inbox) = channel();
        let on_status = move |status| {
            let _ = statuses.send(status);
        };
        let (_microphone, mut hearing) = Microphone::start(settings, on_status);
        assert_eq!(hearing.hear(false), None);
        // It was not needed until now.
        assert_eq!(hearing.hear(true), None);
        let status: MicrophoneStatus = inbox.recv_timeout(Duration::from_secs(5)).unwrap();
        // Computers without a microphone say so.
        assert!(status.error.is_some() || status.device.is_some());
        hearing.hear(false);
        while inbox.recv_timeout(Duration::from_secs(5)).unwrap() != MicrophoneStatus::default() {}
    }

    #[test]
    fn old_settings_files_still_work() {
        let settings: MicrophoneSettings = serde_json::from_str(r#"{"on":true}"#).unwrap();
        assert!(settings.on);
        assert_eq!(settings.flashes, 8.0);
    }
}
