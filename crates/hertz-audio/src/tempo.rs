//! Finds the tempo of a song and where its bars begin, for music with a steady beat.

use crate::decode::Reader;
use crate::loudness::LowPass;
use crate::AudioError;
use serde::Serialize;
use std::f64::consts::TAU;
use std::iter::zip;
use std::ops::Range;
use std::path::Path;

const SLICES_PER_SECOND: u64 = 100;
/// The rest of a long mix may have another tempo, and its start is what the bars count from.
const LONGEST_SECONDS: u64 = 300;
/// Splits the sound into kick and bass, drums and voices, and everything bright.
const SPLITS_HZ: [f64; 3] = [150.0, 800.0, 4000.0];
const BANDS: usize = SPLITS_HZ.len() + 1;
/// Kicks mark the beat more often than hats do.
const WEIGHTS: [f64; BANDS] = [2.0, 1.0, 1.0, 1.0];
/// Twice the slowest is a little more than the fastest, so that every song has a tempo in between.
const SLOWEST: f64 = 70.0;
const FASTEST: f64 = 180.0;
/// The middle of what is common, and how many octaves away from it a tempo is half as likely.
const USUAL: f64 = 118.0;
const UNUSUAL: f64 = 0.8;
/// Beats, half beats and quarter beats. Real beats have all of them more often than chance does.
const PARTS: [f64; 3] = [1.0, 2.0, 4.0];
/// How much the beat has to stand out from the time between beats.
const CLEAR: f64 = 2.2;
/// Hits between the beats that are at least this strong could be the beats themselves.
const AS_HARD: f64 = 0.6;
const BEATS_PER_BAR: usize = 4;
/// How much more likely a bar begins with the first sound than elsewhere.
const START: f64 = 2.0;
/// Seconds.
const CUT_OFF: f64 = 0.05;
/// Places within a beat to look for the hits.
const PLACES: usize = 96;
/// The song is cut into this many pieces, and this many of them must have the beat. The others can
/// be an intro or a break.
const PIECES: usize = 6;
const STEADY: usize = 4;
/// Places to either side that belong to the same hit.
const REACH: usize = 3;

type Bands = [f64; BANDS];

/// A tempo and the first time that a bar begins. That can be just before the start of the file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Beat {
    pub bpm: f64,
    pub first_ms: f64,
}

impl Beat {
    /// Reads up to five minutes. Returns `None` when no steady beat can be heard.
    pub fn of(path: &Path) -> Result<Option<Self>, AudioError> {
        let slices = slices(path)?;
        Ok(find(&slices))
    }
}

/// The power in every band.
fn slices(path: &Path) -> Result<Vec<Bands>, AudioError> {
    let mut reader = Reader::open(path)?;
    let rate = u64::from(reader.rate());
    let mut filters = SPLITS_HZ.map(|hz| LowPass::new(hz.min(rate as f64 * 0.4), rate as f64));
    let mut slices = Vec::new();
    let (mut count, mut sums) = (0u64, [0.0; BANDS]);
    while let Some(frames) = reader.next() {
        for [left, right] in frames {
            let sample = f64::from(left + right) / 2.0;
            let mut below = 0.0;
            for (i, filter) in filters.iter_mut().enumerate() {
                let next = filter.next(sample);
                sums[i] += (next - below).powi(2);
                below = next;
            }
            sums[BANDS - 1] += (sample - below).powi(2);
            count += 1;
            if count * SLICES_PER_SECOND / rate != (count - 1) * SLICES_PER_SECOND / rate {
                slices.push(std::mem::take(&mut sums));
            }
        }
        if count >= LONGEST_SECONDS * rate {
            break;
        }
    }
    if count == 0 {
        return Err(AudioError::Empty);
    }
    Ok(slices)
}

fn find(slices: &[Bands]) -> Option<Beat> {
    let loud = loudness(slices)?;
    let hits = hits(&loud);
    let bpm = tempo(&hits)?;
    let first = first_bar(&loud, &beats(&hits, 60.0 / bpm)?, 60.0 / bpm);
    Some(Beat {
        bpm,
        first_ms: first * 1000.0,
    })
}

/// How loud every band sounds, compared with its own average. `None` for silence.
fn loudness(slices: &[Bands]) -> Option<Vec<Bands>> {
    let mut average = [0.0; BANDS];
    for slice in slices {
        for (sum, power) in average.iter_mut().zip(slice) {
            *sum += power / slices.len() as f64;
        }
    }
    let most = average.iter().copied().fold(0.0, f64::max);
    // A band with next to nothing in it is only noise.
    let average = average.map(|power| power.max(most * 1e-5));
    let ear = |slice: &Bands| {
        let mut slice = *slice;
        for (power, average) in slice.iter_mut().zip(average) {
            *power = (1.0 + 100.0 * *power / average).ln();
        }
        slice
    };
    (most > 0.0).then(|| slices.iter().map(ear).collect())
}

