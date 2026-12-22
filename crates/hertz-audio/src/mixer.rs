//! Mixes the sound clips of a timeline.

use crate::decode::Reader;
use crate::resample::Resampler;
use crate::speaker::CHUNK_FRAMES;
use crate::{FindMedia, Frame};
use hertz_model::{Automation, Clip, ClipContent, ClipId, MediaId, Shared, Timeline};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

/// Files open this long before they are needed, so that a slow disk is not heard.
const PREPARE_MS: f64 = 4000.0;
/// Where a clip cuts into a sound, it fades this long instead of clicking.
const EDGE_MS: f64 = 3.0;

/// An open file, or nothing when it is missing or cannot be played.
type Source = Option<(Reader, Resampler)>;

struct Voice {
    clip: ClipId,
    media: MediaId,
    /// Empty until the file has been opened.
    source: Option<Source>,
}

pub struct Mixer {
    rate: u32,
    timeline: Shared<Timeline>,
    /// Frames from the start of the timeline.
    at: i64,
    voices: Vec<Voice>,
    find: FindMedia,
    opened: (Sender<Opened>, Receiver<Opened>),
    scratch: Vec<Frame>,
}

struct Opened {
    clip: ClipId,
    media: MediaId,
    source: Source,
}

impl Mixer {
    pub fn new(rate: u32, timeline: Shared<Timeline>, at_ms: f64, find: FindMedia) -> Self {
        let mut mixer = Self {
            rate,
            timeline,
            at: 0,
            voices: Vec::new(),
            find,
            opened: channel(),
            scratch: Vec::new(),
        };
        mixer.at = mixer.frames(at_ms);
        mixer.prepare();
        mixer
    }

    pub fn set_timeline(&mut self, timeline: Shared<Timeline>) {
        self.timeline = timeline;
        self.prepare();
    }

    fn frames(&self, ms: f64) -> i64 {
        (ms * f64::from(self.rate) / 1000.0).round() as i64
    }

    pub fn at_ms(&self) -> f64 {
        self.at as f64 * 1000.0 / f64::from(self.rate)
    }

    /// Opens the files needed soon and closes those that are done. Opening happens on other
    /// threads, because finding a place in a long MP3 takes time.
    fn prepare(&mut self) {
        let now = self.at_ms();
        let length = self.timeline.length_ms();
        let wanted = |clip: &Clip| {
            // Ends a little late, so that a clip is not closed and opened again around its end.
            let near =
                |now: f64| (clip.start_ms - PREPARE_MS..clip.end_ms() + 100.0).contains(&now);
            let next_lap = self.timeline.settings.looped && near(now - length);
            !self.timeline.is_muted(clip.lane) && (near(now) || next_lap)
        };
        let clips = self.timeline.clips.iter().filter(|clip| wanted(clip));
        let clips: Vec<_> = clips
            .filter_map(|clip| Some((clip.id, clip.media()?.clone(), clip.content_ms(now))))
            .collect();
        self.voices.retain(|voice| {
            clips
                .iter()
                .any(|c| c.0 == voice.clip && c.1 == voice.media)
        });
        for (clip, media, content_ms) in clips {
            if self.voices.iter().any(|voice| voice.clip == clip) {
                continue;
            }
            self.voices.push(Voice {
                clip,
                media: media.clone(),
                source: None,
            });
            let (find, sender) = (self.find.clone(), self.opened.0.clone());
            let rate = self.rate;
            let first = self
                .frames(content_ms)
                .max(self.frames(self.offset_ms(clip)));
            thread::spawn(move || {
                let source = open(&find, &media, rate, first);
                let _ = sender.send(Opened {
                    clip,
                    media,
                    source,
                });
            });
        }
    }

    fn offset_ms(&self, id: ClipId) -> f64 {
        let clip = self.timeline.clips.iter().find(|clip| clip.id == id);
        clip.map_or(0.0, |clip| clip.offset_ms)
    }

    /// Whether every file that the next chunk needs is open.
    pub fn is_ready(&mut self) -> bool {
        for opened in self.opened.1.try_iter() {
            let voice = self.voices.iter_mut();
            let mut waiting = voice.filter(|v| v.clip == opened.clip && v.media == opened.media);
            if let Some(voice) = waiting.next() {
                voice.source = Some(opened.source);
            }
        }
        let now = self.at_ms();
        let soon = now + CHUNK_FRAMES as f64 * 1000.0 / f64::from(self.rate);
        let length = self.timeline.length_ms();
        let needed = |clip: &Clip| {
            let within = |from: f64, to: f64| clip.start_ms < to && clip.end_ms() > from;
            let next_lap = self.timeline.settings.looped && within(now - length, soon - length);
            within(now, soon) || next_lap
        };
        let mut clips = self.timeline.clips.iter().filter(|clip| needed(clip));
        !clips.any(|clip| {
            let mut voices = self.voices.iter();
            voices.any(|voice| voice.clip == clip.id && voice.source.is_none())
        })
    }

