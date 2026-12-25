//! Understands music while it plays: its beat, the kinds of sound in it, how far a song has built up,
//! and when another song begins.

use crate::tempo::{beat_in, Bands, Slicer, BANDS, SLICES_PER_SECOND};
use hertz_model::{Music, MusicPart};
use std::collections::VecDeque;

const SLICE: f64 = 1.0 / SLICES_PER_SECOND as f64;
/// How much of the music the beat is found in. Longer is steadier, shorter follows a new song sooner.
const WINDOW: usize = 12 * SLICES_PER_SECOND as usize;
/// The beat can be found once there is this much of a song.
const ENOUGH: usize = 6 * SLICES_PER_SECOND as usize;
/// The beat is looked for this often, in slices.
const LOOK_EVERY: u64 = SLICES_PER_SECOND / 2;

/// A tempo that is this close is still the same one.
const SAME_TEMPO: f64 = 0.015;
/// Beats this far off, in beats, are not where they were expected.
const OFF_BEAT: f64 = 0.15;
/// How often the beat has to be found somewhere else in a row before it counts, and how often another
/// tempo.
const SURE: u32 = 4;
const SURE_OF_TEMPO: u32 = 8;
/// The same for a tempo that is related to the old one, such as half of it. That is more often a
/// mistake than a new song.
const VERY_SURE: u32 = 24;
const RELATED: [f64; 6] = [0.5, 2.0 / 3.0, 0.75, 4.0 / 3.0, 1.5, 2.0];
/// Without a beat for this many looks, as in a long break, the tempo is let go.
const LOST: u32 = 16;
/// Another tempo within this many seconds belongs to the same song.
const SHORTEST_SONG: f64 = 20.0;

/// Below this power there is nothing but the noise of the sound card.
const SILENCE: f64 = 1e-8;
/// The music has stopped when it is this much weaker than it was.
const STOPPED: f64 = 0.01;
/// And it begins again when it is this strong. The last echoes of a song are no new one.
const BEGINS: f64 = 0.05;
/// Seconds without music between two songs. Many songs hold their breath for a second before a drop.
const PAUSE: f64 = 1.5;

/// The bass is back above the first part of its usual power, and gone below the second.
const BASS_BACK: f64 = 0.25;
const BASS_GONE: f64 = 0.1;
/// A kick has at least this part of the power of the strongest one lately.
const KICK: f64 = 0.25;
/// Seconds without bass before its return is a drop.
const BREAK: f64 = 4.0;
/// Below this energy, the bass coming back is no drop but a calm song that goes on.
const LIVELY: f64 = 0.6;
/// Drums are counted over this many seconds. This many in a second is as busy as it gets.
const DRUMS_OVER: f64 = 3.0;
const BUSY: f64 = 4.0;
/// How long a drop lasts, in beats.
const DROP: f64 = 16.0;
/// In a build-up, voices and drums get this much stronger within `RISE_OVER` seconds.
const RISE: f64 = 1.6;
const RISE_OVER: usize = 3 * SLICES_PER_SECOND as usize;

/// The part of a difference that is left after one slice, when most of it is gone after `seconds`.
fn fade(seconds: f64) -> f64 {
    (-SLICE / seconds).exp()
}

/// Follows a value upwards at once and downwards slowly.
fn follow_peak(peak: &mut f64, value: f64, seconds: f64) {
    *peak = (*peak * fade(seconds)).max(value);
}

fn follow(average: &mut f64, value: f64, seconds: f64) {
    *average = value + (*average - value) * fade(seconds);
}

/// Hears when one kind of drum is hit.
#[derive(Default)]
struct Hits {
    count: u32,
    /// How hard the hits were lately.
    usual: f64,
    /// Slices since the last one.
    since: u64,
}

impl Hits {
    /// Less than this is no hit, whatever came before.
    const WEAKEST: f64 = 1.0;
    /// A hit is at least this much of the usual one.
    const PART: f64 = 0.5;