/// How much louder it gets around the start of every slice, as when a drum is hit.
fn hits(loud: &[Bands]) -> Vec<f64> {
    let at = |i: usize, band: usize| loud.get(i).map_or(0.0, |slice| slice[band]);
    let hit = |i: usize| -> f64 {
        let rise = |band| {
            let before = at(i.wrapping_sub(1), band) + at(i.wrapping_sub(2), band);
            (at(i, band) + at(i + 1, band) - before).max(0.0) * WEIGHTS[band]
        };
        (0..BANDS).map(rise).sum()
    };
    // The start and the end of the file are no hits.
    let inside = 2..loud.len().saturating_sub(2);
    (0..loud.len())
        .map(|i| if inside.contains(&i) { hit(i) } else { 0.0 })
        .collect()
}

/// How strongly something repeats `hz` times a second.
fn repeats(hits: &[f64], hz: f64) -> f64 {
    let (sin, cos) = (TAU * hz / SLICES_PER_SECOND as f64).sin_cos();
    let (mut x, mut y) = (1.0, 0.0);
    let mut sum = [0.0; 2];
    for hit in hits {
        sum = [sum[0] + hit * x, sum[1] + hit * y];
        (x, y) = (x * cos - y * sin, x * sin + y * cos);
    }
    sum[0].hypot(sum[1])
}

fn tempo(hits: &[f64]) -> Option<f64> {
    let average = hits.iter().sum::<f64>() / hits.len().max(1) as f64;
    let hits: Vec<f64> = hits.iter().map(|hit| hit - average).collect();
    let seconds = hits.len() as f64 / SLICES_PER_SECOND as f64;
    // A few beats are not enough to tell.
    if seconds < 5.0 {
        return None;
    }
    // Close enough together to see every peak.
    let step = 1.0 / (3.0 * seconds);
    let count = (FASTEST / 60.0 * PARTS[2] / step) as usize + 2;
    let strengths: Vec<f64> = (0..count)
        .map(|i| repeats(&hits, i as f64 * step))
        .collect();
    let strength = |hz: f64| {
        let place = hz / step;
        let i = place as usize;
        strengths[i] + (strengths[i + 1] - strengths[i]) * place.fract()
    };
    let likely = |bpm: f64| 0.5f64.powf(((bpm / USUAL).log2() / UNUSUAL).powi(2));
    let score = |bpm: f64| {
        let parts = PARTS.map(|part| strength(bpm / 60.0 * part));
        parts.iter().sum::<f64>() * likely(bpm)
    };
    let best = |tempos: &mut dyn Iterator<Item = (f64, f64)>| {
        tempos
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(bpm, _)| bpm)
    };
    let fine = step * 60.0 / PARTS[2];
    let count = ((FASTEST - SLOWEST) / fine) as usize;
    let rough = best(&mut (0..count).map(|i| {
        let bpm = SLOWEST + i as f64 * fine;
        (bpm, score(bpm))
    }))?;
    let exact = |bpm: f64| -> f64 {
        let parts = PARTS.map(|part| repeats(&hits, bpm / 60.0 * part));
        parts.iter().sum()
    };
    let exact = best(&mut (-20..=20).map(|i| {
        let bpm = rough + f64::from(i) * fine / 10.0;
        (bpm, exact(bpm))
    }))?;
    // Most music is made with a whole number. Over the whole length, the difference must stay too
    // small to hear.
    let whole = exact.round();
    let drift = (exact / whole - 1.0).abs() * seconds;
    Some(if drift < 0.03 {
        whole
    } else {
        (exact * 100.0).round() / 100.0
    })
}

/// How hard the music hits at every place within a beat. Hits are spread a little, so each place
/// counts together with those next to it. The average is 1.0.
struct Places([f64; PLACES]);

impl Places {
    /// `start` is the number of the first slice.
    fn new(hits: &[f64], start: usize, beat: f64) -> Self {
        let mut places = [0.0; PLACES];
        for (i, hit) in hits.iter().enumerate() {
            let beats = (start + i) as f64 / SLICES_PER_SECOND as f64 / beat;
            let place = beats.fract() * PLACES as f64;
            let share = place.fract();
            places[place as usize % PLACES] += hit * (1.0 - share);
            places[(place as usize + 1) % PLACES] += hit * share;
        }
        let average = places.iter().sum::<f64>() / PLACES as f64 * (2 * REACH + 1) as f64;
        Self(places.map(|hit| if average > 0.0 { hit / average } else { 0.0 }))
    }

