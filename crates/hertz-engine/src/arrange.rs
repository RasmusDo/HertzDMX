//! Changes to timelines.

use crate::edit::{number, upsert, NewLane};
use crate::show::State;
use hertz_model::{
    next_id, Clip, ClipContent, ClipId, Lane, LaneId, MediaFile, MediaId, SceneId, Shared, StepId,
    Timeline, TimelineId, TimelineSettings, MAX_CLIP_SPEED,
};
use std::collections::BTreeSet;

pub(crate) const MISSING_TIMELINE: &str = "That timeline is no longer in the project.";

impl State {
    pub fn create_timeline(&mut self, name: String) {
        let lane = |id, name: &str| Lane {
            id,
            name: name.into(),
            muted: false,
        };
        self.add_timeline(Timeline {
            id: 0,
            settings: TimelineSettings::new(name),
            lanes: vec![lane(1, "Lights"), lane(2, "Audio")],
            clips: Vec::new(),
        });
    }

    fn add_timeline(&mut self, mut timeline: Timeline) {
        timeline.id = next_id(self.project.timelines.iter().map(|t| t.id));
        self.project.timelines.push(Shared::new(timeline));
    }

    pub fn duplicate_timeline(&mut self, id: TimelineId, name: String) -> Result<(), String> {
        let mut copy = self.timeline_mut(id)?.clone();
        copy.settings.name = name;
        self.add_timeline(copy);
        Ok(())
    }

    pub fn delete_timeline(&mut self, id: TimelineId) {
        self.project.timelines.retain(|t| t.id != id);
        self.project.controls.forget_timeline(id);
        for page in &mut self.project.touch_pages {
            page.forget_timeline(id);
        }
        self.forget_unused_media();
    }

    pub fn timeline_mut(&mut self, id: TimelineId) -> Result<&mut Timeline, String> {
        let timeline = self.project.timelines.iter_mut().find(|t| t.id == id);
        Ok(timeline.ok_or(MISSING_TIMELINE)?.edit())
    }

    /// Adds a new lane at `to`, or at the bottom when that is empty.
    pub fn save_lane(
        &mut self,
        timeline: TimelineId,
        mut lane: Lane,
        to: Option<usize>,
    ) -> Result<(), String> {
        let lanes = &mut self.timeline_mut(timeline)?.lanes;
        let is_new = lane.id == 0;
        lane.id = number(lane.id, lanes.iter().map(|l| l.id), "lane")?;
        let id = lane.id;
        upsert(lanes, lane, |l| l.id);
        match to {
            Some(to) if is_new => self.move_lane(timeline, id, to),
            _ => Ok(()),
        }
    }

    /// Puts a new lane with these clips above everything else.
    pub fn add_lane(&mut self, new: NewLane) -> Result<(), String> {
        let lanes = &mut self.timeline_mut(new.timeline)?.lanes;
        let id = next_id(lanes.iter().map(|l| l.id));
        let lane = Lane {
            id,
            name: new.name,
            muted: false,
        };
        lanes.insert(0, lane);
        let clips = new.clips.into_iter().map(|clip| Clip {
            id: 0,
            lane: id,
            ..clip
        });
        self.save_clips(new.timeline, clips.collect(), Vec::new())
    }

    pub fn move_lane(
        &mut self,
        timeline: TimelineId,
        lane: LaneId,
        to: usize,
    ) -> Result<(), String> {
        let lanes = &mut self.timeline_mut(timeline)?.lanes;
        let from = lanes.iter().position(|l| l.id == lane);
        let lane = lanes.remove(from.ok_or("That lane is no longer in the timeline.")?);
        lanes.insert(to.min(lanes.len()), lane);
        Ok(())
    }

    /// Removes a lane and everything on it.
    pub fn delete_lane(&mut self, timeline: TimelineId, lane: LaneId) -> Result<(), String> {
        let timeline = self.timeline_mut(timeline)?;
        timeline.lanes.retain(|l| l.id != lane);
        timeline.clips.retain(|c| c.lane != lane);
        self.forget_unused_media();
        Ok(())
    }