    /// Mixes the next frames of the timeline. A timeline that loops starts over without a gap.
    /// Returns how many frames it filled, which is fewer only at that point.
    pub fn render(&mut self, out: &mut [Frame]) -> usize {
        let end = self.frames(self.timeline.length_ms());
        let mut count = out.len();
        if self.timeline.settings.looped && end > 0 {
            if self.at >= end {
                self.at %= end;
            }
            count = count.min((end - self.at) as usize);
        }
        let out = &mut out[..count];
        out.fill([0.0; 2]);
        self.is_ready();
        self.prepare();

        let mut scratch = std::mem::take(&mut self.scratch);
        let timeline = self.timeline.clone();
        for voice in &mut self.voices {
            let Some(Some((reader, resampler))) = &mut voice.source else {
                continue;
            };
            let clip = timeline.clips.iter().find(|clip| clip.id == voice.clip);
            let Some((clip, volume)) = clip.and_then(|clip| match &clip.content {
                ClipContent::Audio { volume, .. } => Some((clip, volume)),
                ClipContent::Scene { .. } => None,
            }) else {
                continue;
            };
            let part = Part::new(clip, &timeline, self.rate, self.at, count);
            let Some(part) = part else { continue };
            scratch.resize(part.count, [0.0; 2]);
            resampler.read(reader, part.first, &mut scratch);
            part.apply_volume(volume, self.rate, &mut scratch);
            for (sum, frame) in out[part.skip..].iter_mut().zip(&scratch) {
                sum[0] += frame[0];
                sum[1] += frame[1];
            }
        }
        self.scratch = scratch;
        self.at += count as i64;
        count
    }
}

fn open(find: &FindMedia, media: &MediaId, rate: u32, first: i64) -> Source {
    let mut reader = Reader::open(&find(media)?).ok()?;
    let resampler = Resampler::new(reader.rate(), rate);
    // Finds the place in the file now, so the first real read is fast.
    resampler.read(&mut reader, first, &mut [[0.0; 2]; 1]);
    Some((reader, resampler))
}

/// The part of a clip that falls within a block of output.
struct Part {
    /// Output frames before the clip starts.
    skip: usize,
    count: usize,
    /// First frame of the sound.
    first: i64,
    /// Frames since the clip started, when it fades in, and until it ends, when it fades out.
    since_start: Option<i64>,
    until_end: Option<i64>,
}

impl Part {
    fn new(clip: &Clip, timeline: &Timeline, rate: u32, at: i64, count: usize) -> Option<Self> {
        let frames = |ms: f64| (ms * f64::from(rate) / 1000.0).round() as i64;
        let (start, end) = (frames(clip.start_ms), frames(clip.end_ms()));
        let from = at.max(start);
        let to = (at + count as i64).min(end);
        if from >= to {
            return None;
        }
        let mut others = timeline.clips.iter().filter(|other| other.id != clip.id);
        let cuts_in = clip.offset_ms > 0.0 && !others.clone().any(|other| clip.continues(other));
        let cuts_out = !others.any(|other| other.continues(clip));
        Some(Self {
            skip: (from - at) as usize,
            count: (to - from) as usize,
            // Rounded once for the whole sound, so the halves of a split clip fit exactly.
            first: from - frames(clip.start_ms - clip.offset_ms),
            since_start: cuts_in.then_some(from - start),
            until_end: cuts_out.then_some(end - from),
        })
    }