    /// `rise` is how much louder it got. Hits that follow within `gap` slices belong together.
    fn hear(&mut self, rise: f64, gap: u64) {
        self.since += 1;
        if self.since >= gap && rise > Self::WEAKEST.max(self.usual * Self::PART) {
            self.count = self.count.wrapping_add(1);
            self.since = 0;
        }
        follow_peak(&mut self.usual, rise, 4.0);
    }
}

/// When the beats are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub bpm: f64,
    /// A moment in seconds that a beat falls on, since the listening began.
    pub beat: f64,
}

impl Grid {
    /// How many beats a moment is away from the closest beat, from -0.5 to 0.5.
    fn off(&self, moment: f64) -> f64 {
        let beats = (moment - self.beat) * self.bpm / 60.0;
        beats - beats.round()
    }
}

/// Another beat than the one that is followed, until it is sure.
struct Doubt {
    grid: Grid,
    seen: u32,
}

pub struct Ear {
    slicer: Slicer,
    /// The slices of this song, the newest last, up to `WINDOW` of them.
    recent: VecDeque<Bands>,
    /// All slices since the listening began.
    now: u64,
    grid: Option<Grid>,
    doubt: Option<Doubt>,
    /// Looks in a row without a beat.
    lost: u32,

    /// The usual power of every band, to compare drums with.
    average: Bands,
    /// How loud each of the last slices was in every band, the newest first.
    loud: [Bands; 4],
    /// The power of the last slice in the bass, and the most that it was lately.
    last_bass: f64,
    hardest: f64,
    kicks: Hits,
    snares: Hits,
    hats: Hits,
    /// The most power each band had lately, and how strong it is now as a part of that.
    most: Bands,
    levels: Bands,

    power: f64,
    loudest: f64,
    /// Seconds of silence. There is no song before the first sound.
    silent: f64,
    playing: bool,
    songs: u32,
    song_began: f64,

    /// The power of every band over about a second, and the most that was.
    broad: Bands,
    fullest: Bands,
    /// What voices and drums had, for as long as `RISE_OVER`.
    rising: VecDeque<f64>,
    has_bass: bool,
    without_bass: f64,
    building: bool,
    /// When the last drop began.
    drop: Option<f64>,
    /// When the last kicks were, and all drums but hats.
    kicked: VecDeque<f64>,
    drummed: VecDeque<f64>,
    energy: f64,
}

impl Ear {
    pub fn new(rate: u32) -> Self {
        Self {
            slicer: Slicer::new(rate),
            recent: VecDeque::with_capacity(WINDOW),
            now: 0,
            grid: None,
            doubt: None,
            lost: 0,
            average: [0.0; BANDS],
            loud: [[0.0; BANDS]; 4],
            last_bass: 0.0,
            hardest: 0.0,
            kicks: Hits::default(),
            snares: Hits::default(),
            hats: Hits::default(),
            most: [0.0; BANDS],
            levels: [0.0; BANDS],
            power: 0.0,
            loudest: 0.0,
            silent: PAUSE,
            playing: false,
            songs: 0,
            song_began: 0.0,
            broad: [0.0; BANDS],
            fullest: [0.0; BANDS],
            rising: VecDeque::with_capacity(RISE_OVER),
            has_bass: false,
            without_bass: 0.0,
            building: false,
            drop: None,
            kicked: VecDeque::new(),
            drummed: VecDeque::new(),
            energy: 0.0,
        }
    }

    pub fn listen(&mut self, samples: impl IntoIterator<Item = f32>) {
        for sample in samples {
            if let Some(slice) = self.slicer.next(sample.into()) {
                let per_sample = SLICES_PER_SECOND as f64 / f64::from(self.slicer.rate());
                self.slice(slice.map(|power| power * per_sample));
            }
        }
    }

    pub fn grid(&self) -> Option<Grid> {
        self.grid
    }

    /// Without the beat, which depends on the moment it is asked for.
    pub fn music(&self) -> Music {
        if !self.playing {
            return Music {
                songs: self.songs,
                kicks: self.kicks.count,
                snares: self.snares.count,
                hats: self.hats.count,
                ..Music::default()
            };
        }
        let [bass, low, high, bright] = self.levels.map(|level| level as f32);
        Music {
            beat: None,
            part: self.part(),
            energy: self.energy as f32,
            level: (self.power / self.loudest.max(SILENCE)).sqrt().min(1.0) as f32,
            bass,
            mid: low.max(high),
            high: bright,
            kicks: self.kicks.count,
            snares: self.snares.count,
            hats: self.hats.count,
            songs: self.songs,
            flashes: 0.0,
        }
    }

