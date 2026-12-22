//! Plays timelines. What a timeline shows depends only on its position, so it looks the same
//! whether playback arrived there or jumped.

use crate::arrange::MISSING_TIMELINE;
use crate::clock::{Clocks, Origin, Passed};
use crate::effects::Masters;
use crate::layers::{cover, crossfade, mark, render_look, Frame, Source, Sources};
use crate::recolour::Recolour;
use hertz_model::{
    Automation, Clip, ClipContent, Heard, Playing, Project, Scene, Step, StepOverride, Time,
    Timeline, TimelineId, Wait,
};
use serde::Serialize;

/// The lights wait this long for sound that is slow to start, and then go on without it.
const MAX_WAIT_MS: f64 = 1500.0;
/// Further than this from the sound, the lights jump to it. Closer, they catch up gradually.
const JUMP_MS: f64 = 100.0;
/// The part of the distance to the sound that each frame makes up.
const CATCH_UP: f64 = 0.1;

/// Where a running timeline is, for the interface and for controller feedback.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTimeline {
    pub timeline: TimelineId,
    pub position_ms: f64,
    pub paused: bool,
    /// It was stopped and its lights are disappearing.
    pub fading_out: bool,
}

#[derive(Debug, Clone)]
struct Run {
    timeline: TimelineId,
    position_ms: f64,
    paused: bool,
    /// Shared with the scenes, so that whatever started last is on top.
    started: u64,
    /// The sound starts in a moment, and the lights wait for it.
    waiting: bool,
    waited_ms: f64,
    fade_out: Option<Passed>,
}

/// One timeline plays at a time. Others may still be fading out.
#[derive(Debug, Default)]
pub struct Timelines {
    current: Option<Run>,
    leaving: Vec<Run>,
    /// Counts starts and jumps, so the sound player notices each of them.
    starts: u64,
}

impl Timelines {
    /// Starts a timeline, carries on where it was paused, or jumps to `from_ms`.
    pub fn play(
        &mut self,
        project: &Project,
        id: TimelineId,
        from_ms: Option<f64>,
        started: u64,
    ) -> Result<(), String> {
        let timeline = project.timeline(id).ok_or(MISSING_TIMELINE)?;
        if timeline.clips.is_empty() {
            return Err("This timeline is empty.".into());
        }
        if from_ms.is_none() {
            if let Some(run) = self.current.as_mut().filter(|run| run.timeline == id) {
                if run.paused {
                    self.starts += 1;
                    run.paused = false;
                    run.waited_ms = 0.0;
                }
                return Ok(());
            }
        }
        self.seek(project, id, from_ms.unwrap_or(0.0), started)?;
        if let Some(run) = &mut self.current {
            run.paused = false;
        }
        Ok(())
    }

    /// Jumps to a position. A timeline that is not running shows what it looks like there.
    pub fn seek(
        &mut self,
        project: &Project,
        id: TimelineId,
        position_ms: f64,
        started: u64,
    ) -> Result<(), String> {
        let timeline = project.timeline(id).ok_or(MISSING_TIMELINE)?;
        // Not NaN either, which would stay in the position forever.
        let position_ms = if position_ms > 0.0 { position_ms } else { 0.0 };
        let position_ms = position_ms.min(timeline.length_ms());
        self.starts += 1;
        match &mut self.current {
            Some(run) if run.timeline == id => {
                run.position_ms = position_ms;
                run.waited_ms = 0.0;
            }
            _ => {
                self.leave();
                self.current = Some(Run {
                    timeline: id,
                    position_ms,
                    paused: true,
                    started,
                    waiting: false,
                    waited_ms: 0.0,
                    fade_out: None,
                });
            }
        }
        Ok(())
    }

    pub fn pause(&mut self) {
        if let Some(run) = &mut self.current {
            run.paused = true;
        }
    }

    /// Fades the timeline out. A second stop during the fade ends it at once.
    pub fn stop(&mut self) {
        if self.current.is_some() {
            self.leave();
        } else {
            self.leaving.clear();
        }
    }

    fn leave(&mut self) {
        if let Some(mut run) = self.current.take() {
            run.fade_out = Some(Passed::default());
            self.leaving.push(run);
        }
    }

    /// Drops timelines that an edit or an undo removed.
    pub fn sync(&mut self, project: &Project) {
        let exists = |run: &Run| project.timeline(run.timeline).is_some();
        self.current = self.current.take().filter(exists);
        self.leaving.retain(exists);
    }

    pub fn advance(&mut self, project: &Project, ms: f64) {
        self.leaving.retain_mut(|run| {
            let Some(timeline) = project.timeline(run.timeline) else {
                return false;
            };
            if let Some(passed) = &mut run.fade_out {
                passed.add(ms, f64::from(timeline.settings.bpm) / 60_000.0);
            }
            (run.paused || run.go_on(timeline, ms)) && run.level(timeline) > 0.0
        });
        let Some(run) = self.current.as_mut().filter(|run| !run.paused) else {
            return;
        };
        if run.waiting {
            run.waited_ms += ms;
            if run.waited_ms < MAX_WAIT_MS {
                return;
            }
        }
        let timeline = project.timeline(run.timeline);
        if !timeline.is_some_and(|timeline| run.go_on(timeline, ms)) {
            self.current = None;
        }
    }

