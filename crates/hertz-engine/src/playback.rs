//! Runs scenes: which step is on, how far its fade or wait has come, and what comes next.

use crate::clock::{Clocks, Origin, Passed};
use crate::effects::Masters;
use crate::layers::{cover, crossfade, mark, render_look, Frame, Source, Sources};
use crate::recolour::Recolour;
use hertz_model::{
    Attribute, FixtureId, Project, Scene, SceneId, Step, StepId, Time, Wait, MAIN_MASTER,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Interrupted fades that stay in the mix. More than this only happens when someone hammers Next.
const MAX_VOICES: usize = 6;
/// Steps that may pass between two frames, so a scene without any time in it cannot hang.
const MAX_STEPS_PER_FRAME: usize = 256;

/// One step in the mix. The last voice is the current step, the others are what it fades from.
#[derive(Debug, Clone)]
struct Voice {
    step: StepId,
    origin: Origin,
    mix: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    FadeIn,
    Hold,
    /// Holds until someone presses Next.
    WaitForUser,
    /// The last step of a scene without a loop.
    End,
    FadeOut,
}

/// What a running scene is doing, for the interface and for controller feedback.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveScene {
    pub scene: SceneId,
    pub step: StepId,
    pub next_step: Option<StepId>,
    pub phase: Phase,
    pub paused: bool,
    pub level: f32,
    /// From 0.0 to 1.0 through the current phase.
    pub progress: f32,
    /// Empty while waiting for the user or at the end.
    pub remaining_ms: Option<f32>,
}

#[derive(Debug, Clone)]
struct Playback {
    scene: SceneId,
    voices: Vec<Voice>,
    phase: Phase,
    passed: Passed,
    paused: bool,
    queued: Option<StepId>,
    level: f32,
    started: u64,
    cover: Cover,
    /// Shows its first step in full, because the show fades from what was on stage.
    in_full: bool,
}

/// Whether a scene ends the older ones that it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cover {
    /// They come back when this one stops.
    None,
    /// It still fades in, so they can be seen.
    Coming,
    Full,
}

/// Everything that a look or scene sets.
pub type Reach = BTreeMap<FixtureId, BTreeSet<Attribute>>;

/// The running scenes, the most recently started last and therefore on top.
#[derive(Debug, Default)]
pub struct Player {
    running: Vec<Playback>,
    /// Counts scenes and timelines as they start.
    starts: u64,
}

impl Player {
    /// A number above every earlier start. The higher number goes on top.
    pub fn next_start(&mut self) -> u64 {
        self.starts += 1;
        self.starts
    }

    pub fn is_paused(&self, id: SceneId) -> bool {
        self.running.iter().any(|p| p.scene == id && p.paused)
    }

    pub fn is_running(&self, id: SceneId) -> bool {
        self.running.iter().any(|p| p.scene == id)
    }

    /// Lets a scene end the ones that it covers.
    pub fn take_over(&mut self, id: SceneId) {
        if let Ok(playback) = self.get(id) {
            playback.cover = Cover::Coming;
        }
    }

    /// Shows a scene that just started without its first fade. With `origin` its effects carry on
    /// from there.
    pub fn show_in_full(&mut self, id: SceneId, origin: Option<Origin>) {
        let Ok(playback) = self.get(id) else {
            return;
        };
        playback.in_full = true;
        playback.set_mix(1.0);
        if let (Some(origin), Some(voice)) = (origin, playback.voices.last_mut()) {
            voice.origin = origin;
        }
    }

    /// Fades out every scene that newer ones have covered completely, as soon as those have faded
    /// in. A step of a newer scene can leave lights to its other steps, so the older scene may
    /// still show there.
    pub fn end_covered(&mut self, reach: impl Fn(SceneId) -> Reach) {
        let mut arrived = false;
        for playback in &mut self.running {
            if playback.cover == Cover::Coming && playback.has_faded_in() {
                playback.cover = Cover::Full;
                arrived = true;
            }
        }
        if !arrived {
            return;
        }
        let mut above = Reach::new();
        let mut covered = Vec::new();
        // The running scenes are in the order they were started.
        for playback in self.running.iter().rev() {
            let own = reach(playback.scene);
            let mut parts = own.iter();
            if !own.is_empty()
                && parts.all(|(id, own)| above.get(id).is_some_and(|above| own.is_subset(above)))
            {
                covered.push(playback.scene);
            } else if playback.cover == Cover::Full
                && playback.phase != Phase::FadeOut
                && playback.level >= 1.0
            {
                for (id, attributes) in own {
                    above.entry(id).or_default().extend(attributes);
                }
            }
        }
        for playback in &mut self.running {
            if covered.contains(&playback.scene) && playback.phase != Phase::FadeOut {
                playback.fade_out();
            }
        }
    }