    fn seconds(&self) -> f64 {
        self.now as f64 * SLICE
    }

    fn slice(&mut self, slice: Bands) {
        self.now += 1;
        self.hear_silence(slice.iter().sum());
        if !self.playing {
            self.levels = [0.0; BANDS];
            return;
        }
        if self.recent.len() == WINDOW {
            self.recent.pop_front();
        }
        self.recent.push_back(slice);
        self.hear_drums(slice);
        self.hear_part(slice);
        if self.now.is_multiple_of(LOOK_EVERY) && self.recent.len() >= ENOUGH {
            self.look_for_beat();
        }
    }

    /// Notices when the music stops, and when the next song begins.
    fn hear_silence(&mut self, power: f64) {
        follow(&mut self.power, power, 0.1);
        // After a loud song, a quiet one is heard within some seconds.
        let forgets = if self.playing { 60.0 } else { 4.0 };
        follow_peak(&mut self.loudest, self.power, forgets);
        let part = if self.playing { STOPPED } else { BEGINS };
        if self.power < (self.loudest * part).max(SILENCE) {
            self.silent += SLICE;
            if self.silent >= PAUSE && self.playing {
                self.playing = false;
                self.forget();
            }
            return;
        }
        self.silent = 0.0;
        if !self.playing {
            self.playing = true;
            self.begin_song();
        }
    }

    fn begin_song(&mut self) {
        self.songs = self.songs.wrapping_add(1);
        self.song_began = self.seconds();
    }

    /// Another song has nothing to do with the last one.
    fn forget(&mut self) {
        self.recent.clear();
        self.grid = None;
        self.doubt = None;
        self.lost = 0;
        self.broad = [0.0; BANDS];
        self.fullest = [0.0; BANDS];
        self.rising.clear();
        self.has_bass = false;
        self.without_bass = 0.0;
        self.building = false;
        self.drop = None;
        self.kicked.clear();
        self.drummed.clear();
        self.energy = 0.0;
    }

    fn hear_drums(&mut self, slice: Bands) {
        let mut loud = [0.0; BANDS];
        for (band, power) in slice.into_iter().enumerate() {
            // The first slices of a song have nothing to compare with yet.
            let known = (self.recent.len() as f64 * SLICE).clamp(0.05, 8.0);
            follow(&mut self.average[band], power, known);
            // A band with next to nothing in it is only noise.
            let least = (self.power * 1e-4).max(SILENCE * 1e-2);
            loud[band] = (1.0 + 20.0 * power / self.average[band].max(least)).ln();
            follow_peak(&mut self.most[band], power, 15.0);
            let level = (power / self.most[band].max(least)).sqrt();
            follow_peak(&mut self.levels[band], level, 0.12);
        }
        self.loud.rotate_right(1);
        self.loud[0] = loud;
        let [now, last, before, earlier] = self.loud;
        let rise = |band: usize| now[band] - (before[band] + earlier[band]) / 2.0;
        // A slice is shorter than a wave of the bass, so two of them count together.
        let bass = (now[0] + last[0]) / 2.0 - before[0].max(earlier[0]);
        let (kicks, snares) = (self.kicks.count, self.snares.count);
        // Bass notes between the kicks are not as strong.
        let strength = slice[0].max(self.last_bass);
        self.last_bass = slice[0];
        follow_peak(&mut self.hardest, strength, 5.0);
        let kicks_in = strength > self.hardest * KICK;
        self.kicks.hear(if kicks_in { bass } else { 0.0 }, 15);
        // A snare has noise from the middle up, and a hat only at the top.
        let (middle, top) = (rise(2), rise(3));
        self.snares.hear(middle.min(top), 15);
        if self.snares.since > 3 {
            self.hats.hear(top - middle.max(0.0) / 2.0, 8);
        }
        let now = self.seconds();
        if kicks != self.kicks.count {
            self.kicked.push_back(now);
        }
        if kicks != self.kicks.count || snares != self.snares.count {
            self.drummed.push_back(now);
        }
        for list in [&mut self.kicked, &mut self.drummed] {
            while list.front().is_some_and(|at| now - at > DRUMS_OVER) {
                list.pop_front();
            }
        }
    }

