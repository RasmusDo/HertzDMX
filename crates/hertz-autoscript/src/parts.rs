//! Finds the quiet and the loud parts of a song from how loud each of its bars is.

use std::ops::Range;

/// The average power of everything and of the bass alone in one bar. Full scale is 1.0.
pub type Power = [f32; 2];

/// Decibels that a bar is below the loud bars of the same song, for everything and for the bass.
pub type Below = [f64; 2];

/// More than this makes no difference any more. Bass that is this far down is gone.
const FARTHEST: Below = [24.0, 12.0];
/// Nothing can be heard below this many decibels.
const SILENCE: f64 = -60.0;
/// What a new part costs, in squared decibels summed over its bars. Higher gives fewer parts.
const NEW_PART: f64 = 40.0;
/// Music is built from groups of 4 and 8 bars, so other lengths need a stronger reason.
const ODD_FOURS: f64 = 10.0;
const ODD_BARS: f64 = 40.0;
/// A part that is over in a moment needs a very strong one.
pub const SHORT: usize = 4;
const TOO_SHORT: f64 = 80.0;
const LONGEST: usize = 128;

/// Compares every bar with the loud ones, or returns `None` when there is nothing to hear.
pub fn compare(bars: &[Power]) -> Option<Vec<Below>> {
    let decibels = |power: f32| 10.0 * f64::from(power).log10().max(SILENCE / 10.0);
    let loud = [0, 1].map(|i| {
        let mut all: Vec<f64> = bars.iter().map(|bar| decibels(bar[i])).collect();
        all.sort_by(f64::total_cmp);
        // Not the very loudest, because a single crash must not count.
        all.get(all.len() * 9 / 10).copied().unwrap_or(SILENCE)
    });
    let below = |bar: &Power| [0, 1].map(|i| (loud[i] - decibels(bar[i])).clamp(0.0, FARTHEST[i]));
    (loud[0] > SILENCE + 10.0).then(|| bars.iter().map(below).collect())
}

/// Cuts bars that follow each other into parts that sound the same throughout. Of all ways to cut
/// them, it finds the one with the lowest cost.
pub fn split(bars: &[Below]) -> Vec<Range<usize>> {
    // Sums up to every bar, of the values and of their squares.
    let mut sums = vec![[0.0; 3]];
    for [all, bass] in bars {
        let [a, b, squares] = sums[sums.len() - 1];
        sums.push([a + all, b + bass, squares + all * all + bass * bass]);
    }
    let differences = |from: usize, to: usize| {
        let [a, b, squares] = [0, 1, 2].map(|i| sums[to][i] - sums[from][i]);
        squares - (a * a + b * b) / (to - from) as f64
    };
    let odd = |from: usize, to: usize| match (to - from) % 8 {
        _ if to - from < SHORT => TOO_SHORT,
        // The music can begin before the first bar and end anywhere.
        _ if from == 0 || to == bars.len() => 0.0,
        0 => 0.0,
        4 => ODD_FOURS,
        _ => ODD_BARS,
    };
    // For every bar, the lowest cost up to there and where its last part starts.
    let mut best = vec![(0.0, 0)];
    for to in 1..=bars.len() {
        let ways = (to.saturating_sub(LONGEST)..to).map(|from| {
            let cost = best[from].0 + NEW_PART + differences(from, to) + odd(from, to);
            (cost, from)
        });
        best.extend(ways.min_by(|a, b| a.0.total_cmp(&b.0)));
    }
    let mut parts = Vec::new();
    let mut to = bars.len();
    while to > 0 {
        let from = best[to].1;
        parts.push(from..to);
        to = from;
    }
    parts.reverse();
    parts
}

/// How far a part is below the loud ones, with one number for the ear.
pub fn below(bars: &[Below]) -> f64 {
    bars.iter().flatten().sum::<f64>() / (bars.len().max(1) * 2) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bars with these decibels, that go up and down a little like in real music.
    fn bars(parts: &[(usize, f64, f64)]) -> Vec<Power> {
        let mut bars = Vec::new();
        for (count, all, bass) in parts {
            for _ in 0..*count {
                let wobble = [0.8, -0.5, 0.2, -0.9, 0.4][bars.len() % 5];
                bars.push([all + wobble, bass - wobble].map(|db| 10f64.powf(db / 10.0) as f32));
            }
        }
        bars
    }

    fn lengths(song: &[(usize, f64, f64)]) -> Vec<usize> {
        let parts = split(&compare(&bars(song)).unwrap());
        parts.into_iter().map(|part| part.len()).collect()
    }

    #[test]
    fn parts_change_where_the_music_does() {
        let song = [
            (16, -15.0, -16.0),
            (32, -9.0, -12.0),
            (16, -14.0, -40.0),
            (32, -8.0, -10.0),
            (9, -16.0, -17.0),
        ];
        assert_eq!(lengths(&song), [16, 32, 16, 32, 9]);
        // The bass alone can drop out.
        assert_eq!(
            lengths(&[(16, -9.0, -12.0), (8, -9.5, -40.0), (16, -9.0, -12.0)]),
            [16, 8, 16]
        );
    }

    #[test]
    fn a_steady_song_and_a_short_break_stay_whole() {
        assert_eq!(lengths(&[(60, -9.0, -12.0)]), [60]);
        assert_eq!(
            lengths(&[(31, -9.0, -12.0), (1, -13.0, -17.0), (32, -9.0, -12.0)]),
            [64]
        );
        assert_eq!(lengths(&[(1, -9.0, -12.0)]), [1]);
    }

    #[test]
    fn silence_has_no_parts() {
        assert_eq!(compare(&[[0.0; 2]; 20]), None);
        assert_eq!(compare(&[]), None);
        // Silence in the middle of a song is only quiet.
        assert_eq!(
            lengths(&[(16, -9.0, -12.0), (4, -99.0, -99.0), (16, -9.0, -12.0)]),
            [16, 4, 16]
        );
    }
}