    /// Starts or restarts a scene, or resumes a paused one when no step is given.
    pub fn go(
        &mut self,
        project: &Project,
        clocks: &Clocks,
        id: SceneId,
        step: Option<StepId>,
    ) -> Result<(), String> {
        let scene = project.scene(id).ok_or(MISSING_SCENE)?;
        let resume = step.is_none();
        let step = match step {
            Some(step) => find(scene, step).ok_or(MISSING_STEP)?.1,
            None => scene.steps.first().ok_or("This scene has no steps yet.")?,
        };
        let index = self.running.iter().position(|p| p.scene == id);
        if let (Some(index), true) = (index, resume) {
            if self.running[index].paused {
                self.running[index].paused = false;
                return Ok(());
            }
        }
        let mut playback = match index {
            Some(index) => self.running.remove(index),
            None => Playback {
                scene: id,
                voices: Vec::new(),
                phase: Phase::FadeIn,
                passed: Passed::default(),
                paused: false,
                queued: None,
                level: 1.0,
                started: 0,
                cover: Cover::None,
                in_full: false,
            },
        };
        playback.queued = None;
        playback.started = self.next_start();
        playback.enter(scene, step.id, on_the_beat(scene, clocks), true, clocks);
        self.running.push(playback);
        Ok(())
    }

    pub fn next(&mut self, project: &Project, clocks: &Clocks, id: SceneId) -> Result<(), String> {
        let scene = project.scene(id).ok_or(MISSING_SCENE)?;
        let Some(playback) = self.running.iter_mut().find(|p| p.scene == id) else {
            return self.go(project, clocks, id, None);
        };
        // At the end of a scene without a loop, Next starts over.
        let step = playback
            .take_next(scene)
            .or_else(|| scene.steps.first().map(|s| s.id))
            .ok_or("This scene has no steps yet.")?;
        playback.enter(scene, step, on_the_beat(scene, clocks), false, clocks);
        Ok(())
    }

    pub fn queue(&mut self, project: &Project, id: SceneId, step: StepId) -> Result<(), String> {
        let scene = project.scene(id).ok_or(MISSING_SCENE)?;
        find(scene, step).ok_or(MISSING_STEP)?;
        self.get(id)?.queued = Some(step);
        Ok(())
    }

    /// Effects keep moving while a scene is paused. Only its steps stand still.
    pub fn pause(&mut self, id: SceneId) -> Result<(), String> {
        self.get(id)?.paused = true;
        Ok(())
    }

    pub fn set_level(&mut self, id: SceneId, level: f32) -> Result<(), String> {
        self.get(id)?.level = level.clamp(0.0, 1.0);
        Ok(())
    }

    /// Fades a scene out. Stopping it again during the fade removes it at once.
    pub fn stop(&mut self, id: SceneId) {
        self.running.retain_mut(|p| p.scene != id || p.fade_out());
    }

    pub fn stop_all(&mut self) {
        self.running.retain_mut(Playback::fade_out);
    }

    /// Drops scenes that an edit or an undo removed.
    pub fn sync_scenes(&mut self, project: &Project) {
        self.running
            .retain(|p| project.scene(p.scene).is_some_and(|s| !s.steps.is_empty()));
    }

    /// Follows a beat that was moved by hand.
    pub fn shift_beat(&mut self, project: &Project, master: u32, moved: f64) {
        for playback in &mut self.running {
            let scene = project.scene(playback.scene);
            if scene.is_some_and(|s| beat_master(s) == master) {
                playback.passed.beats += moved;
            }
        }
    }

    pub fn advance(&mut self, project: &Project, clocks: &Clocks, ms: f64) {
        self.running.retain_mut(|playback| {
            project
                .scene(playback.scene)
                .is_some_and(|scene| playback.advance(scene, clocks, ms))
        });
    }

