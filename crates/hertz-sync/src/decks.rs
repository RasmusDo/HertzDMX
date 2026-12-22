//! What every deck is doing, and which one the lights follow. Works on given times only, so tests
//! need no network.

use crate::packet::{Packet, Status, TrackId};
use crate::{DeckStatus, DeckTrack, SyncSettings};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Devices say hello every two seconds, so this is three missed ones.
const GONE: Duration = Duration::from_secs(7);
/// Status comes several times a second. An older one says nothing about now.
const STATUS_AGE: Duration = Duration::from_millis(1500);
/// A deck has stopped when this many beats did not come.
const MISSED_BEATS: f64 = 2.5;
/// Mixers send beats too, but only as a metronome that nobody hears.
const DECKS: std::ops::RangeInclusive<u8> = 1..=6;
/// Beats arrive up to 30 ms early or late, so each one only corrects a part of the difference.
const SMOOTHING: f64 = 0.25;
/// Further off than this, in beats, the DJ jumped to another place.
const JUMP: f64 = 0.15;

/// The beat of one deck, with the shaky timing of the network taken out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatClock {
    /// When the last beat was.
    at: Instant,
    /// 1 to 4.
    beat: u8,
    pub bpm: f32,
    /// When its message came.
    arrived: Instant,
    /// Beats since the last jump.
    count: u32,
}

/// Seconds from `b` to `a`, which may be negative.
fn seconds(a: Instant, b: Instant) -> f64 {
    let earlier = b.saturating_duration_since(a).as_secs_f64();
    a.saturating_duration_since(b).as_secs_f64() - earlier
}

impl BeatClock {
    fn new(at: Instant, beat: u8, bpm: f32) -> Self {
        Self {
            at,
            beat,
            bpm,
            arrived: at,
            count: 1,
        }
    }

    fn beats_since(&self, moment: Instant, now: Instant) -> f64 {
        seconds(now, moment) * f64::from(self.bpm) / 60.0
    }

    fn hear(&mut self, at: Instant, beat: u8, bpm: f32) {
        // A computer with both cable and Wi-Fi gets every message twice.
        if beat == self.beat && self.beats_since(self.arrived, at) < 0.5 {
            return;
        }
        let new = Self::new(at, beat, bpm);
        let passed = new.beats_since(self.at, at);
        let off = passed - passed.round();
        if passed.round() < 1.0 || off.abs() > JUMP {
            *self = new;
            return;
        }
        // The first few count equally, so that it settles quickly.
        let part = (1.0 / f64::from(self.count + 1)).max(SMOOTHING);
        let late = off * (1.0 - part) * 60.0 / f64::from(bpm);
        let shift = Duration::from_secs_f64(late.abs());
        let exact = if late > 0.0 {
            at.checked_sub(shift)
        } else {
            at.checked_add(shift)
        };
        *self = Self {
            at: exact.unwrap_or(at),
            count: self.count.saturating_add(1),
            ..new
        };
    }

    fn is_running(&self, now: Instant) -> bool {
        self.beats_since(self.arrived, now) < MISSED_BEATS
    }

    /// How far into the bar it is, from 0.0 up to 4.0. Empty when the beats have stopped.
    pub fn bar(&self, now: Instant, delay_ms: f64) -> Option<f64> {
        let delay = delay_ms / 1000.0 * f64::from(self.bpm) / 60.0;
        let beats = f64::from(self.beat - 1) + self.beats_since(self.at, now) - delay;
        self.is_running(now).then(|| beats.rem_euclid(4.0))
    }
}

#[derive(Debug)]
struct Deck {
    name: String,
    hello: Instant,
    beat: Option<BeatClock>,
    status: Option<(Instant, Status)>,
    /// When it came, the position and the length of the track.
    position: Option<(Instant, u32, u32)>,
}

impl Deck {
    fn status(&self, now: Instant) -> Option<Status> {
        let (at, status) = self.status?;
        (now.saturating_duration_since(at) < STATUS_AGE).then_some(status)
    }

    /// The beat, while it is certain that the deck plays.
    fn playing(&self, now: Instant) -> Option<BeatClock> {
        let stopped = self.status(now).is_some_and(|status| !status.playing);
        self.beat.filter(|beat| beat.is_running(now) && !stopped)
    }
}

#[derive(Debug, Default)]
pub struct Decks {
    decks: BTreeMap<u8, Deck>,
    followed: Option<u8>,
}