    fn hear_part(&mut self, slice: Bands) {
        self.hear_energy();
        for (band, power) in slice.into_iter().enumerate() {
            follow(&mut self.broad[band], power, 0.6);
            // The start of a song is no measure for the rest of it.
            follow_peak(&mut self.fullest[band], self.broad[band], 40.0);
        }
        let bass = self.broad[0] / self.fullest[0].max(SILENCE);
        // Bass that is far below everything else is none, such as in a song that starts with a voice.
        let audible = self.broad[0] > self.broad.iter().sum::<f64>() * 0.03;
        let had_bass = self.has_bass;
        self.has_bass = audible && bass > if had_bass { BASS_GONE } else { BASS_BACK };
        let above: f64 = self.broad[2..].iter().sum();
        if self.has_bass {
            if !had_bass && self.without_bass >= BREAK {
                self.drop = Some(self.seconds());
            }
            self.without_bass = 0.0;
            self.building = false;
            self.rising.clear();
            return;
        }
        self.without_bass += SLICE;
        // The part with bass has to fade away first.
        if self.without_bass < 1.0 {
            return;
        }
        if self.rising.len() == RISE_OVER {
            self.rising.pop_front();
        }
        self.rising.push_back(above);
        let full = self.rising.len() == RISE_OVER;
        let rises = full && self.rising.front().is_some_and(|then| above > then * RISE);
        // It stays a build-up until the drop, unless it falls away again.
        let falls = full && self.rising.front().is_some_and(|then| above < then / RISE);
        self.building = rises || (self.building && !falls);
    }

    /// Loud music with many drums and bass is lively. A quiet or slow part is not.
    fn hear_energy(&mut self) {
        let drums = self.drummed.len() as f64 / DRUMS_OVER / BUSY;
        let level = (self.power / self.loudest.max(SILENCE)).sqrt();
        let bass = if self.has_bass { 1.0 } else { 0.0 };
        let energy = drums.min(1.0) * 0.5 + level.min(1.0) * 0.3 + bass * 0.2;
        follow(&mut self.energy, energy, 0.8);
    }

    fn part(&self) -> MusicPart {
        let bpm = self.grid.map_or(120.0, |grid| grid.bpm);
        let dropped = |at: f64| (self.seconds() - at) * bpm / 60.0 < DROP;
        // Until the beat is found, a few kicks are enough to go by.
        let beats = self.grid.is_some() || self.kicked.len() >= 4;
        if !self.has_bass && self.without_bass > 1.0 {
            if self.building {
                MusicPart::Build
            } else {
                MusicPart::Calm
            }
        } else if self.drop.is_some_and(dropped) && self.energy >= LIVELY {
            MusicPart::Drop
        } else if beats {
            MusicPart::Groove
        } else {
            MusicPart::Calm
        }
    }