    fn near(&self, place: usize) -> impl Iterator<Item = (f64, f64)> + '_ {
        let by = 0..=2 * REACH;
        by.map(move |by| {
            (
                self.0[(place + PLACES + by - REACH) % PLACES],
                by as f64 - REACH as f64,
            )
        })
    }

    fn around(&self, place: usize) -> f64 {
        self.near(place).map(|(hit, _)| hit).sum()
    }

    fn strongest(&self, range: Range<usize>) -> usize {
        let best = range.max_by(|a, b| self.around(*a).total_cmp(&self.around(*b)));
        best.unwrap_or(0)
    }

    /// The middle of the hits around a place, in beats.
    fn middle(&self, place: usize) -> f64 {
        let by = self.near(place).map(|(hit, by)| hit * by).sum::<f64>() / self.around(place);
        ((place as f64 + by) / PLACES as f64).rem_euclid(1.0)
    }
}

/// The first time in seconds that a beat can fall on. There are two when the music hits as hard
/// between the beats, and none when no place within the beat stands out.
fn beats(hits: &[f64], beat: f64) -> Option<Vec<f64>> {
    let places = Places::new(hits, 0, beat);
    let best = places.strongest(0..PLACES);
    let half = best + PLACES / 2;
    let between = places.strongest(half - REACH..half + REACH + 1);
    let both = places.around(between) > places.around(best) * AS_HARD;
    // Chance finds a beat in anything, but not the same one all the way through.
    let length = hits.len().div_ceil(PIECES);
    let steady = hits.chunks(length).enumerate().filter(|(i, piece)| {
        let places = Places::new(piece, i * length, beat);
        places.around(best) > CLEAR || (both && places.around(between) > CLEAR)
    });
    (steady.count() >= STEADY).then(|| {
        let found = [Some(best), both.then_some(between)];
        let found = found.into_iter().flatten();
        found.map(|place| places.middle(place) * beat).collect()
    })
}

/// The average of every whole bar.
fn averages(loud: &[Bands], first: f64, bar: f64) -> Vec<Bands> {
    let slice = |number: usize| {
        let start = first + number as f64 * bar;
        (start * SLICES_PER_SECOND as f64).round() as usize
    };
    let bars = (0..).map_while(|i| loud.get(slice(i)..slice(i + 1)));
    let average = |bar: &[Bands]| {
        let band = |band: usize| bar.iter().map(|slice| slice[band]).sum::<f64>();
        std::array::from_fn(|i| band(i) / bar.len() as f64)
    };
    bars.map(average).collect()
}