impl Decks {
    pub fn receive(&mut self, packet: Packet, now: Instant) {
        match packet {
            Packet::Hello { number, name } if DECKS.contains(&number) => {
                let deck = self.decks.entry(number).or_insert_with(|| Deck {
                    name: String::new(),
                    hello: now,
                    beat: None,
                    status: None,
                    position: None,
                });
                deck.name = name;
                deck.hello = now;
            }
            Packet::Beat { deck, bpm, beat } => {
                if let Some(deck) = self.decks.get_mut(&deck) {
                    match &mut deck.beat {
                        Some(clock) => clock.hear(now, beat, bpm),
                        None => deck.beat = Some(BeatClock::new(now, beat, bpm)),
                    }
                }
            }
            Packet::Position {
                deck,
                ms,
                length_ms,
            } => {
                if let Some(deck) = self.decks.get_mut(&deck) {
                    deck.position = Some((now, ms, length_ms));
                }
            }
            Packet::Status { deck, status } => {
                if let Some(deck) = self.decks.get_mut(&deck) {
                    deck.status = Some((now, status));
                }
            }
            Packet::Hello { .. } | Packet::NumberTaken { .. } => {}
        }
    }

    /// Forgets decks that are gone and returns the beat to follow.
    pub fn follow(&mut self, settings: &SyncSettings, now: Instant) -> Option<BeatClock> {
        self.decks
            .retain(|_, deck| now.saturating_duration_since(deck.hello) < GONE);
        let playing = self.decks.iter().filter(|(number, deck)| {
            settings.deck.is_none_or(|wanted| wanted == **number) && deck.playing(now).is_some()
        });
        // The master deck sets the tempo of the mix. Without one, stay with the same deck as long
        // as possible.
        let best = playing.max_by_key(|(number, deck)| {
            let status = deck.status(now);
            (
                status.is_some_and(|s| s.master),
                status.is_some_and(|s| s.on_air),
                self.followed == Some(**number),
                std::cmp::Reverse(**number),
            )
        });
        let (number, deck) = best?;
        let beat = deck.playing(now);
        self.followed = Some(*number);
        beat
    }

    /// The deck that was followed last. It may have stopped since.
    pub fn followed(&self) -> Option<u8> {
        self.followed
    }

    /// What the first deck is called, which is the name of the whole unit on an all-in-one.
    pub fn name(&self) -> Option<&str> {
        self.decks.values().next().map(|deck| deck.name.as_str())
    }

