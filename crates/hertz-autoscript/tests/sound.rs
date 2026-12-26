//! Plays music to the lights on the real engine.

use hertz_autoscript::sound_rig;
use hertz_engine::{Command, LiveFixture, Place, Show, SoundLook};
use hertz_model::{Attribute, FixtureProfile, Music, MusicPart, OutsideBeat, Values, MAIN_MASTER};
use std::time::Duration;

const HEAD: &str = "generic/moving-head-rgbw";
const PAR: &str = "generic/dimmer-rgbw-strobe";
const NERVE: &str = "varytec/colors-nervestrobe-hp";
const LASER: &str = "shehds/3w-rgb-laser";
const BPM: f64 = 128.0;
const FRAME: u64 = 25;

fn builtin(id: &str) -> FixtureProfile {
    let mut library = hertz_fixtures::builtin().into_iter();
    library.find(|p| p.id == id).unwrap()
}

/// Someone who dances to a song that the test makes up, and looks at the lights.
struct Club {
    show: Show,
    now: u64,
    music: Music,
}

impl Club {
    /// The lights stand next to each other and get the numbers 1, 2, 3 and so on.
    fn new(lights: &[&str]) -> Self {
        let mut show = Show::default();
        show.set_rig_reader(Some(sound_rig));
        show.advance(Duration::ZERO);
        let music = Music {
            flashes: 8.0,
            ..Music::default()
        };
        let mut club = Self {
            show,
            now: 0,
            music,
        };
        for id in lights {
            club.send(Command::Patch {
                profile: Box::new(builtin(id)),
                mode: 0,
                name: String::new(),
                count: 1,
                place: Place {
                    universe: 1,
                    address: None,
                    gap: 0,
                    overflow: true,
                },
            });
        }
        let count = lights.len() as u32;
        let positions = (1..=count).map(|id| (id, id as f32, 0.0)).collect();
        club.send(Command::PlaceFixtures { positions });
        club
    }

    fn send(&mut self, command: Command) {
        self.show.apply(command).unwrap();
    }

    fn react(&mut self, on: bool) {
        self.send(Command::SetVisuals { on });
    }

    /// Plays a part of a song with this many drums in every beat, and returns every frame.
    fn play(&mut self, part: MusicPart, energy: f32, beats: u32, drums: u32) -> Vec<Vec<f32>> {
        self.music.part = part;
        self.music.energy = energy;
        self.music.level = energy;
        self.music.bass = energy;
        self.music.mid = 0.5;
        let length = (f64::from(beats) * 60_000.0 / BPM) as u64;
        let first = self.music;
        let from = self.now;
        let mut frames = Vec::new();
        while self.now < from + length {
            self.now += FRAME;
            let beat = |ms: u64| ms as f64 / 60_000.0 * BPM;
            let hits = (beat(self.now - from) * f64::from(drums)) as u32;
            self.music.kicks = first.kicks + hits;
            self.music.snares = first.snares + hits / 2;
            self.music.hats = first.hats + hits * 2;
            self.show.advance(Duration::from_millis(self.now));
            self.show.hear(Some(self.music));
            self.show.follow_tempo(Some(OutsideBeat {
                bpm: BPM as f32,
                bar: beat(self.now).rem_euclid(4.0),
            }));
            frames.push(self.lights().iter().map(bright).collect());
        }
        frames
    }

    fn lights(&self) -> Vec<LiveFixture> {
        self.show.render().fixtures
    }

    fn look(&self) -> SoundLook {
        self.show.render().visuals.unwrap().look
    }
}

fn bright(light: &LiveFixture) -> f32 {
    let of = |level: f32, colour: [f32; 3]| level * colour.into_iter().fold(0.0, f32::max);
    let zones = light.zones.iter().map(|z| of(z.intensity, z.colour));
    zones.fold(of(light.intensity, light.colour), f32::max)
}

fn track(frames: &[Vec<f32>], light: usize) -> Vec<f32> {
    frames.iter().map(|frame| frame[light - 1]).collect()
}