    /// Plays the running scenes that started within `starts` on top of `frame`.
    pub fn render(
        &self,
        frame: &mut Frame,
        sources: &mut Sources,
        project: &Project,
        clocks: &Clocks,
        recolour: Option<&Recolour>,
        starts: Range<u64>,
    ) {
        let running = self.running.iter();
        for playback in running.filter(|p| starts.contains(&p.started)) {
            let Some(scene) = project.scene(playback.scene) else {
                continue;
            };
            let masters = Masters {
                beat: scene.settings.beat_master,
                speed: scene.settings.speed_master,
            };
            let swaps = recolour.and_then(|r| r.of_scene(scene.id));
            let mut mixed = Frame::new();
            for voice in &playback.voices {
                let look = match find(scene, voice.step) {
                    Some((_, step)) => {
                        let origin = |_| &voice.origin;
                        render_look(&step.look, frame, project, clocks, masters, origin, |_| {
                            swaps
                        })
                    }
                    None => Frame::new(),
                };
                mixed = crossfade(mixed, look, voice.mix, frame);
            }
            let level = playback.level * playback.fade_level(scene);
            if level > 0.0 {
                mark(sources, &mixed, Source::Scene);
            }
            cover(frame, mixed, level);
        }
    }

    pub fn live(&self, project: &Project, clocks: &Clocks) -> Vec<LiveScene> {
        let running = self.running.iter();
        running
            .filter_map(|p| p.live(project.scene(p.scene)?, clocks))
            .collect()
    }

    fn get(&mut self, id: SceneId) -> Result<&mut Playback, String> {
        self.running
            .iter_mut()
            .find(|p| p.scene == id)
            .ok_or_else(|| "That scene is not running.".into())
    }
}

/// A voice that shows the layers below. Real steps count from 1.
const NO_STEP: StepId = 0;
const MISSING_SCENE: &str = "That scene is no longer in the project.";
const MISSING_STEP: &str = "That step is no longer in the scene.";

fn beat_master(scene: &Scene) -> u32 {
    scene.settings.beat_master.unwrap_or(MAIN_MASTER)
}

/// Steps timed in beats stay on the beat, even when a button was pressed slightly off it.
fn on_the_beat(scene: &Scene, clocks: &Clocks) -> Passed {
    let position = clocks.beat_position(beat_master(scene));
    Passed {
        ms: 0.0,
        beats: position - position.round(),
    }
}

fn find(scene: &Scene, id: StepId) -> Option<(usize, &Step)> {
    scene.steps.iter().enumerate().find(|(_, s)| s.id == id)
}

impl Playback {
    fn current(&self) -> StepId {
        self.voices.last().map_or(NO_STEP, |v| v.step)
    }

    /// The step after this one, or `None` at the end of a scene without a loop.
    fn following(&self, scene: &Scene) -> Option<StepId> {
        if let Some((_, step)) = self.queued.and_then(|id| find(scene, id)) {
            return Some(step.id);
        }
        // A deleted step continues from the start.
        let next = find(scene, self.current()).map_or(0, |(i, _)| i + 1);
        let wrapped = if scene.settings.looped {
            next % scene.steps.len().max(1)
        } else {
            next
        };
        scene.steps.get(wrapped).map(|s| s.id)
    }

    fn take_next(&mut self, scene: &Scene) -> Option<StepId> {
        let next = self.following(scene);
        self.queued = None;
        next
    }

    fn enter(
        &mut self,
        scene: &Scene,
        step: StepId,
        passed: Passed,
        restart: bool,
        clocks: &Clocks,
    ) {
        let running = self.voices.last().map(|v| v.origin.clone());
        let origin = match running {
            Some(origin) if !restart && !scene.settings.restart_effects => origin,
            _ => clocks.start_before(&passed, beat_master(scene)),
        };
        if self.phase == Phase::FadeOut {
            // Pick up from the faded level instead of jumping back to full.
            self.voices.push(Voice {
                step: NO_STEP,
                origin: Origin::default(),
                mix: 1.0 - self.fade_level(scene),
            });
        }
        self.voices.push(Voice {
            step,
            origin,
            mix: 0.0,
        });
        let extra = self.voices.len().saturating_sub(MAX_VOICES);
        self.voices.drain(..extra);
        self.paused = false;
        self.in_full = false;
        self.phase = Phase::FadeIn;
        self.passed = passed;
        // A step without a fade is fully on in the very next frame.
        let fade = find(scene, step).map_or(Time::Ms(0.0), |(_, s)| s.timing.fade);
        self.set_mix(self.passed.of(fade));
    }

    fn has_faded_in(&self) -> bool {
        self.voices.len() == 1 && self.voices[0].mix >= 1.0
    }