    fn apply_volume(&self, volume: &Automation, rate: u32, block: &mut [Frame]) {
        let level = |frame: i64| {
            let ms = frame as f64 * 1000.0 / f64::from(rate);
            volume.at(ms).clamp(0.0, 1.0)
        };
        let from = level(self.first);
        let to = level(self.first + block.len() as i64);
        let step = (to - from) / block.len() as f32;
        let edge = (EDGE_MS * f64::from(rate) / 1000.0) as f32;
        for (i, frame) in block.iter_mut().enumerate() {
            let mut level = from + step * i as f32;
            if let Some(since) = self.since_start {
                level *= ((since + i as i64) as f32 / edge).min(1.0);
            }
            if let Some(until) = self.until_end {
                level *= ((until - i as i64) as f32 / edge).min(1.0);
            }
            frame[0] *= level;
            frame[1] *= level;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wav;
    use hertz_model::{AutomationPoint, Lane, Line, TimelineSettings};
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    const RATE: u32 = 48_000;

    /// A sound whose every frame says which one it is.
    fn counting(path: &Path) {
        wav(path, RATE, (0..RATE).map(|i| [value(i64::from(i)), 0.0]));
    }

    fn value(frame: i64) -> f32 {
        (frame + 1) as f32 / 100_000.0
    }

    fn clip(id: ClipId, start_ms: f64, length_ms: f64, offset_ms: f64) -> Clip {
        Clip {
            id,
            lane: 1,
            start_ms,
            length_ms,
            offset_ms,
            content: ClipContent::Audio {
                media: MediaId::new([1; 32]),
                volume: Automation::default(),
            },
        }
    }

    fn timeline(clips: Vec<Clip>, looped: bool) -> Shared<Timeline> {
        Shared::new(Timeline {
            id: 1,
            settings: TimelineSettings {
                looped,
                ..TimelineSettings::new(String::new())
            },
            lanes: vec![Lane {
                id: 1,
                name: String::new(),
                muted: false,
            }],
            clips,
        })
    }

    /// Mixes the left side of `ms` milliseconds.
    fn mix(timeline: Shared<Timeline>, from_ms: f64, ms: usize) -> Vec<f32> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("counting");
        counting(&path);
        let mut mixer = Mixer::new(
            RATE,
            timeline,
            from_ms,
            Arc::new(move |_| Some(path.clone())),
        );
        let mut out = vec![[0.0; 2]; ms * RATE as usize / 1000];
        let mut done = 0;
        while done < out.len() {
            while !mixer.is_ready() {
                thread::sleep(Duration::from_millis(1));
            }
            let end = (done + 256).min(out.len());
            done += mixer.render(&mut out[done..end]);
        }
        out.iter().map(|frame| frame[0]).collect()
    }

    fn assert_near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "{a} should be {b}");
    }

    #[test]
    fn clips_play_at_their_exact_frame() {
        let out = mix(timeline(vec![clip(1, 10.0, 100.0, 0.0)], false), 0.0, 200);
        assert_eq!(out[479], 0.0);
        assert_near(out[480], value(0));
        assert_near(out[3000], value(2520));
        assert_eq!(out[480 + 4800], 0.0);
        // The same place, reached by a jump.
        let jumped = mix(timeline(vec![clip(1, 10.0, 100.0, 0.0)], false), 50.0, 100);
        assert_near(jumped[600], out[3000]);
    }

    #[test]
    fn a_split_clip_sounds_like_the_whole() {
        let whole = mix(timeline(vec![clip(1, 10.3, 300.0, 100.0)], false), 0.0, 400);
        let halves = vec![clip(1, 10.3, 77.7, 100.0), clip(2, 88.0, 222.3, 177.7)];
        let split = mix(timeline(halves, false), 0.0, 400);
        for (a, b) in whole.iter().zip(&split) {
            assert_near(*a, *b);
        }
    }

    #[test]
    fn a_cut_fades_for_a_moment() {
        let out = mix(timeline(vec![clip(1, 0.0, 100.0, 500.0)], false), 0.0, 100);
        let steps = out.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        assert!(out[0] == 0.0 && steps.fold(0.0, f32::max) < 0.01);
        assert_near(out[2400], value(26_400));
        assert!(out[4799] < 0.01);
    }

    #[test]
    fn a_loop_has_no_gap() {
        let out = mix(timeline(vec![clip(1, 0.0, 100.0, 0.0)], true), 60.0, 200);
        assert_near(out[1920], value(0));
        assert_near(out[1920 + 4800 + 10], value(10));
    }

    #[test]
    fn volume_follows_its_curve_and_overlapping_clips_add_up() {
        let mut quiet = clip(1, 0.0, 200.0, 0.0);
        let point = |at_ms, value| AutomationPoint {
            at_ms,
            value,
            line: Line::Linear,
        };
        if let ClipContent::Audio { volume, .. } = &mut quiet.content {
            volume.points = vec![point(0.0, 0.0), point(200.0, 1.0)];
        }
        let out = mix(timeline(vec![quiet.clone()], false), 0.0, 200);
        assert_near(out[4800], value(4800) / 2.0);
        let out = mix(
            timeline(vec![quiet, clip(2, 0.0, 200.0, 0.0)], false),
            0.0,
            200,
        );
        assert_near(out[4800], value(4800) * 1.5);
    }

    #[test]
    fn missing_files_and_muted_lanes_are_silent() {
        let one = || vec![clip(1, 0.0, 100.0, 0.0)];
        let mut mixer = Mixer::new(RATE, timeline(one(), false), 0.0, Arc::new(|_| None));
        while !mixer.is_ready() {
            thread::sleep(Duration::from_millis(1));
        }
        let mut out = [[1.0; 2]; 256];
        mixer.render(&mut out);
        assert_eq!(out, [[0.0; 2]; 256]);

        let mut muted = timeline(one(), false);
        muted.edit().lanes[0].muted = true;
        assert!(mix(muted, 0.0, 50).iter().all(|sample| *sample == 0.0));
    }
}