/// When the first bar begins. New parts and instruments nearly always come in with a bar, so it is
/// where the sound changes the most. Most songs also start with one.
fn first_bar(loud: &[Bands], beats: &[f64], beat: f64) -> f64 {
    let starts = beats
        .iter()
        .flat_map(|first| (0..BEATS_PER_BAR).map(move |i| first + i as f64 * beat));
    let bar = beat * BEATS_PER_BAR as f64;
    let changes = |first: f64| -> f64 {
        let bars = averages(loud, first, bar);
        let change = |(before, after): (f64, f64)| (after - before).powi(2);
        let pairs = bars.windows(2);
        pairs
            .flat_map(|pair| zip(pair[0], pair[1]))
            .map(change)
            .sum()
    };
    let mut slices = loud.iter();
    let sound = slices.position(|slice| slice.iter().any(|band| *band > 1.0));
    let sound = sound.unwrap_or(0) as f64 / SLICES_PER_SECOND as f64;
    let all: Vec<(f64, f64)> = starts
        .map(|first| {
            let bars = (sound - first) / bar;
            let starts_song = (bars - bars.round()).abs() * bar < CUT_OFF;
            let likely = if starts_song { START } else { 1.0 };
            (first, changes(first) * likely)
        })
        .collect();
    let best = all.into_iter().rev().max_by(|a, b| a.1.total_cmp(&b.1));
    let first = best.map_or(0.0, |(first, _)| first);
    // A bar that is just cut off by the start of the file still counts.
    if first > bar - CUT_OFF {
        first - bar
    } else {
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{data, wav};

    const RATE: u32 = 11_025;

    /// Noise that is the same every time.
    fn noise(i: u32) -> f64 {
        let mixed = i.wrapping_mul(2_654_435_761);
        let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(2_246_822_519);
        f64::from(mixed ^ (mixed >> 13)) / f64::from(u32::MAX) * 2.0 - 1.0
    }

    /// What one instrument does: its hits within a bar in quarters of a beat, and the parts of
    /// eight bars in which it plays.
    struct Drum(&'static [u32], &'static [u32], fn(f64, u32) -> f64);

    fn kick(t: f64, _: u32) -> f64 {
        (TAU * 55.0 * t).sin() * (-t * 18.0).exp()
    }
    fn snare(t: f64, i: u32) -> f64 {
        noise(i) * (-t * 25.0).exp() * 0.5
    }
    fn hat(t: f64, i: u32) -> f64 {
        (noise(i) - noise(i.wrapping_sub(1))) * (-t * 60.0).exp() * 0.2
    }
    fn bass(t: f64, _: u32) -> f64 {
        (TAU * 80.0 * t).sin() * (-t * 6.0).exp() * 0.4
    }

    const HOUSE: &[Drum] = &[
        Drum(&[0, 4, 8, 12], &[0, 1, 3], kick),
        Drum(&[4, 12], &[1, 3], snare),
        Drum(&[2, 6, 10, 14], &[1, 2, 3], hat),
        Drum(&[2, 3, 6, 7, 10, 11, 14, 15], &[2, 3], bass),
    ];
    /// The kick is not on every beat.
    const BREAKS: &[Drum] = &[
        Drum(&[0, 10], &[0, 1, 3], kick),
        Drum(&[4, 12], &[0, 1, 3], snare),
        Drum(&[0, 2, 4, 6, 8, 10, 12, 14], &[1, 2, 3], hat),
        Drum(&[0, 6, 8], &[1, 3], bass),
    ];

    fn beat_of(seconds: u32, sound: impl Fn(u32) -> f64) -> Option<Beat> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("song");
        let frames = (0..seconds * RATE).map(|i| [sound(i) as f32 * 0.7; 2]);
        wav(&path, RATE, frames);
        Beat::of(&path).unwrap()
    }

    /// 32 bars that begin after some seconds of silence.
    fn song(drums: &[Drum], bpm: f64, first: f64) -> Option<Beat> {
        let quarter = 15.0 / bpm;
        beat_of((first + quarter * 512.0) as u32, |i| {
            let t = f64::from(i) / f64::from(RATE) - first;
            if t < 0.0 {
                return 0.0;
            }
            let now = (t / quarter) as u32;
            let sounds = drums.iter().map(|Drum(hits, parts, sound)| {
                // The last hit that this instrument made.
                let last = (0..16)
                    .filter_map(|back| now.checked_sub(back))
                    .find(|at| hits.contains(&(at % 16)) && parts.contains(&(at / 128)));
                last.map_or(0.0, |at| sound(t - f64::from(at) * quarter, i))
            });
            sounds.sum()
        })
    }

    #[test]
    fn tempo_and_first_bar_are_found() {
        for (drums, bpm, first) in [
            (HOUSE, 128.0, 0.0),
            (HOUSE, 124.0, 0.37),
            (BREAKS, 90.0, 0.8),
            (BREAKS, 174.0, 0.2),
            // Old records are not on a whole number.
            (HOUSE, 117.42, 0.5),
        ] {
            let beat = song(drums, bpm, first).unwrap();
            assert!((beat.bpm - bpm).abs() < 0.03, "{beat:?} for {bpm}");
            let late = beat.first_ms / 1000.0 - first;
            let late = late - (late / (240.0 / bpm)).round() * 240.0 / bpm;
            assert!(late.abs() < 0.025, "{beat:?} for {bpm} from {first}");
        }
    }

    #[test]
    fn music_without_a_beat_has_no_tempo() {
        assert_eq!(beat_of(20, |_| 0.0), None);
        assert_eq!(beat_of(20, noise), None);
        let chords = |i: u32| (TAU * 220.0 * f64::from(i) / f64::from(RATE)).sin();
        assert_eq!(beat_of(20, chords), None);
        // Drops that fall whenever they like.
        let drops: Vec<u32> = (0..60)
            .map(|i| ((noise(i + 7) + 1.0) * 220_000.0) as u32)
            .collect();
        assert_eq!(
            beat_of(40, |i| drops
                .iter()
                .filter(|at| **at <= i)
                .map(|at| snare(f64::from(i - at) / f64::from(RATE), i))
                .sum()),
            None
        );
        // Too short to tell.
        assert_eq!(Beat::of(&data("sweep.mp3")).unwrap(), None);
    }
}