    /// What the sound player should be playing now.
    pub fn playing<'a>(&self, project: &'a Project) -> Option<Playing<'a>> {
        let run = self.current.as_ref().filter(|run| !run.paused)?;
        Some(Playing {
            timeline: project.timeline(run.timeline)?,
            start: self.starts,
            position_ms: run.position_ms,
        })
    }

    /// Keeps the lights in step with the sound that comes out of the speakers.
    pub fn follow(&mut self, project: &Project, heard: Heard) {
        let Some(run) = self.current.as_mut().filter(|run| !run.paused) else {
            return;
        };
        let Some(timeline) = project.timeline(run.timeline) else {
            return;
        };
        run.waiting = heard == Heard::Soon;
        if let Heard::At(sound_ms) = heard {
            let mut distance = sound_ms - run.position_ms;
            let length = timeline.length_ms();
            if timeline.settings.looped && length > 0.0 {
                // The shortest way round, because one of the two may be a lap ahead.
                distance -= (distance / length).round() * length;
            }
            if distance.abs() > JUMP_MS {
                run.position_ms += distance;
            } else {
                run.position_ms += distance * CATCH_UP;
            }
            if timeline.settings.looped && length > 0.0 {
                run.position_ms = run.position_ms.rem_euclid(length);
            }
        }
    }

    pub fn live(&self) -> Vec<LiveTimeline> {
        let runs = self.leaving.iter().chain(&self.current);
        runs.map(|run| LiveTimeline {
            timeline: run.timeline,
            position_ms: run.position_ms,
            paused: run.paused,
            fading_out: run.fade_out.is_some(),
        })
        .collect()
    }

    /// Every running timeline with the moment it was started, the latest last.
    pub fn running(&self) -> impl Iterator<Item = (u64, RunningTimeline<'_>)> {
        let runs = self.leaving.iter().chain(&self.current);
        runs.map(|run| (run.started, RunningTimeline(run)))
    }
}

impl Run {
    /// Returns false at the end of a timeline without a loop.
    fn go_on(&mut self, timeline: &Timeline, ms: f64) -> bool {
        let length = timeline.length_ms();
        self.position_ms += ms;
        if self.position_ms >= length && timeline.settings.looped && length > 0.0 {
            self.position_ms %= length;
        }
        self.position_ms < length
    }

    fn level(&self, timeline: &Timeline) -> f32 {
        let fade = self.fade_out;
        fade.map_or(1.0, |passed| 1.0 - passed.of(timeline.settings.fade_out))
    }
}

pub struct RunningTimeline<'a>(&'a Run);

impl RunningTimeline<'_> {
    /// Plays the timeline on top of `frame`.
    pub fn render(
        &self,
        frame: &mut Frame,
        sources: &mut Sources,
        project: &Project,
        recolour: Option<&Recolour>,
    ) {
        let Some(timeline) = project.timeline(self.0.timeline) else {
            return;
        };
        let level = self.0.level(timeline);
        if level >= 1.0 {
            render(
                timeline,
                self.0.position_ms,
                frame,
                sources,
                project,
                recolour,
            );
        } else {
            let mut full = frame.clone();
            render(
                timeline,
                self.0.position_ms,
                &mut full,
                sources,
                project,
                recolour,
            );
            cover(frame, full, level);
        }
    }
}

/// Puts the timeline at `position_ms` on top of `frame`.
fn render(
    timeline: &Timeline,
    position_ms: f64,
    frame: &mut Frame,
    sources: &mut Sources,
    project: &Project,
    recolour: Option<&Recolour>,
) {
    for lane in timeline.lanes.iter().rev().filter(|lane| !lane.muted) {
        let clips = timeline.clips.iter().filter(|c| c.lane == lane.id);
        let mut clips: Vec<_> = clips
            .filter(|clip| clip.start_ms <= position_ms)
            .filter_map(|clip| SceneClip::new(clip, project, timeline.settings.bpm))
            .collect();
        clips.sort_by(|a, b| a.clip.start_ms.total_cmp(&b.clip.start_ms));
        for (i, scene) in clips.iter().enumerate() {
            if scene.clip.contains(position_ms) {
                let from = fades_from(&clips[..=i], position_ms, frame, project, recolour);
                let layer = scene.render(position_ms, from, frame, project, recolour);
                mark(sources, &layer, Source::Scene);
                cover(frame, layer, 1.0);
            }
        }
    }
}

/// What the last of `clips` fades in from. When it touches the clip before it, that is the other
/// clip, just as a step in a scene fades from the step before it. Otherwise it is what lies below.
fn fades_from(
    clips: &[SceneClip],
    position_ms: f64,
    below: &Frame,
    project: &Project,
    recolour: Option<&Recolour>,
) -> Frame {
    let [earlier @ .., scene] = clips else {
        return Frame::new();
    };
    let before = earlier.last().filter(|before| {
        scene.is_fading_in(position_ms)
            && scene.clip.touches(before.clip)
            && !before.clip.contains(position_ms)
    });
    let Some(before) = before else {
        return Frame::new();
    };
    let from = fades_from(earlier, position_ms, below, project, recolour);
    if scene.clip.continues(before.clip) {
        return from;
    }
    before.render(position_ms, from, below, project, recolour)
}