    /// Adds or replaces clips. `media` describes sound files that are new to the project.
    pub fn save_clips(
        &mut self,
        timeline: TimelineId,
        clips: Vec<Clip>,
        media: Vec<MediaFile>,
    ) -> Result<(), String> {
        for file in media {
            if self.project.media.iter().all(|known| known.id != file.id) {
                self.project.media.push(file);
            }
        }
        for mut clip in clips {
            match &mut clip.content {
                ClipContent::Scene {
                    scene,
                    opacity,
                    speed,
                    ..
                } => {
                    self.scene_mut(*scene)?;
                    tidy(opacity, 1.0);
                    tidy(speed, MAX_CLIP_SPEED);
                }
                ClipContent::Audio { media, volume } => {
                    if self.project.media.iter().all(|known| known.id != *media) {
                        return Err("That sound file is no longer in the project.".into());
                    }
                    tidy(volume, 1.0);
                }
            }
            let clips = &mut self.timeline_mut(timeline)?.clips;
            clip.id = number(clip.id, clips.iter().map(|c| c.id), "clip")?;
            upsert(clips, clip, |c| c.id);
        }
        self.forget_unused_media();
        self.check_timeline(timeline)
    }

    pub fn check_timeline(&mut self, id: TimelineId) -> Result<(), String> {
        if self.timeline_mut(id)?.is_valid() {
            Ok(())
        } else {
            Err("Those times or values do not fit on the timeline.".into())
        }
    }

    pub fn delete_clips(
        &mut self,
        timeline: TimelineId,
        clips: &BTreeSet<ClipId>,
    ) -> Result<(), String> {
        let timeline = self.timeline_mut(timeline)?;
        timeline.clips.retain(|c| !clips.contains(&c.id));
        self.forget_unused_media();
        Ok(())
    }

    /// Cuts these clips in two. Together the halves play exactly like the whole.
    pub fn split_clips(
        &mut self,
        timeline: TimelineId,
        clips: &BTreeSet<ClipId>,
        at_ms: f64,
    ) -> Result<(), String> {
        let timeline = self.timeline_mut(timeline)?;
        let mut free = next_id(timeline.clips.iter().map(|c| c.id));
        let mut added = Vec::new();
        for clip in &mut timeline.clips {
            if !clips.contains(&clip.id) || clip.start_ms >= at_ms || clip.end_ms() <= at_ms {
                continue;
            }
            let mut right = clip.clone();
            right.id = free;
            right.start_ms = at_ms;
            right.offset_ms = clip.content_ms(at_ms);
            right.length_ms = clip.end_ms() - at_ms;
            clip.length_ms = at_ms - clip.start_ms;
            free += 1;
            added.push(right);
        }
        timeline.clips.extend(added);
        Ok(())
    }

    /// Takes a deleted scene off every timeline.
    pub fn forget_scene_clips(&mut self, id: SceneId) {
        for timeline in &mut self.project.timelines {
            let uses = |clip: &Clip| matches!(clip.content, ClipContent::Scene { scene, .. } if scene == id);
            if timeline.clips.iter().any(uses) {
                timeline.edit().clips.retain(|clip| !uses(clip));
            }
        }
    }

    /// Drops timing changes for a deleted step, because its number can be used again.
    pub fn forget_step_timing(&mut self, id: SceneId, step: StepId) {
        for timeline in &mut self.project.timelines {
            let uses = |clip: &Clip| matches!(&clip.content, ClipContent::Scene { scene, timing, .. } if *scene == id && timing.iter().any(|t| t.step == step));
            if !timeline.clips.iter().any(uses) {
                continue;
            }
            for clip in timeline.edit().clips.iter_mut().filter(|clip| uses(clip)) {
                if let ClipContent::Scene { timing, .. } = &mut clip.content {
                    timing.retain(|t| t.step != step);
                }
            }
        }
    }

    fn forget_unused_media(&mut self) {
        let project = &mut self.project;
        let clips = project.timelines.iter().flat_map(|t| &t.clips);
        let used: BTreeSet<&MediaId> = clips.filter_map(Clip::media).collect();
        project.media.retain(|file| used.contains(&file.id));
    }
}

fn tidy(curve: &mut hertz_model::Automation, most: f32) {
    for point in &mut curve.points {
        point.value = point.value.clamp(0.0, most);
    }
    curve.points.sort_by(|a, b| a.at_ms.total_cmp(&b.at_ms));
}
