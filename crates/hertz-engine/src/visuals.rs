//! Lights that react to the music in the room. Every part of a song gets an effect that suits it:
//! slow waves while it is calm, pulses and chases with the drums, and strobes when it drops.

use crate::effects::lerp;
use crate::layers::{Frame, Layer, Rgb};
use hertz_model::{Attribute, FixtureId, Music, MusicPart, Project, Values};
use serde::Serialize;
use std::f32::consts::{PI, TAU};

/// What a light does in the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Wash,
    Mover,
    Strobe,
    /// A lamp that takes a moment to go dark.
    Blinder,
    Blacklight,
}

/// A light that can take part, with everything that is needed to use it.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundLight {
    pub id: FixtureId,
    pub role: Role,
    /// Turns the light on at full, with an open shutter and nothing left of the look before.
    pub on: Values,
    /// From -1.0 at one end of the stage to 1.0 at the other.
    pub across: f32,
    /// The parts that can take turns within the light. Empty when there are not several.
    pub zones: Vec<FixtureId>,
    /// Parts for white light alone in a light that also has colours.
    pub whites: Vec<(FixtureId, Values)>,
    /// Pan and tilt towards the audience, and how far it may turn from there to each side. Parts of
    /// the range, for lights that move.
    pub aim: [f32; 2],
    pub swing: [f32; 2],
    /// The channel with ready-made colours and what they are, for lights that cannot mix them.
    pub wheel: Option<(Attribute, Vec<(f32, Rgb)>)>,
}

/// The lights from one end of the stage to the other, and sets of colours that go together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundRig {
    pub lights: Vec<SoundLight>,
    pub schemes: Vec<Vec<Rgb>>,
}

/// Finds out what the lights of a show can do.
pub type ReadRig = fn(&Project) -> SoundRig;

/// The effect that plays now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundLook {
    /// Barely lit until there is music.
    #[default]
    Rest,
    /// Light that flows slowly over the stage and swells with the voices.
    Waves,
    /// Everything on the kick.
    Pulse,
    /// Every other light on every other kick.
    Sides,
    /// Light that runs over the stage.
    Run,
    /// Light that grows from the middle with the bass.
    Meter,
    /// Gets brighter, faster and whiter.
    Rise,
    /// Strobes, fast movement and other colours on every beat.
    Burst,
}

/// What the lights do with the music now, for the interface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveVisuals {
    pub look: SoundLook,
    /// The colours in use.
    pub colours: [Rgb; 2],
}

/// Fades in and out over this time when it is switched on and off, in milliseconds.
const FADE_MS: f64 = 500.0;
/// The time between two colour schemes.
const SCHEME_MS: f32 = 1500.0;
/// Calm looks and build-ups flow in over this time. All others hit at once.
const LOOK_MS: f32 = 1200.0;
/// No light pulses more often than this many times a second, however fast the drums are.
const MOST_PULSES: f64 = 3.0;
/// The most flashes in a second that can be asked for, as in Autoscript.
const MOST_FLASHES: f32 = 15.0;
/// How long a strobe stays on, as a part of the time between two flashes.
const LIT: f64 = 0.4;
/// A look stays for this many beats, unless another part of the song begins.
const LOOK_BEATS: f64 = 16.0;
/// A build-up reaches its end after this many beats, and waits there for the drop.
const RISE_BEATS: f64 = 16.0;
/// A drop begins with this many beats of strobe, and has one more at the end of every bar.
const STROBE_BEATS: f64 = 4.0;
/// Below this energy, the music is too calm for flashes.
const LIVELY: f32 = 0.5;
const WHITE: Rgb = [1.0; 3];

/// Comes on with a drum and dies away.
#[derive(Debug, Clone, Default)]
struct Pulse {
    heard: u32,
    /// How many of the hits lit up.
    count: u32,
    level: f32,
    /// Milliseconds since the last one.
    since: f64,
}