    fn set_mix(&mut self, mix: f32) {
        let mix = if self.in_full { 1.0 } else { mix };
        if mix >= 1.0 {
            self.voices.drain(..self.voices.len().saturating_sub(1));
        }
        if let Some(voice) = self.voices.last_mut() {
            voice.mix = mix;
        }
    }

    /// Returns false when the scene should be removed at once.
    fn fade_out(&mut self) -> bool {
        if self.phase == Phase::FadeOut {
            return false;
        }
        self.phase = Phase::FadeOut;
        self.passed = Passed::default();
        self.paused = false;
        true
    }

    fn fade_level(&self, scene: &Scene) -> f32 {
        if self.phase == Phase::FadeOut {
            1.0 - self.passed.of(scene.settings.fade_out)
        } else {
            1.0
        }
    }

    /// Returns false once the scene has faded out.
    fn advance(&mut self, scene: &Scene, clocks: &Clocks, ms: f64) -> bool {
        let rate = clocks.pace(beat_master(scene));
        if !self.paused {
            self.passed.add(ms, rate);
        }
        if self.phase == Phase::FadeOut {
            return self.passed.of(scene.settings.fade_out) < 1.0;
        }
        if scene.steps.is_empty() {
            return false;
        }
        // Time left over from a step carries into the next. More than this means that an edit made
        // the step shorter, and that time must not skip the steps after it.
        let most = ms + 0.5 / rate;
        let carry = |rest: Passed| {
            if rest.ms <= most {
                rest
            } else {
                Passed::default()
            }
        };
        for _ in 0..MAX_STEPS_PER_FRAME {
            let Some((_, step)) = find(scene, self.current()) else {
                if let Some(next) = self.take_next(scene) {
                    self.enter(scene, next, Passed::default(), false, clocks);
                }
                continue;
            };
            match self.phase {
                Phase::FadeIn => {
                    self.set_mix(self.passed.of(step.timing.fade));
                    let Some(rest) = self.passed.after(step.timing.fade, rate) else {
                        return true;
                    };
                    self.passed = carry(rest);
                    self.phase = Phase::Hold;
                }
                Phase::Hold => {
                    let wait = match step.timing.wait {
                        Wait::Ms(ms) => Time::Ms(ms),
                        Wait::Beats(beats) => Time::Beats(beats),
                        Wait::User => {
                            self.phase = Phase::WaitForUser;
                            return true;
                        }
                    };
                    let Some(rest) = self.passed.after(wait, rate) else {
                        return true;
                    };
                    let Some(next) = self.take_next(scene) else {
                        self.phase = Phase::End;
                        return true;
                    };
                    self.enter(scene, next, carry(rest), false, clocks);
                }
                Phase::WaitForUser if step.timing.wait != Wait::User => {
                    self.phase = Phase::Hold;
                    self.passed = Passed::default();
                }
                Phase::End => {
                    // Something was queued, added or looped since the end was reached.
                    let Some(next) = self.take_next(scene) else {
                        return true;
                    };
                    self.enter(scene, next, Passed::default(), false, clocks);
                }
                Phase::WaitForUser | Phase::FadeOut => return true,
            }
        }
        self.passed = Passed::default();
        true
    }

    fn live(&self, scene: &Scene, clocks: &Clocks) -> Option<LiveScene> {
        let (_, step) = find(scene, self.current())?;
        let length = match (self.phase, step.timing.wait) {
            (Phase::FadeIn, _) => Some(step.timing.fade),
            (Phase::FadeOut, _) => Some(scene.settings.fade_out),
            (Phase::Hold, Wait::Ms(ms)) => Some(Time::Ms(ms)),
            (Phase::Hold, Wait::Beats(beats)) => Some(Time::Beats(beats)),
            _ => None,
        };
        let progress = length.map_or(1.0, |length| self.passed.of(length));
        let total_ms = length.map(|length| match length {
            Time::Ms(ms) => ms,
            Time::Beats(beats) => {
                (f64::from(beats) / clocks.beats_per_ms(beat_master(scene))) as f32
            }
        });
        Some(LiveScene {
            scene: self.scene,
            step: step.id,
            next_step: self.following(scene),
            phase: self.phase,
            paused: self.paused,
            level: self.level,
            progress,
            remaining_ms: total_ms.map(|total| (total * (1.0 - progress)).max(0.0)),
        })
    }
}