    /// The tracks that the decks report now.
    pub fn tracks(&self, now: Instant) -> impl Iterator<Item = (u8, Option<TrackId>)> + '_ {
        let decks = self.decks.iter();
        decks.filter_map(move |(number, deck)| Some((*number, deck.status(now)?.track)))
    }

    pub fn has_beat(&self, now: Instant) -> bool {
        self.decks.values().any(|deck| deck.playing(now).is_some())
    }

    pub fn has_status(&self, now: Instant) -> bool {
        self.decks.values().any(|deck| deck.status(now).is_some())
    }

    pub fn live(&self, now: Instant) -> Vec<DeckStatus> {
        let decks = self.decks.iter().map(|(number, deck)| {
            let status = deck.status(now);
            let beat = deck.playing(now);
            let position = deck.position;
            let position = position.filter(|p| now.saturating_duration_since(p.0) < STATUS_AGE);
            let playing = status.map_or(beat.is_some(), |s| s.playing);
            let speed = status.filter(|s| s.playing).map_or(0.0, |s| s.pitch);
            let track = status.and_then(|s| s.track).map(|track| DeckTrack {
                id: track.id,
                ..DeckTrack::default()
            });
            DeckStatus {
                number: *number,
                name: deck.name.clone(),
                playing,
                master: status.is_some_and(|s| s.master),
                on_air: status.map(|s| s.on_air),
                bpm: beat.map(|b| b.bpm).or(status.and_then(|s| s.bpm)),
                beat: beat.and_then(|b| b.bar(now, 0.0)).map(|bar| bar as u8 + 1),
                speed,
                track,
                // It has moved on since the message.
                position_ms: position.map(|(at, ms, length)| {
                    let passed = now.saturating_duration_since(at).as_secs_f32() * 1000.0;
                    ms.saturating_add((passed * speed) as u32).min(length)
                }),
                length_ms: position.map(|p| p.2),
            }
        });
        decks.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Two decks that said hello at `start`.
    fn decks(start: Instant) -> Decks {
        let mut decks = Decks::default();
        hello(&mut decks, start);
        decks
    }

    fn hello(decks: &mut Decks, now: Instant) {
        for number in [1, 2, 33] {
            let name = "XDJ-AZ".into();
            decks.receive(Packet::Hello { number, name }, now);
        }
    }

    fn beat(deck: u8, bpm: f32, beat: u8) -> Packet {
        Packet::Beat { deck, bpm, beat }
    }

    fn status(deck: u8, playing: bool, master: bool) -> Packet {
        let status = Status {
            playing,
            master,
            on_air: true,
            bpm: Some(120.0),
            pitch: 1.0,
            track: None,
        };
        Packet::Status { deck, status }
    }

    const AUTO: SyncSettings = SyncSettings {
        on: true,
        deck: None,
        light_delay_ms: 0.0,
    };

    #[test]
    fn shaky_beats_become_a_steady_clock() {
        let start = Instant::now();
        let mut decks = decks(start);
        // At 120 BPM, a beat comes every 500 ms. These come up to 30 ms early or late.
        let shake = [
            0, 25, -30, 12, -8, 30, -22, 5, -15, 28, -30, 18, 3, -12, 30, -30,
        ];
        for (i, shake) in shake.into_iter().enumerate() {
            let at = start + ms((1000 + 500 * i as i64 + shake) as u64);
            hello(&mut decks, at);
            decks.receive(beat(1, 120.0, i as u8 % 4 + 1), at);
            let clock = decks.follow(&AUTO, at).unwrap();
            let bar = clock.bar(start + ms(1000 + 500 * i as u64 + 100), 0.0);
            let exact = (i % 4) as f64 + 0.2;
            let off_ms = (bar.unwrap() - exact) * 500.0;
            assert!(i < 3 || off_ms.abs() < 15.0, "beat {i} is {off_ms} ms off");
        }
    }

    #[test]
    fn a_jump_in_the_track_moves_the_beat_at_once() {
        let start = Instant::now();
        let mut decks = decks(start);
        for i in 0..8 {
            decks.receive(beat(1, 120.0, i % 4 + 1), start + ms(500 * u64::from(i)));
        }
        let at = start + ms(3700);
        decks.receive(beat(1, 120.0, 1), at);
        let clock = decks.follow(&AUTO, at).unwrap();
        assert_eq!(clock.bar(at, 0.0), Some(0.0));
        // Lights that should come 250 ms later are half a beat behind.
        assert_eq!(clock.bar(at + ms(500), 250.0), Some(0.5));
    }

    #[test]
    fn the_same_beat_over_two_networks_counts_once() {
        let start = Instant::now();
        let mut decks = decks(start);
        decks.receive(beat(1, 120.0, 1), start);
        decks.receive(beat(1, 120.0, 1), start + ms(20));
        let clock = decks.follow(&AUTO, start + ms(20)).unwrap();
        assert_eq!(clock.bar(start + ms(250), 0.0), Some(0.5));
    }

    #[test]
    fn follows_the_master_deck() {
        let start = Instant::now();
        let mut decks = decks(start);
        decks.receive(beat(1, 120.0, 1), start);
        decks.receive(beat(2, 128.0, 1), start);
        // Without any status, it stays with the first one.
        assert_eq!(decks.follow(&AUTO, start).unwrap().bpm, 120.0);
        decks.receive(status(1, true, false), start);
        decks.receive(status(2, true, true), start);
        assert_eq!(decks.follow(&AUTO, start).unwrap().bpm, 128.0);
        assert_eq!(decks.followed(), Some(2));
        let first = SyncSettings {
            deck: Some(1),
            ..AUTO
        };
        assert_eq!(decks.follow(&first, start).unwrap().bpm, 120.0);
        // A paused deck is not followed, even though its last beat was just now.
        decks.receive(status(2, false, true), start);
        assert_eq!(decks.follow(&AUTO, start).unwrap().bpm, 120.0);
    }

    #[test]
    fn a_deck_without_status_has_stopped_when_its_beats_stop() {
        let start = Instant::now();
        let mut decks = decks(start);
        decks.receive(beat(1, 120.0, 1), start);
        decks.receive(beat(33, 90.0, 1), start);
        decks.receive(beat(2, 128.0, 1), start + ms(1000));
        assert_eq!(decks.follow(&AUTO, start + ms(1000)).unwrap().bpm, 120.0);
        assert_eq!(decks.follow(&AUTO, start + ms(1300)).unwrap().bpm, 128.0);
        assert!(decks.follow(&AUTO, start + ms(3000)).is_none());
        assert_eq!(decks.live(start + ms(3000)).len(), 2);
        assert!(decks.follow(&AUTO, start + ms(8000)).is_none());
        assert_eq!(decks.live(start + ms(8000)), []);
    }
}