    fn look_for_beat(&mut self) {
        let start = self.seconds() - self.recent.len() as f64 * SLICE;
        let Some((bpm, beats)) = beat_in(self.recent.make_contiguous()) else {
            self.lost += 1;
            self.doubt = None;
            if self.lost >= LOST {
                self.grid = None;
            }
            return;
        };
        self.lost = 0;
        // Close to now, a small mistake in the tempo makes no difference.
        let latest = |beat: f64| {
            let count = ((self.seconds() - start - beat) * bpm / 60.0).floor();
            start + beat + count * 60.0 / bpm
        };
        let beats: Vec<f64> = beats.into_iter().map(latest).collect();
        // When the music hits as hard between the beats, the kicks tell which are the beats.
        let kicks_on = |beat: &f64| {
            let grid = Grid { bpm, beat: *beat };
            let on = self.kicked.iter().filter(|at| grid.off(**at).abs() < 0.2);
            on.count()
        };
        // Of two that are the same, the first.
        let Some(first) = beats.iter().rev().copied().max_by_key(kicks_on) else {
            return;
        };
        let kicks = kicks_on(&first);
        let fits = |beat: &f64| kicks < 4 || kicks_on(beat) * 2 > kicks;
        let beats: Vec<f64> = beats.iter().copied().filter(fits).collect();
        let found = Grid { bpm, beat: first };
        let Some(grid) = &mut self.grid else {
            self.grid = self.sure(found, 2);
            return;
        };
        if (bpm / grid.bpm - 1.0).abs() < SAME_TEMPO {
            let off = |beat: &f64| grid.off(*beat);
            let closest = beats.iter().map(|beat| (off(beat), *beat));
            let closest = closest.min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
            let (off, beat) = closest.unwrap_or((0.5, first));
            if off.abs() < OFF_BEAT {
                // The beat is moved to where it is now, so that a new tempo does not turn around
                // a moment that is long gone.
                let expected = beat - off * 60.0 / grid.bpm;
                grid.beat = expected + off * 0.5 * 60.0 / grid.bpm;
                grid.bpm += (bpm - grid.bpm) * 0.5;
                if (grid.bpm - bpm).abs() < 0.02 {
                    grid.bpm = bpm;
                }
                self.doubt = None;
                return;
            }
        }
        let tempo = (bpm / grid.bpm).log2();
        let related = RELATED.iter().any(|by| (tempo - by.log2()).abs() < 0.03);
        let new_tempo = tempo.abs() > 0.03 && !related;
        let needed = match (related, new_tempo) {
            (true, _) => VERY_SURE,
            (_, true) => SURE_OF_TEMPO,
            _ => SURE,
        };
        if let Some(sure) = self.sure(found, needed) {
            self.grid = Some(sure);
            if new_tempo && self.seconds() - self.song_began > SHORTEST_SONG {
                self.begin_song();
            }
        }
    }