/// A clip together with the scene it plays.
struct SceneClip<'a> {
    clip: &'a Clip,
    scene: &'a Scene,
    timing: &'a [StepOverride],
    opacity: &'a Automation,
    speed: &'a Automation,
    bpm: f32,
}

/// A step that is on, and how far it has faded in.
struct StepOn<'a> {
    step: &'a Step,
    /// When it began, counted from the start of the scene.
    start_ms: f64,
    mix: f32,
}

impl<'a> SceneClip<'a> {
    fn new(clip: &'a Clip, project: &'a Project, bpm: f32) -> Option<Self> {
        let ClipContent::Scene {
            scene,
            timing,
            opacity,
            speed,
        } = &clip.content
        else {
            return None;
        };
        Some(Self {
            clip,
            scene: project.scene(*scene)?,
            timing,
            opacity,
            speed,
            bpm,
        })
    }

    /// Whether the clip is still in the very first fade of its scene.
    fn is_fading_in(&self, position_ms: f64) -> bool {
        let steps = self.steps_at(self.clip.content_ms(position_ms));
        steps.first().is_some_and(|on| on.mix < 1.0)
    }

    /// What the clip changes on top of `below`, fading in from `from`.
    fn render(
        &self,
        position_ms: f64,
        from: Frame,
        below: &Frame,
        project: &Project,
        recolour: Option<&Recolour>,
    ) -> Frame {
        let ms = self.clip.content_ms(position_ms);
        let opacity = self.opacity.at(ms).clamp(0.0, 1.0);
        let mut mixed = from;
        for on in self.steps_at(ms) {
            let start_ms = if self.scene.settings.restart_effects {
                on.start_ms
            } else {
                0.0
            };
            let ran = self.speed.sum(ms) - self.speed.sum(start_ms);
            // A clock that started together with the effects, so they all begin at zero.
            let clocks = Clocks::at(ran.max(0.0), self.bpm);
            let zero = Origin::default();
            let masters = Masters::default();
            let swaps = recolour.and_then(|r| r.of_scene(self.scene.id));
            let look = render_look(
                &on.step.look,
                below,
                project,
                &clocks,
                masters,
                |_| &zero,
                |_| swaps,
            );
            let look = if opacity > 0.0 {
                crossfade(Frame::new(), look, opacity, below)
            } else {
                Frame::new()
            };
            mixed = crossfade(mixed, look, on.mix, below);
        }
        mixed
    }

    /// The step that is on at `ms`, after the one it fades from while that is still visible.
    fn steps_at(&self, ms: f64) -> Vec<StepOn<'a>> {
        let steps = &self.scene.steps;
        let Some(last) = steps.len().checked_sub(1) else {
            return Vec::new();
        };
        let timing: Vec<_> = steps.iter().map(|step| self.timing(step)).collect();
        // Infinite when a step waits for the user, which nobody does on a timeline.
        let lap: f64 = timing.iter().map(|(fade, wait)| fade + wait).sum();
        let mut start = 0.0;
        if self.scene.settings.looped && lap > 0.0 && lap.is_finite() {
            start = (ms / lap).floor() * lap;
        }
        let first_lap = start == 0.0;
        let mut index = 0;
        while index < last && ms >= start + timing[index].0 + timing[index].1 {
            start += timing[index].0 + timing[index].1;
            index += 1;
        }
        let fade = timing[index].0;
        let mix = if fade > 0.0 {
            ((ms - start) / fade).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        let mut on = Vec::with_capacity(2);
        if mix < 1.0 && !(index == 0 && first_lap) {
            let before = index.checked_sub(1).unwrap_or(last);
            on.push(StepOn {
                step: &steps[before],
                start_ms: start - timing[before].0 - timing[before].1,
                mix: 1.0,
            });
        }
        on.push(StepOn {
            step: &steps[index],
            start_ms: start,
            mix,
        });
        on
    }

    /// Fade and wait in milliseconds, with the changes made for this clip.
    fn timing(&self, step: &Step) -> (f64, f64) {
        let changed = self.timing.iter().find(|t| t.step == step.id);
        let fade = changed.and_then(|t| t.fade).unwrap_or(step.timing.fade);
        let wait = changed.and_then(|t| t.wait).unwrap_or(step.timing.wait);
        let beats = |beats: f32| f64::from(beats) * 60_000.0 / f64::from(self.bpm);
        let fade = match fade {
            Time::Ms(ms) => f64::from(ms),
            Time::Beats(count) => beats(count),
        };
        let wait = match wait {
            Wait::Ms(ms) => f64::from(ms),
            Wait::Beats(count) => beats(count),
            Wait::User => f64::INFINITY,
        };
        (fade.max(0.0), wait.max(0.0))
    }
}