impl Pulse {
    fn advance(&mut self, heard: u32, ms: f64, dies_ms: f64) {
        self.since += ms;
        self.level *= (-ms / dies_ms).exp() as f32;
        let hit = heard != self.heard;
        self.heard = heard;
        if hit && self.since >= 1000.0 / MOST_PULSES {
            self.level = 1.0;
            self.since = 0.0;
            self.count = self.count.wrapping_add(1);
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Strobe {
    /// Which flash of the beat it was last.
    flash: i64,
    since: f64,
    lit_ms: f64,
}

impl Strobe {
    /// Flashes in time with the music, as often as `most` times a second allows.
    fn advance(&mut self, beat: f64, bpm: f64, most: f32, ms: f64) {
        self.since += ms;
        self.lit_ms -= ms;
        let most = f64::from(most.clamp(0.0, MOST_FLASHES));
        let per_beat = [8.0, 6.0, 4.0, 3.0, 2.0, 1.0];
        let fits = |parts: &&f64| bpm / 60.0 * **parts <= most;
        let Some(parts) = per_beat.iter().find(fits) else {
            return;
        };
        let flash = (beat * parts).floor() as i64;
        // The beat can run faster for a moment to catch up, and the flashes must not.
        if flash != self.flash && self.since >= 1000.0 / most {
            self.flash = flash;
            self.since = 0.0;
            self.lit_ms = 60_000.0 / bpm / parts * LIT;
        }
    }

    fn level(&self) -> f32 {
        f32::from(self.lit_ms > 0.0)
    }
}

#[derive(Debug, Default)]
pub struct Visuals {
    on: bool,
    /// The place among the scenes. The higher number goes on top.
    pub started: u64,
    /// From 0.0 to 1.0 while it fades in or out.
    level: f32,
    rig: SoundRig,
    music: Music,
    /// Without the jumps of the single sounds.
    energy: f32,
    mid: f32,
    kick: Pulse,
    snare: Pulse,
    hat: Pulse,
    strobe: Strobe,
    beat: f64,
    look: SoundLook,
    look_before: SoundLook,
    /// How far the change to the look is.
    look_mix: f32,
    /// The beat on which the part of the song and the look began.
    part_from: f64,
    look_from: f64,
    /// Counts the looks, so that the same one does not come again and again.
    looks: usize,
    /// How far the moving lights are along their path, in rounds, and how far they go.
    turn: f32,
    reach: f32,
    scheme: usize,
    scheme_before: usize,
    /// How far the change to the new scheme is.
    scheme_mix: f32,
}

impl Visuals {
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// True while there is anything to see.
    pub fn shows(&self) -> bool {
        self.on || self.level > 0.0
    }

    pub fn start(&mut self, rig: SoundRig, started: u64) {
        self.rig = rig;
        self.started = started;
        if !self.shows() {
            self.look = SoundLook::Rest;
            self.look_mix = 1.0;
            self.scheme_mix = 1.0;
        }
        self.on = true;
    }

    pub fn stop(&mut self) {
        self.on = false;
    }

    /// After a change of the lights.
    pub fn set_rig(&mut self, rig: SoundRig) {
        self.rig = rig;
    }

    /// Without a fade, for when the lights fade over in another way.
    pub fn show_in_full(&mut self) {
        self.level = 1.0;
    }

    pub fn live(&self, palette: Option<&[Rgb]>) -> Option<LiveVisuals> {
        self.on.then(|| LiveVisuals {
            look: self.look,
            colours: [self.colour(0, palette), self.colour(1, palette)],
        })
    }

    /// Moves on by `ms`. `beat` is the position of the main tempo.
    pub fn advance(&mut self, music: Music, beat: f64, bpm: f64, ms: f64) {
        let fade = (ms / FADE_MS) as f32;
        let to = if self.on { fade } else { -fade };
        self.level = (self.level + to).clamp(0.0, 1.0);
        if !self.shows() {
            return;
        }
        let smooth =
            |old: f32, new: f32, over_ms: f32| new + (old - new) * (-(ms as f32) / over_ms).exp();
        self.energy = smooth(self.energy, music.energy, 400.0);
        self.mid = smooth(self.mid, music.mid, 700.0);
        let beat_ms = 60_000.0 / bpm.max(1.0);
        self.kick.advance(music.kicks, ms, beat_ms * 0.35);
        self.snare.advance(music.snares, ms, beat_ms * 0.3);
        self.hat.advance(music.hats, ms, 90.0);
        self.strobe.advance(beat, bpm, music.flashes, ms);

        // A new song comes in other colours.
        if music.songs != self.music.songs && !self.rig.schemes.is_empty() {
            self.scheme_before = self.scheme;
            self.scheme = (self.scheme + 1) % self.rig.schemes.len();
            self.scheme_mix = 0.0;
        }
        self.look_mix = (self.look_mix + ms as f32 / LOOK_MS).min(1.0);
        self.scheme_mix = (self.scheme_mix + ms as f32 / SCHEME_MS).min(1.0);

        let new_part = music.part != self.music.part;
        let beats = (beat - self.beat).max(0.0);
        self.music = music;
        self.beat = beat;
        if new_part {
            self.part_from = beat;
        }
        // Looks change on the beat. A part that begins does not wait for more than that.
        let on_the_bar = (beat / 4.0).floor() > ((beat - beats) / 4.0).floor();
        if new_part || (on_the_bar && beat - self.look_from >= LOOK_BEATS - 1.0) {
            self.choose_look();
        }

        let (rounds, reach) = match music.part {
            MusicPart::Quiet => (0.0, 0.15),
            MusicPart::Calm => (1.0 / 32.0, 0.35),
            MusicPart::Groove => (1.0 / 16.0, 0.5 + 0.4 * self.energy),
            MusicPart::Build => (1.0 / 12.0, 0.4),
            MusicPart::Drop => (1.0 / 8.0, 1.0),
        };
        self.turn = (self.turn + beats as f32 * rounds).fract();
        self.reach = smooth(self.reach, reach, 1500.0);
    }

    /// Finds an effect for what is heard now.
    fn choose_look(&mut self) {
        use SoundLook::*;
        self.look_from = self.beat;
        let Music { bass, high, .. } = self.music;
        // The energy of a part that has just begun is not smooth yet.
        let energy = self.music.energy.max(self.energy);
        let suited: &[SoundLook] = match self.music.part {
            MusicPart::Quiet => &[Rest],
            MusicPart::Calm => &[Waves],
            MusicPart::Build => &[Rise],
            MusicPart::Drop => &[Burst],
            MusicPart::Groove if energy < LIVELY => &[Waves, Meter],
            // Much bass and few hats ask for something heavy, and the other way around for speed.
            MusicPart::Groove if energy < 0.7 && high > bass => &[Run, Pulse, Meter],
            MusicPart::Groove if energy < 0.7 => &[Pulse, Meter, Run],
            MusicPart::Groove => &[Sides, Run, Pulse, Meter],
        };
        self.looks += 1;
        let next = suited[self.looks % suited.len()];
        let other = suited[(self.looks + 1) % suited.len()];
        let look = if next == self.look { other } else { next };
        if look != self.look {
            self.look_before = self.look;
            self.look = look;
            let flows = matches!(look, Rest | Waves | Rise);
            self.look_mix = if flows { 0.0 } else { 1.0 };
        }
    }

    /// The colour of the lights with this number, before the look changes it.
    fn colour(&self, number: usize, palette: Option<&[Rgb]>) -> Rgb {
        let pick = |colours: &[Rgb]| match colours.len() {
            0 => WHITE,
            count => colours[number % count],
        };
        if let Some(palette) = palette {
            return pick(palette);
        }
        let of = |scheme: usize| pick(self.rig.schemes.get(scheme).map_or(&[], |s| s));
        mix(of(self.scheme_before), of(self.scheme), self.scheme_mix)
    }

    /// The colour of a light, which moves on to its neighbours over time.
    fn colour_of(&self, place: usize, palette: Option<&[Rgb]>) -> Rgb {
        let of = |look| self.colour_in(look, place, palette);
        mix(of(self.look_before), of(self.look), self.look_mix)
    }

    fn colour_in(&self, look: SoundLook, place: usize, palette: Option<&[Rgb]>) -> Rgb {
        // How many beats a colour stays, and which part of that it takes to change.
        let (stays, changes) = match look {
            SoundLook::Rest | SoundLook::Waves => (16.0, 1.0),
            SoundLook::Burst => (1.0, 0.0),
            SoundLook::Rise => (4.0, 0.5),
            _ => (8.0, 0.1),
        };
        let at = self.beat / stays;
        let step = at.floor().rem_euclid(1000.0) as usize;
        let late = (at.fract().rem_euclid(1.0) as f32 - (1.0 - changes)).max(0.0);
        let next = if changes > 0.0 { late / changes } else { 0.0 };
        let colour = |number: usize| self.colour(number, palette);
        let mixed = mix(colour(place + step), colour(place + step + 1), next);
        if look == SoundLook::Rise {
            return mix(mixed, WHITE, self.rise() * 0.7);
        }
        mixed
    }

    /// How far the build-up has come.
    fn rise(&self) -> f32 {
        ((self.beat - self.part_from) / RISE_BEATS).clamp(0.0, 1.0) as f32
    }

    /// Strobes belong to the drop: its first bar, and then the last beat of every bar.
    fn strobe(&self) -> f32 {
        let beats = self.beat - self.part_from;
        let now = beats < STROBE_BEATS || beats.rem_euclid(4.0) >= 3.0;
        if self.look == SoundLook::Burst && now {
            self.strobe.level()
        } else {
            0.0
        }
    }

    /// A level that depends on the look, while one look flows into the next.
    fn blend(&self, level: impl Fn(SoundLook) -> f32) -> f32 {
        lerp(level(self.look_before), level(self.look), self.look_mix)
    }

    /// How bright a light or a zone is. `across` is its place on the stage, `inside` its place in the
    /// light, both from -1.0 to 1.0, and `number` counts them.
    fn wash(&self, look: SoundLook, across: f32, inside: f32, number: usize) -> f32 {
        let energy = self.energy;
        // The calmer the music, the less there is between bright and dark.
        let depth = 0.25 + 0.65 * energy;
        let pulsing = |level: f32| 1.0 - depth + depth * level;
        match look {
            SoundLook::Rest => 0.08,
            SoundLook::Waves => {
                let along = (self.beat / 8.0).fract() as f32 * TAU;
                let wave = 0.5 + 0.5 * (along - across * PI).sin();
                0.15 + 0.35 * self.mid + 0.25 * wave
            }
            SoundLook::Pulse => pulsing(self.kick.level),
            SoundLook::Sides => {
                let turn = number as u32 % 2 == self.kick.count % 2;
                pulsing(if turn { self.kick.level.max(0.35) } else { 0.0 })
            }
            SoundLook::Run => {
                // Once over the stage in four beats, and back the other way.
                let at = (self.beat / 8.0).rem_euclid(1.0) as f32 * 2.0;
                let at = if at < 1.0 { at } else { 2.0 - at };
                let far = (at * 2.0 - 1.0 - across).abs();
                pulsing((1.0 - far * 1.6).max(0.0)).max(0.5 * self.kick.level * depth)
            }
            SoundLook::Meter => {
                // The strongest kicks reach both ends.
                let height = self.music.bass.max(self.kick.level) * 1.2;
                pulsing(((height - inside.abs()) * 4.0 + 0.5).clamp(0.0, 1.0))
            }
            SoundLook::Rise => {
                let rise = self.rise();
                let pulse = 1.0 - (self.beat.rem_euclid(1.0) as f32);
                (0.2 + 0.5 * rise) * (1.0 - 0.5 * energy * (1.0 - pulse)) + 0.3 * rise * pulse
            }
            SoundLook::Burst => 0.25 + 0.75 * self.kick.level,
        }
    }

    /// Moving lights carry the melody, and answer the kick with the snare.
    fn mover(&self, look: SoundLook, across: f32) -> f32 {
        match look {
            SoundLook::Rest => 0.05,
            SoundLook::Waves => 0.2 + 0.4 * self.mid,
            SoundLook::Rise => 0.3 + 0.6 * self.rise(),
            SoundLook::Burst => 1.0,
            SoundLook::Sides => {
                let left = self.snare.count.is_multiple_of(2) == (across < 0.0);
                0.35 + if left { 0.65 } else { 0.0 }
            }
            _ => (0.35 + 0.35 * self.mid + 0.4 * self.energy * self.snare.level).min(1.0),
        }
    }

    /// Lamps that only do white: strobes and the white parts of other lights.
    fn flash(&self) -> f32 {
        // Without a drop, a strong snare is enough for a short flash.
        let snare = match self.look {
            SoundLook::Sides if self.energy > 0.75 && self.music.flashes > 0.0 => {
                f32::from(self.snare.level > 0.75) * 0.6
            }
            _ => 0.0,
        };
        self.strobe().max(snare)
    }

    /// What the lights show on top of `below`.
    pub fn render(&self, below: &Frame, palette: Option<&[Rgb]>) -> Frame {
        let mut layer = Layer::new(below);
        // One zone or light glitters with every hat.
        let glitter = scramble(self.hat.count) as usize;
        let glitters = self.energy > LIVELY
            && self.music.flashes > 0.0
            && !matches!(self.look, SoundLook::Rise | SoundLook::Waves);
        for (number, light) in self.rig.lights.iter().enumerate() {
            layer.set_all(light.id, &light.on);
            let level = self.blend(|look| match light.role {
                Role::Wash => self.wash(look, light.across, light.across, number),
                Role::Mover => self.mover(look, light.across),
                Role::Strobe => self.flash(),
                Role::Blinder => match look {
                    SoundLook::Burst => self.kick.level * 0.8,
                    SoundLook::Rest => 0.0,
                    _ => 0.1 + 0.2 * self.energy * self.kick.level,
                },
                Role::Blacklight => match look {
                    SoundLook::Rest => 0.1,
                    _ => 0.5 + 0.5 * self.kick.level * self.energy,
                },
            });
            if light.role == Role::Strobe {
                layer.set_colour(light.id, WHITE, 1.0);
            } else {
                self.paint(&mut layer, light, number, palette);
            }
            layer.set(light.id, Attribute::Dimmer, level);
            if light.role == Role::Wash && !light.zones.is_empty() {
                let last = (light.zones.len() - 1).max(1) as f32;
                for (i, zone) in light.zones.iter().enumerate() {
                    let inside = i as f32 / last * 2.0 - 1.0;
                    // A bar is about as wide as the space to the next light.
                    let wide = 0.5 / self.rig.lights.len() as f32;
                    let across = light.across + inside * wide;
                    let mut level = self.blend(|look| self.wash(look, across, inside, number + i));
                    if glitters && glitter % light.zones.len() == i {
                        level = level.max(self.hat.level * 0.8);
                    }
                    layer.set(*zone, Attribute::Dimmer, level);
                }
            }
            for (zone, lamps) in &light.whites {
                layer.set_all(*zone, lamps);
                layer.set(*zone, Attribute::Dimmer, self.flash());
            }
            if light.role == Role::Mover {
                self.aim(&mut layer, light, number);
            }
        }
        layer.finish()
    }

    fn paint(&self, layer: &mut Layer, light: &SoundLight, number: usize, palette: Option<&[Rgb]>) {
        let colour = self.colour_of(number, palette);
        if let Some((wheel, slots)) = &light.wheel {
            let far = |slot: &&(f32, Rgb)| -> f32 {
                let parts = slot.1.iter().zip(colour);
                parts.map(|(a, b)| (a - b).powi(2)).sum()
            };
            if let Some((slot, _)) = slots.iter().min_by(|a, b| far(a).total_cmp(&far(b))) {
                layer.set(light.id, *wheel, *slot);
            }
            return;
        }
        layer.set_colour(light.id, colour, 1.0);
        // The colours also change along a bar with many zones.
        let half = light.zones.len() / 2;
        if light.zones.len() > 2 && self.look != SoundLook::Rest {
            let other = self.colour_of(number + 1, palette);
            for zone in &light.zones[half..] {
                layer.set_colour(*zone, other, 1.0);
            }
        }
    }

    /// Every second light goes the other way, so that the beams cross.
    fn aim(&self, layer: &mut Layer, light: &SoundLight, number: usize) {
        let turn = (self.turn + light.across * 0.12) * TAU;
        let side = if number.is_multiple_of(2) { 1.0 } else { -1.0 };
        // In a build-up the beams rise.
        let up = match self.look {
            SoundLook::Rise => self.rise() * 0.8,
            _ => 0.0,
        };
        let pan = light.aim[0] + light.swing[0] * self.reach * side * turn.sin();
        let tilt = light.aim[1] + light.swing[1] * (self.reach * (turn * 2.0).sin() - up);
        layer.set(light.id, Attribute::Pan, pan);
        layer.set(light.id, Attribute::Tilt, tilt);
    }

    pub fn level(&self) -> f32 {
        self.level
    }
}

fn mix(from: Rgb, to: Rgb, part: f32) -> Rgb {
    std::array::from_fn(|i| lerp(from[i], to[i], part))
}

/// Another number for every hit, without an order that can be seen.
fn scramble(number: u32) -> u32 {
    let mixed = number.wrapping_mul(2_654_435_761);
    (mixed ^ (mixed >> 15)).wrapping_mul(2_246_822_519) >> 7
}