/// The largest step from one frame to the next.
fn jump(levels: &[f32]) -> f32 {
    let steps = levels.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

/// The most times that it lights up within any second.
fn flashes(levels: &[f32]) -> usize {
    let ups = levels.windows(2).map(|pair| pair[1] - pair[0] > 0.3);
    let ups: Vec<bool> = ups.collect();
    let second = 1000 / FRAME as usize;
    let count = |frames: &[bool]| frames.iter().filter(|up| **up).count();
    ups.windows(second).map(count).max().unwrap()
}

/// Two washes, a moving head, another wash and a strobe.
const RIG: &[&str] = &[PAR, PAR, HEAD, PAR, NERVE];

#[test]
fn calm_music_flows_and_a_drop_flashes() {
    let mut club = Club::new(RIG);
    club.react(true);
    club.play(MusicPart::Quiet, 0.0, 4, 0);
    let calm = club.play(MusicPart::Calm, 0.2, 16, 1);
    assert_eq!(club.look(), SoundLook::Waves);
    for light in 1..=5 {
        let levels = track(&calm, light);
        assert!(jump(&levels) < 0.1, "light {light} jumps in a calm part");
        assert!(levels.iter().all(|level| *level < 0.9));
    }
    let build = club.play(MusicPart::Build, 0.5, 16, 2);
    assert_eq!(club.look(), SoundLook::Rise);
    let (first, last) = (&build[..40], &build[build.len() - 40..]);
    let average = |frames: &[Vec<f32>]| {
        let levels = track(frames, 1);
        levels.iter().sum::<f32>() / levels.len() as f32
    };
    assert!(average(last) > average(first) + 0.2);
    let drop = club.play(MusicPart::Drop, 0.9, 16, 1);
    assert_eq!(club.look(), SoundLook::Burst);
    assert!(jump(&track(&drop, 1)) > 0.4);
    // The first bar flashes as fast as it may, in time with the beat.
    let strobe = track(&drop[..75], 5);
    assert!(flashes(&strobe) > 4, "{strobe:?}");
}

#[test]
fn drums_light_up_the_stage() {
    let mut club = Club::new(RIG);
    club.react(true);
    let mut looks = Vec::new();
    for _ in 0..6 {
        let groove = club.play(MusicPart::Groove, 0.8, 16, 1);
        looks.push(club.look());
        let levels = track(&groove, 1);
        let most = levels.iter().copied().fold(0.0, f32::max);
        let least = levels.iter().copied().fold(1.0, f32::min);
        assert!(most - least > 0.4, "{:?}", club.look());
    }
    // A long part does not look the same all the way.
    looks.sort_by_key(|look| *look as u8);
    looks.dedup();
    assert!(looks.len() >= 3, "{looks:?}");
}

#[test]
fn no_light_flashes_faster_than_allowed() {
    for (most, limit) in [(4.0, 4), (8.0, 8), (12.0, 12)] {
        let mut club = Club::new(RIG);
        club.music.flashes = most;
        club.react(true);
        // The drums are as fast as in the wildest solo.
        for part in [MusicPart::Groove, MusicPart::Build, MusicPart::Drop] {
            let frames = club.play(part, 1.0, 40, 8);
            for light in 1..=5 {
                let count = flashes(&track(&frames, light));
                // Pulses of the drums and of the strobe can meet in one light.
                assert!(
                    count <= limit,
                    "{count} flashes of light {light} in {part:?}"
                );
            }
        }
    }
}

#[test]
fn strobes_can_be_turned_off() {
    let mut club = Club::new(&[NERVE]);
    club.music.flashes = 0.0;
    club.react(true);
    club.play(MusicPart::Groove, 0.9, 16, 1);
    let drop = club.play(MusicPart::Drop, 1.0, 16, 1);
    let levels = track(&drop, 1);
    assert!(flashes(&levels) <= 3, "{}", flashes(&levels));
}

#[test]
fn lasers_are_left_alone() {
    let mut club = Club::new(&[PAR, LASER]);
    club.send(Command::SetLasers { on: true });
    let laser = |club: &Club| club.show.render().universes[&1][8..].to_vec();
    let before = laser(&club);
    club.react(true);
    club.play(MusicPart::Drop, 1.0, 8, 1);
    assert_eq!(laser(&club), before);
    assert_eq!(sound_rig(club.show.project()).lights.len(), 1);

    let mut club = Club::new(&[LASER]);
    let refused = club.show.apply(Command::SetVisuals { on: true });
    assert!(refused.is_err());
    assert!(!club.show.wants_music());
}

#[test]
fn they_share_the_stage_with_everything_else() {
    let mut club = Club::new(&[PAR]);
    let level = |club: &Club| bright(&club.lights()[0]);
    let values = Values::from([(Attribute::Dimmer, 1.0), (Attribute::Red, 1.0)]);
    club.send(Command::SetValues {
        fixtures: [1].into(),
        values,
        gesture: 0,
    });
    assert_eq!(level(&club), 1.0);
    // The programmer lets go, and without music the light is nearly dark.
    club.react(true);
    assert!(club.show.snapshot().visuals && club.show.wants_music());
    club.play(MusicPart::Quiet, 0.0, 8, 0);
    assert!(level(&club) < 0.1);
    club.send(Command::SetBlackout { on: true });
    club.play(MusicPart::Drop, 1.0, 8, 1);
    assert_eq!(level(&club), 0.0);
    club.send(Command::SetBlackout { on: false });
    // The emergency button works here too.
    club.send(Command::StopAll);
    club.play(MusicPart::Drop, 1.0, 8, 1);
    assert_eq!(level(&club), 0.0);
    assert!(!club.show.wants_music());
    assert!(club.show.render().visuals.is_none());
}

#[test]
fn a_new_song_comes_in_other_colours() {
    let mut club = Club::new(&[PAR, PAR]);
    club.react(true);
    club.play(MusicPart::Groove, 0.8, 8, 1);
    let colours = |club: &Club| club.show.render().visuals.unwrap().colours;
    let before = colours(&club);
    club.music.songs += 1;
    club.play(MusicPart::Groove, 0.8, 8, 1);
    assert_ne!(colours(&club), before);
}

#[test]
fn the_tempo_follows_the_music() {
    let mut club = Club::new(&[PAR]);
    club.play(MusicPart::Groove, 0.8, 8, 1);
    let beats = club.show.render().beats;
    let main = beats.iter().find(|beat| beat.master == MAIN_MASTER);
    assert_eq!(main.unwrap().bpm, BPM as f32);
}