    /// The beat once it was found `needed` times in a row.
    fn sure(&mut self, found: Grid, needed: u32) -> Option<Grid> {
        let same = |doubt: &Doubt| {
            (doubt.grid.bpm / found.bpm - 1.0).abs() < SAME_TEMPO
                && doubt.grid.off(found.beat).abs() < OFF_BEAT
        };
        let seen = self.doubt.take().filter(same).map_or(0, |doubt| doubt.seen) + 1;
        if seen >= needed {
            return Some(found);
        }
        self.doubt = Some(Doubt { grid: found, seen });
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{bass, hat, kick, noise, snare};
    use std::f64::consts::TAU;

    const RATE: u32 = 11_025;

    /// Plays one kind of music, and tells what was heard at every tenth of a second.
    struct Band {
        ear: Ear,
        bpm: f64,
        /// Samples since the listening began.
        now: u32,
    }

    impl Band {
        fn new(bpm: f64) -> Self {
            let ear = Ear::new(RATE);
            Self { ear, bpm, now: 0 }
        }

        /// `sound` gets the seconds since this part began, the seconds since the last beat, the
        /// number of that beat and the number of the sample.
        fn play(&mut self, bars: u32, sound: impl Fn(f64, f64, u32, u32) -> f64) -> Vec<Music> {
            let beat = 60.0 / self.bpm;
            let samples = (f64::from(bars) * 4.0 * beat * f64::from(RATE)) as u32;
            let mut heard = Vec::new();
            for i in 0..samples {
                let t = f64::from(i) / f64::from(RATE);
                let number = (t / beat) as u32;
                let level = sound(t, t - f64::from(number) * beat, number, i);
                self.ear.listen([level as f32 * 0.5]);
                if i % (RATE / 10) == 0 {
                    heard.push(self.ear.music());
                }
            }
            self.now += samples;
            heard
        }

        fn full(&mut self, bars: u32) -> Vec<Music> {
            let half = 30.0 / self.bpm;
            self.play(bars, |_, t, number, i| {
                let off = if t >= half { t - half } else { t + half };
                let clap = if number % 2 == 1 { snare(t, i) } else { 0.0 };
                kick(t, i) + clap + hat(off, i) + bass(off, i)
            })
        }

        fn chords(&mut self, bars: u32) -> Vec<Music> {
            self.play(bars, |t, _, _, _| chord(t) * 0.3)
        }

        fn nothing(&mut self, bars: u32) -> Vec<Music> {
            self.play(bars, |_, _, _, _| 0.0)
        }
    }

    fn chord(t: f64) -> f64 {
        let notes = [330.0, 415.0, 494.0].map(|hz| (TAU * hz * t).sin());
        notes.iter().sum::<f64>() / 3.0
    }

    fn all(heard: &[Music], part: MusicPart) -> bool {
        heard.iter().all(|music| music.part == part)
    }

    #[test]
    fn the_beat_is_found_while_the_music_plays() {
        for bpm in [92.0, 126.0, 174.0] {
            let mut band = Band::new(bpm);
            band.full(16);
            let grid = band.ear.grid().unwrap();
            assert!((grid.bpm - bpm).abs() < 0.1, "{grid:?} for {bpm}");
            // The first beat was at 0 seconds.
            let off = grid.off(0.0) * 60.0 / bpm;
            assert!(off.abs() < 0.025, "{off} seconds off at {bpm}");
        }
    }

    #[test]
    fn every_kick_is_heard_once() {
        let mut band = Band::new(126.0);
        let before = band.full(4).last().unwrap().kicks;
        let after = band.full(8).last().unwrap().kicks;
        assert!((31..=33).contains(&(after - before)), "{before} {after}");
    }

    #[test]
    fn a_song_goes_from_a_break_through_a_build_up_to_the_drop() {
        let mut band = Band::new(126.0);
        let groove = band.full(16);
        assert!(all(&groove[40..], MusicPart::Groove));
        let calm = band.chords(8);
        assert!(all(&calm[30..], MusicPart::Calm));
        assert!(calm.last().unwrap().energy < 0.4);
        // The drums get faster and louder without any bass.
        let long = 6.0 * 4.0 * 60.0 / 126.0;
        let build = band.play(6, |t, _, _, i| {
            let roll = snare(t % (15.0 / 126.0), i);
            chord(t) * 0.3 + roll * (t / long) * 1.6
        });
        assert!(all(&build[70..], MusicPart::Build));
        let drop = band.full(8);
        // Within half a second, for four bars.
        assert!(all(&drop[5..70], MusicPart::Drop));
        assert_eq!(drop.last().unwrap().part, MusicPart::Groove);
        assert!(drop[60].energy > 0.7);
        // All of that was one song.
        assert_eq!(drop.last().unwrap().songs, 1);
    }

    #[test]
    fn calm_songs_never_drop() {
        let mut band = Band::new(80.0);
        let soft = |t: f64, beat: f64, number: u32, i: u32| {
            let low = if number.is_multiple_of(4) {
                bass(beat, i)
            } else {
                0.0
            };
            (chord(t) * 0.3 + low) * 0.4
        };
        band.play(8, soft);
        band.chords(4);
        let heard = band.play(8, soft);
        assert!(heard.iter().all(|music| music.part != MusicPart::Drop));
        assert!(heard[20..].iter().all(|music| music.energy < 0.5));
    }

    #[test]
    fn another_song_begins_after_a_pause_or_with_another_tempo() {
        let mut band = Band::new(126.0);
        assert!(all(&band.nothing(2), MusicPart::Quiet));
        assert_eq!(band.full(16).last().unwrap().songs, 1);
        let pause = band.nothing(2);
        assert!(all(&pause[20..], MusicPart::Quiet));
        assert_eq!(band.ear.grid(), None);
        assert_eq!(band.full(16).last().unwrap().songs, 2);
        band.bpm = 104.0;
        assert_eq!(band.full(16).last().unwrap().songs, 3);
        assert!((band.ear.grid().unwrap().bpm - 104.0).abs() < 0.1);
    }

    #[test]
    fn noise_is_no_music_with_a_beat() {
        let mut band = Band::new(120.0);
        let heard = band.play(12, |_, _, _, i| noise(i) * 0.01);
        assert_eq!(band.ear.grid(), None);
        assert!(heard.iter().all(|music| music.part != MusicPart::Drop));
    }
}
