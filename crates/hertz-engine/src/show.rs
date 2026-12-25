use crate::clock::{Clocks, LiveBeat, Origin, Passed};
use crate::edit::{NewLane, NewLooks, ScenePlace};
use crate::effects::{cycles, loop_beat, places, Casts, Known, Masters};
use crate::lasers::LaserSlots;
use crate::layers::{
    blend, cover, mark, render_look, EffectKey, Frame, Layer, Rgb, Source, Sources,
};
use crate::patch::Place;
use crate::playback::{LiveScene, Player, Reach};
use crate::recolour::Recolour;
use crate::timeline::{LiveTimeline, Timelines};
use crate::trial::Trial;
use crate::visuals::{LiveVisuals, ReadRig, SoundRig, Visuals};
use hertz_model::{
    fixture_of, is_among, next_id, zone_id, zone_of, Attribute, Channel, Clip, ClipId, ControlMap,
    Effect, EffectId, EffectKind, Fixture, FixtureId, FixtureProfile, Group, GroupId, Lane, LaneId,
    LaserLimits, Look, Master, MasterId, MasterKind, MediaFile, Mode, Music, Orientation,
    OutsideBeat, Palette, PaletteId, Preset, PresetId, PresetKind, PresetUse, Project, Scene,
    SceneId, SceneSettings, SoundOutput, StepId, StepTiming, Time, TimelineId, TimelineSettings,
    TouchPage, TouchPageId, Universe, Values, MAIN_MASTER, UNIVERSE_SIZE,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const HISTORY_LIMIT: usize = 200;
/// How much light is left on the other lights with lowlight on.
const LOWLIGHT: f32 = 0.1;

/// One step of one scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StepPlace {
    pub scene: SceneId,
    pub step: StepId,
}

/// Every change to a show, whether it comes from the screen, MIDI or the keyboard.
#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    Patch {
        profile: Box<FixtureProfile>,
        mode: usize,
        name: String,
        count: u16,
        #[serde(flatten)]
        place: Place,
    },
    Unpatch {
        fixtures: BTreeSet<FixtureId>,
    },
    Readdress {
        fixture: FixtureId,
        universe: u16,
        address: u16,
    },
    /// Gives several fixtures new addresses, in this order.
    ReaddressAll {
        fixtures: Vec<FixtureId>,
        #[serde(flatten)]
        place: Place,
    },
    /// Numbers the names when there are several fixtures.
    Rename {
        fixtures: Vec<FixtureId>,
        name: String,
    },
    SetMode {
        fixtures: Vec<FixtureId>,
        mode: usize,
    },
    /// Gives every light with the profile `from` a changed version of it. The new one can have
    /// another ID, and has to use the same channels.
    Adjust {
        from: String,
        profile: Box<FixtureProfile>,
    },
    SetOrientation {
        fixtures: Vec<FixtureId>,
        orientation: Orientation,
    },
    /// An empty name puts them back at the top of the list.
    SetFolder {
        fixtures: Vec<FixtureId>,
        folder: String,
    },
    /// Limits that no scene, effect or controller can cross. Undo leaves them alone, so that it
    /// can never make a laser larger or brighter. Empty limits make a light an ordinary one again,
    /// which the cut does not hold back, so ask first.
    SetLimits {
        fixtures: Vec<FixtureId>,
        limits: Option<LaserLimits>,
    },
    MoveFixtures {
        fixtures: BTreeSet<FixtureId>,
        dx: f32,
        dy: f32,
    },
    /// Moves fixtures along the DMX addresses of their universe, keeping the space between them.
    MoveAddresses {
        fixtures: Vec<FixtureId>,
        by: i32,
    },
    /// Puts fixtures at exact places on the stage view: number, x and y.
    PlaceFixtures {
        positions: Vec<(FixtureId, f32, f32)>,
    },
    /// Draws fixtures larger or smaller on the stage view.
    SetSize {
        fixtures: Vec<FixtureId>,
        size: f32,
        gesture: Option<u64>,
    },
    SetValues {
        fixtures: BTreeSet<FixtureId>,
        values: Values,
        /// Changes with the same gesture, such as one fader drag, are undone together.
        gesture: u64,
    },
    /// Like `SetValues`, with different values for each fixture.
    SetEach {
        values: Vec<(FixtureId, Values)>,
        gesture: u64,
    },
    ClearProgrammer,
    SetGrandMaster {
        value: f32,
    },
    SetBlackout {
        on: bool,
    },
    /// Lets lasers give light, or cuts all of them. They are off whenever a show opens, and after
    /// a laser was removed or got another address or mode.
    SetLasers {
        on: bool,
    },
    /// Shows these fixtures at full white without changing the show.
    SetHighlight {
        fixtures: BTreeSet<FixtureId>,
    },
    /// Tries channels on one light without changing the show, until this comes without a trial.
    SetTrial {
        trial: Option<Box<Trial>>,
    },
    /// Dims every fixture that is not highlighted, while others are.
    SetLowlight {
        on: bool,
    },
    /// Replaces every MIDI and keyboard mapping.
    SetControls {
        controls: ControlMap,
    },
    Undo,
    Redo,

    // Groups, presets, scenes and masters. Saving something with the number 0 creates it.
    /// Adds finished looks in one undo step, or none of them when something does not fit.
    AddLooks {
        looks: NewLooks,
        /// Places scenes on a timeline in the same step. They can be new ones.
        #[serde(default)]
        lane: Option<NewLane>,
    },
    SavePalette {
        palette: Palette,
        #[serde(default)]
        gesture: Option<u64>,
    },
    DeletePalette {
        palette: PaletteId,
    },
    SaveTouchPage {
        page: TouchPage,
        #[serde(default)]
        gesture: Option<u64>,
    },
    DeleteTouchPage {
        page: TouchPageId,
    },
    SaveGroup {
        group: Group,
    },
    DeleteGroup {
        group: GroupId,
    },
    SaveMaster {
        master: Master,
    },
    DeleteMaster {
        master: MasterId,
    },
    SavePreset {
        preset: Preset,
        #[serde(default)]
        gesture: Option<u64>,
    },
    /// Fills a values or look preset from the programmer. Empty lists mean everything.
    RecordPreset {
        preset: Preset,
        /// In the order they were picked.
        #[serde(default)]
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        attributes: BTreeSet<Attribute>,
    },
    /// Looks that use the preset keep its values.
    DeletePreset {
        preset: PresetId,
    },
    SetPresetFade {
        fade: Time,
    },
    /// Stores the programmer as the first step of a new scene.
    CreateScene {
        name: String,
        #[serde(default)]
        folder: String,
        /// Leaves everything else in the programmer. Empty stores it all.
        #[serde(default)]
        attributes: BTreeSet<Attribute>,
        /// Hands the lights over to the scene, which goes on exactly where the programmer is.
        /// While the programmer is blind it is only emptied.
        #[serde(default)]
        start: bool,
    },
    /// Replaces a whole scene with its steps, or adds one.
    SaveScene {
        scene: Scene,
    },
    DeleteScene {
        scene: SceneId,
    },
    /// Puts scenes in this order and in these folders. Scenes that are left out keep their folder
    /// and follow after the others.
    ArrangeScenes {
        scenes: Vec<ScenePlace>,
    },
    SetSceneSettings {
        scene: SceneId,
        settings: SceneSettings,
    },
    /// Stores the programmer as a new step.
    AddStep {
        scene: SceneId,
        /// Goes last when empty.
        #[serde(default)]
        after: Option<StepId>,
        #[serde(default)]
        timing: StepTiming,
        /// Hands the lights over to the scene, at the new step.
        #[serde(default)]
        start: bool,
    },
    /// Stores the programmer in an existing step.
    StoreStep {
        scene: SceneId,
        step: StepId,
        /// Keeps what the step holds and the programmer does not.
        merge: bool,
        /// Hands the lights over to the scene, like `CreateScene` does.
        #[serde(default)]
        start: bool,
    },
    SetStepTiming {
        scene: SceneId,
        step: StepId,
        timing: StepTiming,
    },
    MoveStep {
        scene: SceneId,
        step: StepId,
        to: usize,
    },
    /// Adds the copy right after the step.
    DuplicateStep {
        scene: SceneId,
        step: StepId,
    },
    DeleteStep {
        scene: SceneId,
        step: StepId,
    },

    // Timelines. Saving a lane or clip with the number 0 creates it.
    CreateTimeline {
        name: String,
    },
    DuplicateTimeline {
        timeline: TimelineId,
        name: String,
    },
    SetTimelineSettings {
        timeline: TimelineId,
        settings: TimelineSettings,
    },
    DeleteTimeline {
        timeline: TimelineId,
    },
    SaveLane {
        timeline: TimelineId,
        lane: Lane,
        /// Where a new lane goes. The top is 0, and the bottom when empty.
        #[serde(default)]
        to: Option<usize>,
    },
    MoveLane {
        timeline: TimelineId,
        lane: LaneId,
        to: usize,
    },
    DeleteLane {
        timeline: TimelineId,
        lane: LaneId,
    },
    SaveClips {
        timeline: TimelineId,
        clips: Vec<Clip>,
        /// Describes sound files that are new to the project.
        #[serde(default)]
        media: Vec<MediaFile>,
        #[serde(default)]
        gesture: Option<u64>,
    },
    SplitClips {
        timeline: TimelineId,
        clips: BTreeSet<ClipId>,
        at_ms: f64,
    },
    DeleteClips {
        timeline: TimelineId,
        clips: BTreeSet<ClipId>,
    },

    // The programmer.
    /// Replaces the programmer with a step, to change it there.
    LoadStep {
        scene: SceneId,
        step: StepId,
    },
    UsePreset {
        preset: PresetId,
        /// Look presets carry their own fixtures and ignore this.
        #[serde(default)]
        fixtures: BTreeSet<FixtureId>,
    },
    /// Takes a preset out of the programmer.
    ReleasePreset {
        preset: PresetId,
    },
    SaveEffect {
        effect: Effect,
        /// Without one, the effect goes to the programmer.
        #[serde(default)]
        step: Option<StepPlace>,
        /// Takes its lights out of the other effects that move the same functions.
        #[serde(default)]
        replace: bool,
        #[serde(default)]
        gesture: Option<u64>,
    },
    DeleteEffect {
        effect: EffectId,
        #[serde(default)]
        step: Option<StepPlace>,
    },
    /// All effects at once, so that a change of several is one undo step. An effect keeps its number
    /// and goes on where it is. 0 asks for a new number.
    SetEffects {
        effects: Vec<Effect>,
        /// Without one, these are the effects of the programmer.
        #[serde(default)]
        step: Option<StepPlace>,
        #[serde(default)]
        gesture: Option<u64>,
    },
    /// Fades the programmer out to the layers below.
    ReleaseProgrammer {
        /// Everything when empty.
        #[serde(default)]
        fixtures: BTreeSet<FixtureId>,
        #[serde(default)]
        fade: Time,
    },

    // Live control. None of these can be undone.
    /// Starts a scene, or carries on where it was paused. It takes over the lights and functions
    /// that it sets: the programmer lets go of them, which can be undone, and scenes that have
    /// nothing left to show end.
    Go {
        scene: SceneId,
        /// Starts here instead of at the first step.
        #[serde(default)]
        step: Option<StepId>,
        /// Leaves the programmer and the other scenes as they are, for a button that is held.
        #[serde(default)]
        on_top: bool,
    },
    Next {
        scene: SceneId,
    },
    /// Plays this step after the current one.
    SetNextStep {
        scene: SceneId,
        step: StepId,
    },
    Pause {
        scene: SceneId,
    },
    /// Fades the scene out. A second stop during the fade ends it at once.
    Stop {
        scene: SceneId,
    },
    /// Starts a timeline, or carries on where it was paused. One timeline plays at a time, so
    /// another one that is running stops.
    PlayTimeline {
        timeline: TimelineId,
        /// Jumps here first.
        #[serde(default)]
        from_ms: Option<f64>,
    },
    /// Holds the lights as they are and stops the sound.
    PauseTimeline,
    /// Jumps to a position. A timeline that was not running shows its lights there, paused.
    SeekTimeline {
        timeline: TimelineId,
        position_ms: f64,
    },
    /// Fades the timeline out. A second stop during the fade ends it at once.
    StopTimeline,
    /// Stops every scene and timeline, releases every held value and cuts the lasers.
    StopAll,
    SetSceneLevel {
        scene: SceneId,
        value: f32,
    },
    /// Moves all effects in the programmer to this beat of their loop, counted from 0.
    PlayEffectsFrom {
        beat: f64,
    },
    /// Puts values on top of everything but highlight and the masters until they are released,
    /// for flash buttons. The programmer stays as it is.
    HoldValues {
        /// Chosen by the sender. Holding the same key again replaces its values.
        key: u64,
        fixtures: BTreeSet<FixtureId>,
        values: Values,
    },
    ReleaseValues {
        key: u64,
    },
    /// Lets the lights react to the music that the microphone hears. They go on top of the scenes
    /// that run, and the programmer lets go of them.
    SetVisuals {
        on: bool,
    },
    /// Keeps the programmer out of the output.
    SetBlind {
        on: bool,
    },
    /// Shows the scenes in the colours of a palette, or in their own ones without it.
    UsePalette {
        palette: Option<PaletteId>,
    },
    SetGroupMaster {
        master: MasterId,
        value: f32,
    },
    /// Overrides a group master, or the grand master when `master` is 0, until it is released
    /// with an empty value.
    HoldMaster {
        #[serde(default)]
        master: MasterId,
        value: Option<f32>,
    },
    /// 0 to 10 times. Master 0 is the main speed.
    SetSpeed {
        #[serde(default)]
        master: MasterId,
        value: f32,
    },
    /// 1 to 360. Master 0 is the main tempo.
    SetTempo {
        #[serde(default)]
        master: MasterId,
        bpm: f32,
    },
    ScaleTempo {
        #[serde(default)]
        master: MasterId,
        /// 2 for double time, 0.5 for half.
        factor: f32,
    },
    TapTempo {
        #[serde(default)]
        master: MasterId,
        /// Also makes this moment a beat.
        #[serde(default)]
        sync: bool,
    },
    /// Makes this moment a beat without changing the tempo.
    SyncBeat {
        #[serde(default)]
        master: MasterId,
    },
}

/// The part of the show that undo restores.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct State {
    pub project: Project,
    pub programmer: Look,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Not part of the JSON, because it can be large and rarely changes.
    #[serde(skip)]
    pub project: Project,
    pub programmer: BTreeMap<FixtureId, Values>,
    pub programmer_presets: Vec<PresetUse>,
    pub programmer_effects: Vec<Effect>,
    pub blind: bool,
    /// Whether the lights react to the music.
    pub visuals: bool,
    /// The palette that is on.
    pub palette: Option<PaletteId>,
    /// What it does to the colours of each scene, as pairs of the old and the new one.
    pub swaps: BTreeMap<SceneId, Vec<(Rgb, Rgb)>>,
    pub group_masters: BTreeMap<MasterId, f32>,
    /// Masters held at a value. 0 is the grand master.
    pub held_masters: BTreeMap<MasterId, f32>,
    pub speeds: BTreeMap<MasterId, f32>,
    pub conflicts: BTreeSet<FixtureId>,
    pub grand_master: f32,
    pub blackout: bool,
    /// Whether lasers may give light.
    pub lasers: bool,
    pub highlight: BTreeSet<FixtureId>,
    pub lowlight: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub unsaved: bool,
}

/// What a fixture looks like right now, for the stage view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveFixture {
    pub id: FixtureId,
    /// Red, green and blue from 0.0 to 1.0, before intensity.
    pub colour: [f32; 3],
    pub intensity: f32,
    pub pan: Option<f32>,
    pub tilt: Option<f32>,
    /// 0.0 is steady light. Above that, slow to fast.
    pub strobe: f32,
    pub gobo: Option<f32>,
    /// Each zone by itself, in the order of the pixels of the mode. The rest of this is then what all
    /// of them look like together.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<LiveZone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct LiveZone {
    pub colour: [f32; 3],
    pub intensity: f32,
    pub strobe: f32,
}

/// Where an effect in the programmer is, for the effect editor.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveEffect {
    pub effect: EffectId,
    /// Counts up. The fraction is how far the first fixture is into its round, before its phase.
    pub cycles: f64,
    /// Only for random effects: how far each light, or each zone in an effect with `zones`, is along
    /// the curve. 1.0 waits for its turn.
    pub places: Vec<f32>,
    /// Only for effects that play during a part of a loop: how many beats the loop has run.
    pub beat: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub universes: BTreeMap<u16, Universe>,
    /// What decides each channel, as the number of a `Source`, or 0 for the default.
    pub sources: BTreeMap<u16, Universe>,
    pub fixtures: Vec<LiveFixture>,
    /// Every laser with the values that turn it off, whether it is on or not.
    pub lasers: Vec<LaserSlots>,
    pub scenes: Vec<LiveScene>,
    pub effects: Vec<LiveEffect>,
    pub beats: Vec<LiveBeat>,
    pub timelines: Vec<LiveTimeline>,
    /// Only while the lights react to the music.
    pub visuals: Option<LiveVisuals>,
}

/// Values that move from what was on stage to what the show says now.
struct LiveFade {
    from: Frame,
    passed: Passed,
    length: Time,
}

pub struct Show {
    state: State,
    saved: Project,
    casts: Casts,
    grand_master: f32,
    blackout: bool,
    lasers: bool,
    highlight: BTreeSet<FixtureId>,
    trial: Option<Box<Trial>>,
    lowlight: bool,
    undo: Vec<State>,
    redo: Vec<State>,
    gesture: Option<u64>,
    clocks: Clocks,
    player: Player,
    timelines: Timelines,
    visuals: Visuals,
    read_rig: Option<ReadRig>,
    /// What the microphone hears now.
    music: Option<Music>,
    /// When each effect in the programmer started.
    origins: BTreeMap<EffectKey, Origin>,
    /// The start that repeating effects in the programmer shared last, for when undo returns them.
    timeline: Origin,
    fades: Vec<LiveFade>,
    /// Values held by flash buttons, the latest last.
    held_values: Vec<(u64, BTreeSet<FixtureId>, Values)>,
    blind: bool,
    /// Only while a palette is on.
    recolour: Option<Recolour>,
    group_masters: BTreeMap<MasterId, f32>,
    held_masters: BTreeMap<MasterId, f32>,
}

impl Default for Show {
    fn default() -> Self {
        Self::new(Project::default())
    }
}

impl Show {
    pub fn new(mut project: Project) -> Self {
        project.limit_lasers();
        project.find_zones();
        let mut clocks = Clocks::default();
        clocks.sync_masters(&project);
        Self {
            saved: project.clone(),
            state: State {
                project,
                programmer: Look::default(),
            },
            casts: Casts::default(),
            grand_master: 1.0,
            blackout: false,
            lasers: false,
            highlight: BTreeSet::new(),
            trial: None,
            lowlight: false,
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
            clocks,
            player: Player::default(),
            timelines: Timelines::default(),
            visuals: Visuals::default(),
            read_rig: None,
            music: None,
            origins: BTreeMap::new(),
            timeline: Origin::default(),
            fades: Vec::new(),
            held_values: Vec::new(),
            blind: false,
            recolour: None,
            group_masters: BTreeMap::new(),
            held_masters: BTreeMap::new(),
        }
    }

    /// Opens a show with changes that are not in `saved`, the version on disk.
    pub fn restore(project: Project, programmer: Look, saved: Project) -> Self {
        let mut show = Self::new(project);
        show.saved = saved;
        show.saved.limit_lasers();
        show.saved.find_zones();
        show.state.programmer = programmer;
        show.follow_state(Origin::default());
        show
    }

    /// Moves scenes, effects and tempo on to `now`, counted from any fixed moment. Call it before
    /// every command and frame.
    pub fn advance(&mut self, now: Duration) {
        let ms = self.clocks.advance(now);
        self.player.advance(&self.state.project, &self.clocks, ms);
        self.timelines.advance(&self.state.project, ms);
        let bpm = self.clocks.beats_per_ms(MAIN_MASTER) * 60_000.0;
        let beat = self.clocks.beat_position(MAIN_MASTER);
        let music = self.music.unwrap_or_default();
        self.visuals.advance(music, beat, bpm, ms);
        let (project, clocks) = (&self.state.project, &self.clocks);
        let recolour = self.recolour.as_ref();
        let known = Known {
            project,
            casts: &self.casts,
        };
        self.player
            .end_covered(|scene| reach_of_scene(known, clocks, recolour, scene));
        let beats_per_ms = self.clocks.pace(MAIN_MASTER);
        self.fades.retain_mut(|fade| {
            fade.passed.add(ms, beats_per_ms);
            fade.passed.of(fade.length) < 1.0
        });
    }

    /// Lets the main tempo follow a beat from outside, or go on by itself. Call it for every frame.
    pub fn follow_tempo(&mut self, outside: Option<OutsideBeat>) {
        self.clocks.follow(outside);
    }

    /// What finds out which lights can react to the music, and what they can do.
    pub fn set_rig_reader(&mut self, read: Option<ReadRig>) {
        self.read_rig = read;
    }

    pub fn rig_reader(&self) -> Option<ReadRig> {
        self.read_rig
    }

    /// Whether the lights need a microphone now.
    pub fn wants_music(&self) -> bool {
        self.visuals.is_on()
    }

    /// Tells what the microphone hears. Call it for every frame.
    pub fn hear(&mut self, music: Option<Music>) {
        self.music = music;
    }

    fn sound_rig(&self) -> SoundRig {
        let read = self.read_rig;
        read.map_or(SoundRig::default(), |read| read(&self.state.project))
    }

    /// Tells the sound player what to play and lets the timeline follow what is heard. Call it
    /// after every command and before every frame.
    pub fn follow_sound(&mut self, sound: &mut dyn SoundOutput) {
        let project = &self.state.project;
        let heard = sound.follow(self.timelines.playing(project));
        self.timelines.follow(project, heard);
    }

    pub fn project(&self) -> &Project {
        &self.state.project
    }

    pub fn mark_saved(&mut self, project: Project) {
        self.saved = project;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            project: self.state.project.clone(),
            programmer: self.state.programmer.values.clone(),
            programmer_presets: self.state.programmer.presets.clone(),
            programmer_effects: self.state.programmer.effects.clone(),
            blind: self.blind,
            visuals: self.visuals.is_on(),
            palette: self.recolour.as_ref().map(|r| r.palette().id),
            swaps: self
                .recolour
                .iter()
                .flat_map(Recolour::scenes)
                .filter(|(_, swaps)| !swaps.pairs().is_empty())
                .map(|(scene, swaps)| (scene, swaps.pairs().to_vec()))
                .collect(),
            group_masters: self
                .group_masters()
                .map(|(master, ..)| (master, self.group_masters.get(&master)))
                .map(|(master, value)| (master, value.copied().unwrap_or(1.0)))
                .collect(),
            held_masters: self.held_masters.clone(),
            speeds: self.clocks.speeds(),
            conflicts: self.state.project.conflicts(),
            grand_master: self.grand_master,
            blackout: self.blackout,
            lasers: self.lasers,
            highlight: self.highlight.clone(),
            lowlight: self.lowlight,
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            unsaved: self.state.project != self.saved,
        }
    }

    /// Applies a command. A refused command changes nothing.
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::SetGrandMaster { value } => self.grand_master = value.clamp(0.0, 1.0),
            Command::SetBlackout { on } => self.blackout = on,
            Command::SetLasers { on } => self.lasers = on,
            Command::SetLimits { fixtures, limits } => self.set_limits(&fixtures, limits)?,
            Command::SetHighlight { fixtures } => self.highlight = fixtures,
            Command::SetTrial { trial } => {
                if let Some(trial) = &trial {
                    trial.check(&self.state.project)?;
                }
                self.trial = trial;
            }
            Command::SetLowlight { on } => self.lowlight = on,
            Command::Undo => {
                let previous = self.undo.pop().ok_or("There is nothing to undo.")?;
                if moves_a_laser(&self.state.project, &previous.project) {
                    self.lasers = false;
                }
                let undone = self.replace(previous);
                self.redo.push(undone);
                self.gesture = None;
                self.fades.clear();
                self.follow_state(self.timeline.clone());
            }
            Command::Redo => {
                let next = self.redo.pop().ok_or("There is nothing to redo.")?;
                if moves_a_laser(&self.state.project, &next.project) {
                    self.lasers = false;
                }
                let redone = self.replace(next);
                self.undo.push(redone);
                self.gesture = None;
                self.fades.clear();
                self.follow_state(self.timeline.clone());
            }
            Command::Go {
                scene,
                step,
                on_top,
            } => self.go(scene, step, on_top)?,
            Command::CreateScene { start: true, .. }
            | Command::AddStep { start: true, .. }
            | Command::StoreStep { start: true, .. } => {
                let before = self.state.clone();
                let (scene, step) = match command {
                    Command::StoreStep { scene, step, .. } => (scene, Some(step)),
                    Command::AddStep { scene, .. } => (
                        scene,
                        before
                            .project
                            .scene(scene)
                            .map(|s| next_id(s.steps.iter().map(|s| s.id))),
                    ),
                    _ => (next_id(before.project.scenes.iter().map(|s| s.id)), None),
                };
                self.edit(command)?;
                // Storing and handing over the lights is one step for undo.
                let edited = self.state != before;
                let history = std::mem::take(&mut self.undo);
                let mut started = Ok(());
                if self.blind {
                    // Nothing changes on stage.
                    let mut next = self.state.clone();
                    let recolour = self.recolour.as_ref();
                    next.let_go(&reach_of_scene(
                        Known {
                            project: &next.project,
                            casts: &self.casts,
                        },
                        &self.clocks,
                        recolour,
                        scene,
                    ));
                    self.remember(next, None);
                } else {
                    started = self.go(scene, step, false);
                }
                self.undo = history;
                if !edited && self.state != before {
                    self.add_to_history(before);
                }
                started?;
            }
            Command::Next { scene } if !self.player.is_running(scene) => {
                self.go(scene, None, false)?;
            }
            Command::Next { scene } => {
                self.player.next(&self.state.project, &self.clocks, scene)?;
            }
            Command::SetNextStep { scene, step } => {
                self.player.queue(&self.state.project, scene, step)?;
            }
            Command::Pause { scene } => self.player.pause(scene)?,
            Command::Stop { scene } => self.player.stop(scene),
            Command::StopAll => {
                self.player.stop_all();
                self.timelines.stop();
                self.visuals.stop();
                self.held_values.clear();
                self.lasers = false;
            }
            Command::PlayTimeline { timeline, from_ms } => {
                let start = self.player.next_start();
                let project = &self.state.project;
                self.timelines.play(project, timeline, from_ms, start)?;
            }
            Command::PauseTimeline => self.timelines.pause(),
            Command::SeekTimeline {
                timeline,
                position_ms,
            } => {
                let start = self.player.next_start();
                let project = &self.state.project;
                self.timelines.seek(project, timeline, position_ms, start)?;
            }
            Command::StopTimeline => self.timelines.stop(),
            Command::HoldValues {
                key,
                fixtures,
                values,
            } => {
                self.held_values.retain(|held| held.0 != key);
                self.held_values.push((key, fixtures, values));
            }
            Command::ReleaseValues { key } => self.held_values.retain(|held| held.0 != key),
            Command::SetSceneLevel { scene, value } => self.player.set_level(scene, value)?,
            Command::PlayEffectsFrom { beat } => {
                self.timeline = self.clocks.start_from(beat.max(0.0));
                for effect in &self.state.programmer.effects {
                    let key = (None, effect.id);
                    self.origins.insert(key, self.timeline.clone());
                }
            }
            Command::SetVisuals { on: true } => self.start_visuals()?,
            Command::SetVisuals { on: false } => self.visuals.stop(),
            Command::SetBlind { on } => self.blind = on,
            Command::UsePalette { palette } => self.use_palette(palette)?,
            Command::SetGroupMaster { master, value } => {
                self.check_group_master(master)?;
                self.group_masters.insert(master, value.clamp(0.0, 1.0));
            }
            Command::HoldMaster { master, value } => match value {
                Some(value) => {
                    if master != MAIN_MASTER {
                        self.check_group_master(master)?;
                    }
                    self.held_masters.insert(master, value.clamp(0.0, 1.0));
                }
                None => {
                    self.held_masters.remove(&master);
                }
            },
            Command::SetSpeed { master, value } => self.clocks.set_speed(master, value)?,
            Command::SetTempo { master, bpm } => self.clocks.set_bpm(master, bpm)?,
            Command::ScaleTempo { master, factor } => self.clocks.scale_bpm(master, factor)?,
            Command::TapTempo { master, sync } => {
                self.clocks.tap(master)?;
                if sync {
                    self.sync_beat(master)?;
                }
            }
            Command::SyncBeat { master } => self.sync_beat(master)?,
            edit => self.edit(edit)?,
        }
        Ok(())
    }

    /// Applies several edits as one undo step, or none of them when one is refused. Live control does
    /// not belong here.
    pub fn apply_together(&mut self, edits: Vec<Command>) -> Result<(), String> {
        let mut next = self.state.clone();
        edits.into_iter().try_for_each(|edit| next.edit(edit))?;
        if next == self.state {
            return Ok(());
        }
        if moves_a_laser(&self.state.project, &next.project) {
            self.lasers = false;
        }
        self.remember(next, None);
        Ok(())
    }

    /// Changes the project or the programmer. Undo takes it back.
    fn edit(&mut self, edit: Command) -> Result<(), String> {
        let gesture = match &edit {
            Command::SetValues { gesture, .. } | Command::SetEach { gesture, .. } => Some(*gesture),
            Command::SavePreset { gesture, .. }
            | Command::SaveEffect { gesture, .. }
            | Command::SetEffects { gesture, .. }
            | Command::SaveClips { gesture, .. }
            | Command::SaveTouchPage { gesture, .. }
            | Command::SavePalette { gesture, .. }
            | Command::SetSize { gesture, .. } => *gesture,
            _ => None,
        };
        let fade = match &edit {
            Command::UsePreset { preset, .. } => {
                let project = &self.state.project;
                let own = project.preset(*preset).and_then(|p| p.fade);
                Some(own.unwrap_or(project.preset_fade))
            }
            Command::ReleaseProgrammer { fade, .. } => Some(*fade),
            _ => None,
        };
        let before = fade.map(|fade| (fade, self.compose(true).0, self.compose(false).0));
        if let Command::SetValues {
            fixtures, values, ..
        } = &edit
        {
            self.skip_fades(fixtures, values);
        }
        if let Command::SetEach { values, .. } = &edit {
            for (id, values) in values {
                self.skip_fades(&[*id].into(), values);
            }
        }
        let mut next = self.state.clone();
        next.edit(edit)?;
        if next == self.state {
            return Ok(());
        }
        if moves_a_laser(&self.state.project, &next.project) {
            self.lasers = false;
        }
        self.remember(next, gesture);
        if let Some((length, on_stage, target)) = before {
            self.fade_from(on_stage, &target, length);
        }
        Ok(())
    }

    fn go(&mut self, id: SceneId, step: Option<StepId>, on_top: bool) -> Result<(), String> {
        let resumes = step.is_none() && self.player.is_paused(id);
        let project = &self.state.project;
        if on_top || resumes {
            return self.player.go(project, &self.clocks, id, step);
        }
        let mut next = self.state.clone();
        let known = Known {
            project,
            casts: &self.casts,
        };
        next.let_go(&reach_of_scene(
            known,
            &self.clocks,
            self.recolour.as_ref(),
            id,
        ));
        if self.blind || next.programmer == self.state.programmer {
            self.player.go(project, &self.clocks, id, step)?;
            self.player.take_over(id);
            return Ok(());
        }

        let steps = project.scene(id).map(|s| &s.steps[..]).unwrap_or_default();
        let first = steps.iter().find(|s| step.is_none_or(|step| s.id == step));
        let fade = first.map_or(Time::Ms(0.0), |s| s.timing.fade);
        // A scene with the effects of the programmer goes on with them where they are.
        let programmed = &self.state.programmer.effects;
        let origin = first.and_then(|s| {
            let known =
                !s.look.effects.is_empty() && s.look.effects.iter().all(|e| programmed.contains(e));
            let key = (None, s.look.effects.first().filter(|_| known)?.id);
            self.origins.get(&key).cloned()
        });
        let (on_stage, before) = (self.compose(true).0, self.compose(false).0);
        self.player.go(project, &self.clocks, id, step)?;
        self.player.take_over(id);
        self.player.show_in_full(id, origin);
        self.remember(next, None);
        self.fade_from(on_stage, &before, fade);
        Ok(())
    }

    fn start_visuals(&mut self) -> Result<(), String> {
        let rig = self.sound_rig();
        if rig.lights.is_empty() {
            return Err("Add lights that can be dimmed or mix colors first.".into());
        }
        let (on_stage, before) = (self.compose(true).0, self.compose(false).0);
        let start = self.player.next_start();
        self.visuals.start(rig, start);
        let look = self.visuals.render(&resting(&self.state.project), None);
        let reach = look.into_iter();
        let reach = reach.map(|(id, values)| (id, values.into_keys().collect()));
        let mut next = self.state.clone();
        next.let_go(&reach.collect());
        if self.blind || next.programmer == self.state.programmer {
            return Ok(());
        }
        self.visuals.show_in_full();
        self.remember(next, None);
        self.fade_from(on_stage, &before, Time::Ms(500.0));
        Ok(())
    }

    /// The only way to change the state, so that nothing old is kept. Returns the state before.
    fn replace(&mut self, next: State) -> State {
        self.casts.forget();
        let before = std::mem::replace(&mut self.state, next);
        let (old, new) = (&before.project, &self.state.project);
        if self.visuals.shows() && (old.fixtures != new.fixtures || old.profiles != new.profiles) {
            self.visuals.set_rig(self.sound_rig());
        }
        before
    }

    /// Puts a changed state in place, with the old one in the history.
    fn remember(&mut self, next: State, gesture: Option<u64>) {
        let same_gesture = gesture.is_some() && gesture == self.gesture;
        let previous = self.replace(next);
        if !same_gesture {
            self.add_to_history(previous);
        }
        self.redo.clear();
        self.gesture = gesture;
        self.follow_state(self.clocks.start());
    }

    fn add_to_history(&mut self, state: State) {
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(state);
    }

    /// Lets everything that runs keep up with a changed project or programmer.
    /// Effects that are new in the programmer start at `start`, or join the ones that repeat.
    fn follow_state(&mut self, start: Origin) {
        self.set_palette(self.recolour.as_ref().map(|r| r.palette().id));
        let State {
            project,
            programmer,
        } = &self.state;
        self.clocks.sync_masters(project);
        self.player.sync_scenes(project);
        self.timelines.sync(project);
        let is_group = |id: &MasterId| {
            let master = project.master(*id);
            master.is_some_and(|m| matches!(m.kind, MasterKind::Group { .. }))
        };
        for (_, fixtures, _) in &mut self.held_values {
            fixtures.retain(|id| project.light_of(*id).is_some());
        }
        self.group_masters.retain(|id, _| is_group(id));
        self.held_masters
            .retain(|id, _| *id == MAIN_MASTER || is_group(id));

        let own = programmer.effects.iter().map(|e| (None, e.id));
        let presets = programmer.presets.iter().filter_map(|used| {
            let PresetKind::Look { look } = &project.preset(used.preset)?.kind else {
                return None;
            };
            Some(look.effects.iter().map(|e| (Some(used.preset), e.id)))
        });
        let playing: BTreeSet<EffectKey> = own.chain(presets.flatten()).collect();
        self.origins.retain(|key, _| playing.contains(key));
        // Effects that repeat share one timeline, so that they line up and a scene can hold them all.
        let repeats = |key: &EffectKey| {
            let preset = key.0.and_then(|id| project.preset(id));
            let look = preset.map_or(programmer, |p| match &p.kind {
                PresetKind::Look { look } => look,
                _ => programmer,
            });
            let effect = look.effects.iter().find(|e| e.id == key.1);
            effect.is_some_and(|e| {
                e.during.is_some() || !matches!(e.kind, EffectKind::Curve { looped: false, .. })
            })
        };
        let mut shared = self.origins.iter().filter(|(key, _)| repeats(key));
        let shared = shared.next().map(|(_, origin)| origin.clone());
        for key in playing {
            let origin = shared.as_ref().filter(|_| repeats(&key));
            let origin = origin.unwrap_or(&start).clone();
            if repeats(&key) {
                self.timeline = origin.clone();
            }
            self.origins.entry(key).or_insert(origin);
        }
    }

    /// Also changes the versions that undo and redo go back to.
    fn set_limits(
        &mut self,
        fixtures: &[FixtureId],
        limits: Option<LaserLimits>,
    ) -> Result<(), String> {
        let mut next = self.state.clone();
        next.set_limits(fixtures, limits)?;
        self.replace(next);
        let project = &self.state.project;
        let changed = fixtures.iter().filter_map(|id| project.fixture(*id));
        for new in changed {
            for states in [&mut self.undo, &mut self.redo] {
                let mut next = Some((new.profile_id.clone(), place_of(new)));
                for state in states.iter_mut().rev() {
                    let mut old = state.project.fixtures.iter_mut();
                    let Some(old) = old.find(|f| f.id == new.id) else {
                        next = None;
                        continue;
                    };
                    // A number can belong to another light in an older version. It is still the same
                    // one when it was adjusted, because that does not move it.
                    next = next
                        .filter(|(profile, place)| {
                            *profile == old.profile_id || *place == place_of(old)
                        })
                        .map(|_| (old.profile_id.clone(), place_of(old)));
                    if next.is_some() || old.profile_id == new.profile_id {
                        old.limits = new.limits;
                    }
                }
            }
        }
        self.gesture = None;
        Ok(())
    }

    fn use_palette(&mut self, palette: Option<PaletteId>) -> Result<(), String> {
        let known = |id| self.state.project.palettes.iter().any(|p| p.id == id);
        if palette.is_some_and(|id| !known(id)) {
            return Err("That palette is no longer in the project.".into());
        }
        let (on_stage, before) = (self.compose(true).0, self.compose(false).0);
        self.set_palette(palette);
        self.fade_from(on_stage, &before, self.state.project.preset_fade);
        Ok(())
    }

    /// Also needed after an edit, because the scenes or the palette may have other colours then.
    fn set_palette(&mut self, palette: Option<PaletteId>) {
        let project = &self.state.project;
        let palette = palette.and_then(|id| project.palettes.iter().find(|p| p.id == id));
        let old = self.recolour.take();
        self.recolour =
            palette.map(|palette| Recolour::new(project, palette, || resting(project), old));
    }

    fn sync_beat(&mut self, master: MasterId) -> Result<(), String> {
        let moved = self.clocks.sync_beat(master)?;
        self.player.shift_beat(&self.state.project, master, moved);
        Ok(())
    }

    fn group_masters(&self) -> impl Iterator<Item = (MasterId, &[FixtureId], &[GroupId])> {
        let masters = self.state.project.masters.iter();
        masters.filter_map(|m| match &m.kind {
            MasterKind::Group { fixtures, groups } => Some((m.id, &fixtures[..], &groups[..])),
            _ => None,
        })
    }

    fn check_group_master(&self, id: MasterId) -> Result<(), String> {
        if self.group_masters().any(|(master, ..)| master == id) {
            Ok(())
        } else {
            Err("That group master is no longer in the project.".into())
        }
    }

    /// The part of the light each fixture may give, after every master. A zone is here when masters
    /// have the zone without the rest of its light.
    fn master_levels(&self) -> BTreeMap<FixtureId, f32> {
        let held = |id| self.held_masters.get(&id).copied();
        let grand = if self.blackout {
            0.0
        } else {
            held(MAIN_MASTER).unwrap_or(self.grand_master)
        };
        let project = &self.state.project;
        let mut levels: BTreeMap<_, _> = project.fixtures.iter().map(|f| (f.id, grand)).collect();
        for (id, fixtures, groups) in self.group_masters() {
            let value = held(id).or(self.group_masters.get(&id).copied());
            let mut zones = BTreeSet::new();
            let members: BTreeSet<_> = project.members(fixtures, groups).into_iter().collect();
            for fixture in &members {
                match levels.get_mut(fixture) {
                    Some(level) if zone_of(*fixture).is_none() => *level *= value.unwrap_or(1.0),
                    _ => {
                        zones.insert(*fixture);
                    }
                }
            }
            for zone in zones
                .into_iter()
                .filter(|zone| !members.contains(&fixture_of(*zone)))
            {
                *levels.entry(zone).or_insert(1.0) *= value.unwrap_or(1.0);
            }
        }
        levels
    }

    /// Fades whatever the last edit changed, starting from what was on stage.
    fn fade_from(&mut self, mut on_stage: Frame, before: &Frame, length: Time) {
        let after = self.compose(false).0;
        on_stage.retain(|id, values| {
            values.retain(|a, _| {
                let value = |frame: &Frame| frame.get(id).and_then(|v| v.get(a)).copied();
                value(before) != value(&after)
            });
            !values.is_empty()
        });
        for fade in &mut self.fades {
            for (id, values) in &mut fade.from {
                if let Some(changed) = on_stage.get(id) {
                    values.retain(|attribute, _| !changed.contains_key(attribute));
                }
            }
        }
        let passed = Passed::default();
        if passed.of(length) < 1.0 {
            self.fades.push(LiveFade {
                from: on_stage,
                passed,
                length,
            });
        }
    }

    /// A value set by hand is there at once, even while a preset fades in.
    fn skip_fades(&mut self, fixtures: &BTreeSet<FixtureId>, values: &Values) {
        for fade in &mut self.fades {
            let from = fade.from.iter_mut();
            let from = from.filter(|(id, _)| is_among(**id, fixtures));
            for (_, from) in from {
                from.retain(|attribute, _| !values.contains_key(attribute));
            }
        }
    }

    /// What the show looks like before highlight and masters. Later layers win: defaults, scenes
    /// and timelines in the order they were started, then the programmer.
    fn compose(&self, with_fades: bool) -> (Frame, Sources) {
        let State {
            project,
            programmer,
        } = &self.state;
        let mut frame = resting(project);
        let mut sources = Sources::new();
        let (clocks, recolour) = (&self.clocks, self.recolour.as_ref());
        let known = Known {
            project,
            casts: &self.casts,
        };
        let mut next = 0;
        let timelines = self.timelines.running();
        let mut above: Vec<_> = timelines.map(|(started, t)| (started, Some(t))).collect();
        if self.visuals.shows() {
            above.push((self.visuals.started, None));
            above.sort_by_key(|(started, _)| *started);
        }
        for (started, timeline) in above {
            let earlier = next..started;
            self.player
                .render(&mut frame, &mut sources, known, clocks, recolour, earlier);
            match timeline {
                Some(timeline) => timeline.render(&mut frame, &mut sources, known, recolour),
                None => {
                    let look = self.visuals.render(&frame, self.palette_colours());
                    mark(&mut sources, &look, Source::Scene);
                    cover(&mut frame, look, self.visuals.level());
                }
            }
            next = started;
        }
        let later = next..u64::MAX;
        self.player
            .render(&mut frame, &mut sources, known, clocks, recolour, later);
        if !self.blind {
            let start = Origin::default();
            let origin = |key: EffectKey| self.origins.get(&key).unwrap_or(&start);
            let masters = Masters::default();
            let swaps = |preset: Option<PresetId>| recolour?.of_preset(preset?);
            let look = render_look(programmer, &frame, known, clocks, masters, origin, swaps);
            mark(&mut sources, &look, Source::Programmer);
            cover(&mut frame, look, 1.0);
        }
        for fade in self.fades.iter().filter(|_| with_fades) {
            let mix = fade.passed.of(fade.length);
            for (id, from) in &fade.from {
                let Some(values) = frame.get_mut(id) else {
                    continue;
                };
                for (attribute, from) in from {
                    if let Some(value) = values.get_mut(attribute) {
                        *value = blend(*attribute, *from, *value, mix);
                    }
                }
            }
        }
        (frame, sources)
    }

    /// The colours of the palette that is on.
    fn palette_colours(&self) -> Option<&[Rgb]> {
        let recolour = self.recolour.as_ref();
        recolour.map(|recolour| &recolour.palette().colours[..])
    }

    fn live_effects(&self) -> Vec<LiveEffect> {
        let start = Origin::default();
        let effects = self.state.programmer.effects.iter();
        effects
            .map(|effect| {
                let origin = self.origins.get(&(None, effect.id)).unwrap_or(&start);
                let cast = self.casts.of(effect, &self.state.project);
                let masters = Masters::default();
                LiveEffect {
                    effect: effect.id,
                    cycles: cycles(effect, &self.clocks, origin, masters),
                    places: places(effect, &cast.0, &self.clocks, origin, masters),
                    beat: loop_beat(effect, &self.clocks, origin, masters),
                }
            })
            .collect()
    }

    /// Builds one frame: the show, then held values, highlight and masters.
    pub fn render(&self) -> Rendered {
        let (mut looks, mut sources) = self.compose(true);
        for (_, fixtures, values) in &self.held_values {
            let mut layer = Layer::new(&looks);
            for id in fixtures {
                layer.set_all(*id, values);
            }
            let held = layer.finish();
            mark(&mut sources, &held, Source::Held);
            cover(&mut looks, held, 1.0);
        }
        let masters = self.master_levels();
        let mut rendered = Rendered {
            scenes: self.player.live(&self.state.project, &self.clocks),
            effects: self.live_effects(),
            beats: self.clocks.live(),
            timelines: self.timelines.live(),
            visuals: self.visuals.live(self.palette_colours()),
            ..Rendered::default()
        };
        let mut lasers = Vec::new();
        for fixture in &self.state.project.fixtures {
            let Some(mode) = self.state.project.mode_of(fixture) else {
                continue;
            };
            if self.state.project.zone_count(fixture) > 0 {
                self.render_zones(fixture, mode, &mut looks, &sources, &masters, &mut rendered);
                continue;
            }
            let mut values = looks.remove(&fixture.id).unwrap_or_default();
            if self.highlight.contains(&fixture.id) {
                mode.highlight(&mut values);
            }
            let mut master = masters.get(&fixture.id).copied().unwrap_or(1.0);
            let highlighting = !self.highlight.is_empty();
            if self.lowlight && highlighting && !self.highlight.contains(&fixture.id) {
                master *= LOWLIGHT;
            }
            if !mode.has(Attribute::Dimmer) {
                master *= values.remove(&Attribute::Dimmer).unwrap_or(1.0);
            }
            if let Some(limits) = fixture.limits {
                master = if self.lasers {
                    master * limits.brightness
                } else {
                    0.0
                };
            }
            let mut seen = live(fixture.id, mode, &values, master);
            let encode = |mut values: Values, master: f32| {
                mode.apply_master(&mut values, master);
                fixture.orientation.apply(&mut values);
                let mut bytes = mode.encode(&values);
                if let Some(limits) = &fixture.limits {
                    mode.limit(&mut bytes, limits);
                    if master <= 0.0 {
                        mode.switch_off(&mut bytes);
                    }
                }
                bytes
            };
            if fixture.limits.is_some() {
                rendered.lasers.push(LaserSlots {
                    universe: fixture.universe,
                    start: usize::from(fixture.address) - 1,
                    off: encode(values.clone(), 0.0),
                });
            }
            let bytes = encode(values, master);
            if fixture.limits.is_some() && mode.is_switched_off(&bytes) {
                seen.intensity = 0.0;
            }
            rendered.fixtures.push(seen);

            let universe = rendered
                .universes
                .entry(fixture.universe)
                .or_insert([0; UNIVERSE_SIZE as usize]);
            let start = usize::from(fixture.address) - 1;
            if fixture.limits.is_some() {
                lasers.push((fixture.universe, start, bytes));
            } else {
                universe[start..start + bytes.len()].copy_from_slice(&bytes);
            }

            let highlighted = self.highlight.contains(&fixture.id);
            let marks = sources.get(&fixture.id);
            let universe = rendered.sources.entry(fixture.universe);
            let slots = &mut universe.or_insert([0; UNIVERSE_SIZE as usize])[start..];
            for (slot, channel) in slots.iter_mut().zip(&mode.channels) {
                let source = source_of(channel, marks);
                let held = highlighted.then_some(Source::Held);
                *slot = held.or(source).map_or(0, |source| source as u8);
            }
        }
        if let Some(trial) = &self.trial {
            trial.render(&self.state.project, &masters, &mut rendered);
        }
        // Lasers go last, so that no other light on the same addresses can change them.
        for (universe, start, bytes) in lasers {
            if let Some(universe) = rendered.universes.get_mut(&universe) {
                universe[start..start + bytes.len()].copy_from_slice(&bytes);
            }
        }
        rendered
    }

    /// Adds a light with zones to the frame. The other lights stay as fast and simple as they are.
    fn render_zones(
        &self,
        fixture: &Fixture,
        mode: &Mode,
        looks: &mut Frame,
        sources: &Sources,
        masters: &BTreeMap<FixtureId, f32>,
        rendered: &mut Rendered,
    ) {
        let ids: Vec<_> = (1..=mode.zone_count())
            .map(|zone| zone_id(fixture.id, zone))
            .collect();
        let is_lit = |id: &FixtureId| is_among(*id, &self.highlight);
        let any_lit = ids.iter().any(is_lit);
        let mut light = looks.remove(&fixture.id).unwrap_or_default();
        let zones = ids.iter().map(|id| looks.remove(id).unwrap_or_default());
        let mut zones: Vec<_> = zones.collect();
        for (id, values) in ids.iter().zip(&mut zones).filter(|(id, _)| is_lit(id)) {
            mode.highlight_in(zone_of(*id), values);
        }
        if any_lit {
            // The zones that are highlighted need an open shutter too.
            let mut all = light.clone();
            mode.highlight_in(None, &mut all);
            let whole = self.highlight.contains(&fixture.id);
            let gives_light =
                |a: Attribute| a.is_colour() || a.is_filter() || a == Attribute::Dimmer;
            all.retain(|a, _| whole || !gives_light(*a));
            light.extend(all);
        }

        let level = |id: &FixtureId, lit: bool| {
            let level = masters.get(id).copied().unwrap_or(1.0);
            if self.lowlight && !self.highlight.is_empty() && !lit {
                level * LOWLIGHT
            } else {
                level
            }
        };
        let levels: Vec<_> = ids.iter().map(|id| level(id, is_lit(id))).collect();
        // Lowlight is already in the zones, and only what is in no zone still needs it.
        let master = masters.get(&fixture.id).copied().unwrap_or(1.0);
        let rest =
            level(&fixture.id, self.highlight.contains(&fixture.id)) / master.max(f32::EPSILON);
        if let Some(dimmer) = light.get_mut(&Attribute::Dimmer) {
            *dimmer *= rest.min(1.0);
        }
        rendered.fixtures.push(live_zones(
            fixture.id, mode, &light, &zones, master, &levels,
        ));

        mode.settle(&mut light, &mut zones, master, &levels);
        for values in zones.iter_mut().chain([&mut light]) {
            fixture.orientation.apply(values);
        }
        let bytes = mode.encode_zones(&light, &zones);
        let start = usize::from(fixture.address) - 1;
        let universe = rendered.universes.entry(fixture.universe);
        let universe = universe.or_insert([0; UNIVERSE_SIZE as usize]);
        universe[start..start + bytes.len()].copy_from_slice(&bytes);

        let universe = rendered.sources.entry(fixture.universe);
        let slots = &mut universe.or_insert([0; UNIVERSE_SIZE as usize])[start..];
        for (slot, channel) in slots.iter_mut().zip(&mode.channels) {
            let zone = channel.pixel.and_then(|pixel| ids.get(usize::from(pixel)));
            let source = match zone {
                Some(zone) => source_of(channel, sources.get(zone)),
                // The zones decide about a dimmer that they share.
                None if channel.attribute == Attribute::Dimmer => {
                    let all = ids.iter().chain([&fixture.id]);
                    all.filter_map(|id| source_of(channel, sources.get(id)))
                        .max()
                }
                None => source_of(channel, sources.get(&fixture.id)),
            };
            let held = zone.map_or(any_lit, is_lit).then_some(Source::Held);
            *slot = held.or(source).map_or(0, |source| source as u8);
        }
    }
}

/// Every light and zone at its defaults, with everything that can be set on it.
fn resting(project: &Project) -> Frame {
    let mut frame = Frame::new();
    for fixture in &project.fixtures {
        if let Some(parts) = project.parts_of(fixture) {
            let zones = parts.zones.into_iter().zip(1..);
            frame.extend(zones.map(|(values, zone)| (zone_id(fixture.id, zone), values)));
            frame.insert(fixture.id, parts.rest);
        }
    }
    frame
}

/// The last source to set anything that a channel does.
fn source_of(channel: &Channel, marks: Option<&BTreeMap<Attribute, Source>>) -> Option<Source> {
    let levels = channel.ranges.iter().filter_map(|r| r.level.as_ref());
    let does = levels.map(|l| l.attribute).chain([channel.attribute]);
    does.filter_map(|a| marks?.get(&a).copied()).max()
}

/// Everything that a scene sets in any of its steps, for each zone by itself.
fn reach_of_scene(
    known: Known,
    clocks: &Clocks,
    recolour: Option<&Recolour>,
    id: SceneId,
) -> Reach {
    let swaps = recolour.and_then(|r| r.of_scene(id));
    let scene = known.project.scene(id);
    let steps = scene.map(|s| &s.steps[..]).unwrap_or_default();
    let resting = resting(known.project);
    let mut reach = Reach::new();
    let start = Origin::default();
    for step in steps {
        let masters = Masters::default();
        let look = render_look(
            &step.look,
            &resting,
            known,
            clocks,
            masters,
            |_| &start,
            |_| swaps,
        );
        for (id, values) in look {
            reach.entry(id).or_default().extend(values.into_keys());
        }
    }
    reach
}

fn place_of(fixture: &Fixture) -> (u16, u16, usize) {
    (fixture.universe, fixture.address, fixture.mode)
}

/// True if a laser was removed, or got another address or mode. The real laser does not know that
/// yet, so all of them go off until someone has looked.
fn moves_a_laser(before: &Project, after: &Project) -> bool {
    let place = place_of;
    before
        .fixtures
        .iter()
        .filter(|old| old.limits.is_some())
        .any(|old| {
            let new = after.fixture(old.id);
            !new.is_some_and(|new| {
                place(new) == place(old) && new.profile_id == old.profile_id && new.limits.is_some()
            })
        })
}

fn live(id: FixtureId, mode: &Mode, values: &Values, master: f32) -> LiveFixture {
    let get = |a| values.get(&a).copied();
    let light = get(Attribute::Dimmer).unwrap_or(1.0) * get(Attribute::Shutter).unwrap_or(1.0);
    LiveFixture {
        id,
        colour: mode.colour(values),
        intensity: light * master,
        pan: get(Attribute::Pan),
        tilt: get(Attribute::Tilt),
        strobe: get(Attribute::Strobe).unwrap_or(0.0),
        gobo: get(Attribute::Gobo),
        zones: Vec::new(),
    }
}

/// What each zone looks like, and all of them together: the brightest one, in the average colour.
fn live_zones(
    id: FixtureId,
    mode: &Mode,
    light: &Values,
    zones: &[Values],
    master: f32,
    masters: &[f32],
) -> LiveFixture {
    let get = |values: &Values, a| values.get(&a).copied();
    let part = |pixel: Option<u16>, values: &Values, master: f32| {
        let shared = |a| get(values, a).or(get(light, a));
        let open = get(values, Attribute::Shutter).unwrap_or(1.0)
            * get(light, Attribute::Shutter)
                .filter(|_| pixel.is_some())
                .unwrap_or(1.0);
        LiveZone {
            colour: mode.colour_in(pixel, values),
            intensity: get(values, Attribute::Dimmer).unwrap_or(0.0) * open * master,
            strobe: shared(Attribute::Strobe).unwrap_or(0.0),
        }
    };
    let parts = zones.iter().zip(masters).zip(0..);
    let parts: Vec<_> = parts
        .map(|((values, own), pixel)| part(Some(pixel), values, master * own))
        .collect();
    let rest = part(None, light, master);
    let all = || parts.iter().chain([&rest]);
    let sum: f32 = all().map(|p| p.intensity).sum();
    let brightest = all().max_by(|a, b| a.intensity.total_cmp(&b.intensity));
    let any = |a| get(light, a).or(zones.iter().find_map(|values| get(values, a)));
    LiveFixture {
        id,
        colour: if sum > 0.0 {
            std::array::from_fn(|i| all().map(|p| p.colour[i] * p.intensity).sum::<f32>() / sum)
        } else {
            parts.first().map_or([0.0; 3], |p| p.colour)
        },
        intensity: brightest.map_or(0.0, |p| p.intensity),
        pan: any(Attribute::Pan),
        tilt: any(Attribute::Tilt),
        strobe: brightest.map_or(0.0, |p| p.strobe),
        gobo: any(Attribute::Gobo),
        zones: parts,
    }
}

impl State {
    fn set_values(&mut self, id: FixtureId, values: &Values) {
        let Some(fixture) = self.project.light_of(id) else {
            return;
        };
        let zoned = self.project.zone_count(fixture) > 0;
        let known = self.project.resting(id).unwrap_or_default();
        let mode = self.project.mode_of(fixture);
        let has = |a| known.contains_key(&a) && (zoned || mode.is_some_and(|mode| mode.has(a)));
        let values = values.iter().filter(|(a, _)| has(**a));
        let values: Values = values.map(|(a, v)| (*a, v.clamp(0.0, 1.0))).collect();
        self.programmer.put(id, values);
    }

    pub fn edit(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Patch {
                profile,
                mode,
                name,
                count,
                place,
            } => self.patch(*profile, mode, name.trim(), count, place)?,
            Command::ReaddressAll { fixtures, place } => self.readdress(&fixtures, place)?,
            Command::Rename { fixtures, name } => self.rename(&fixtures, &name)?,
            Command::SetMode { fixtures, mode } => self.set_mode(&fixtures, mode)?,
            Command::Adjust { from, profile } => self.adjust(&from, *profile)?,
            Command::SetOrientation {
                fixtures,
                orientation,
            } => self.set_orientation(&fixtures, orientation)?,
            Command::SetFolder { fixtures, folder } => self.set_folder(&fixtures, &folder)?,
            Command::PlaceFixtures { positions } => self.place_on_stage(&positions)?,
            Command::SetSize { fixtures, size, .. } => self.set_size(&fixtures, size)?,
            Command::Unpatch { mut fixtures } => {
                // One zone cannot go without its light.
                fixtures.retain(|id| zone_of(*id).is_none());
                self.project.fixtures.retain(|f| !fixtures.contains(&f.id));
                self.forget_fixtures(&fixtures);
                let project = &mut self.project;
                let used: BTreeSet<_> = project.fixtures.iter().map(|f| &f.profile_id).collect();
                project.profiles.retain(|p| used.contains(&p.id));
            }
            Command::Readdress {
                fixture,
                universe,
                address,
            } => {
                let fixture = self
                    .project
                    .fixtures
                    .iter_mut()
                    .find(|f| f.id == fixture)
                    .ok_or("That fixture is no longer in the project.")?;
                fixture.universe = universe;
                fixture.address = address;
                self.project.validate().map_err(|e| e.to_string())?;
            }
            Command::MoveAddresses { fixtures, by } => self.move_addresses(&fixtures, by)?,
            Command::MoveFixtures { fixtures, dx, dy } => {
                for f in &mut self.project.fixtures {
                    if fixtures.contains(&f.id) {
                        f.x += dx;
                        f.y += dy;
                    }
                }
            }
            Command::SetValues {
                fixtures, values, ..
            } => {
                for id in fixtures {
                    self.set_values(id, &values);
                }
            }
            Command::SetEach { values, .. } => {
                for (id, values) in values {
                    self.set_values(id, &values);
                }
            }
            Command::ClearProgrammer => self.programmer = Look::default(),
            Command::SetControls { controls } => {
                controls.validate().map_err(|e| e.to_string())?;
                for page in &mut self.project.touch_pages {
                    page.keep_layers(&controls.layers);
                }
                self.project.controls = controls;
            }
            Command::AddLooks { looks, lane } => {
                self.add_looks(looks)?;
                if let Some(lane) = lane {
                    self.add_lane(lane)?;
                }
            }
            Command::SavePalette { palette, .. } => self.save_palette(palette)?,
            Command::DeletePalette { palette } => self.delete_palette(palette),
            Command::SaveTouchPage { page, .. } => self.save_touch_page(page)?,
            Command::DeleteTouchPage { page } => self.delete_touch_page(page),
            Command::SaveGroup { group } => self.save_group(group)?,
            Command::DeleteGroup { group } => self.delete_group(group),
            Command::SaveMaster { master } => self.save_master(master)?,
            Command::DeleteMaster { master } => self.delete_master(master),
            Command::SavePreset { preset, .. } => self.save_preset(preset)?,
            Command::RecordPreset {
                preset,
                fixtures,
                attributes,
            } => self.record_preset(preset, &fixtures, &attributes)?,
            Command::DeletePreset { preset } => self.delete_preset(preset),
            Command::SetPresetFade { fade } => self.project.preset_fade = fade,
            Command::CreateScene {
                name,
                folder,
                attributes,
                ..
            } => self.create_scene(name, folder, &attributes)?,
            Command::SaveScene { scene } => self.save_scene(scene)?,
            Command::DeleteScene { scene } => self.delete_scene(scene),
            Command::ArrangeScenes { scenes } => self.arrange_scenes(scenes)?,
            Command::SetSceneSettings { scene, settings } => {
                self.scene_mut(scene)?.settings = settings;
            }
            Command::AddStep {
                scene,
                after,
                timing,
                ..
            } => self.add_step(scene, after, timing)?,
            Command::StoreStep {
                scene, step, merge, ..
            } => self.store_step(scene, step, merge)?,
            Command::SetStepTiming {
                scene,
                step,
                timing,
            } => self.step_mut(scene, step)?.timing = timing,
            Command::MoveStep { scene, step, to } => self.move_step(scene, step, to)?,
            Command::DuplicateStep { scene, step } => self.duplicate_step(scene, step)?,
            Command::DeleteStep { scene, step } => self.delete_step(scene, step)?,
            Command::CreateTimeline { name } => self.create_timeline(name),
            Command::DuplicateTimeline { timeline, name } => {
                self.duplicate_timeline(timeline, name)?;
            }
            Command::SetTimelineSettings { timeline, settings } => {
                self.timeline_mut(timeline)?.settings = settings;
                self.check_timeline(timeline)?;
            }
            Command::DeleteTimeline { timeline } => self.delete_timeline(timeline),
            Command::SaveLane { timeline, lane, to } => self.save_lane(timeline, lane, to)?,
            Command::MoveLane { timeline, lane, to } => self.move_lane(timeline, lane, to)?,
            Command::DeleteLane { timeline, lane } => self.delete_lane(timeline, lane)?,
            Command::SaveClips {
                timeline,
                clips,
                media,
                ..
            } => self.save_clips(timeline, clips, media)?,
            Command::SplitClips {
                timeline,
                clips,
                at_ms,
            } => self.split_clips(timeline, &clips, at_ms)?,
            Command::DeleteClips { timeline, clips } => self.delete_clips(timeline, &clips)?,
            Command::LoadStep { scene, step } => self.load_step(scene, step)?,
            Command::UsePreset { preset, fixtures } => self.use_preset(preset, fixtures)?,
            Command::ReleasePreset { preset } => {
                self.programmer.presets.retain(|u| u.preset != preset);
            }
            Command::SaveEffect {
                effect,
                step,
                replace,
                ..
            } => self.save_effect(effect, step, replace)?,
            Command::DeleteEffect { effect, step } => self.delete_effect(effect, step)?,
            Command::SetEffects { effects, step, .. } => self.set_effects(effects, step)?,
            Command::ReleaseProgrammer { fixtures, .. } => self.release_programmer(&fixtures),
            Command::SetGrandMaster { .. }
            | Command::SetBlackout { .. }
            | Command::SetHighlight { .. }
            | Command::SetTrial { .. }
            | Command::SetLowlight { .. }
            | Command::Undo
            | Command::Redo
            | Command::Go { .. }
            | Command::Next { .. }
            | Command::SetNextStep { .. }
            | Command::Pause { .. }
            | Command::Stop { .. }
            | Command::StopAll
            | Command::SetSceneLevel { .. }
            | Command::PlayEffectsFrom { .. }
            | Command::HoldValues { .. }
            | Command::ReleaseValues { .. }
            | Command::SetVisuals { .. }
            | Command::SetBlind { .. }
            | Command::UsePalette { .. }
            | Command::SetGroupMaster { .. }
            | Command::HoldMaster { .. }
            | Command::SetSpeed { .. }
            | Command::SetTempo { .. }
            | Command::ScaleTempo { .. }
            | Command::TapTempo { .. }
            | Command::SyncBeat { .. }
            | Command::PlayTimeline { .. }
            | Command::PauseTimeline
            | Command::SeekTimeline { .. }
            | Command::StopTimeline
            | Command::SetLasers { .. }
            | Command::SetLimits { .. } => unreachable!("handled in Show::apply"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Attribute::*;

    fn patch(show: &mut Show, id: &str, count: u16, address: Option<u16>) -> Result<(), String> {
        let profile = hertz_fixtures::builtin()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        show.apply(Command::Patch {
            profile: Box::new(profile),
            mode: 0,
            name: "Par".into(),
            count,
            place: Place {
                universe: 1,
                address,
                gap: 0,
                overflow: false,
            },
        })
    }

    fn set(show: &mut Show, id: FixtureId, values: &[(Attribute, f32)], gesture: u64) {
        show.apply(Command::SetValues {
            fixtures: [id].into(),
            values: values.iter().copied().collect(),
            gesture,
        })
        .unwrap();
    }

    fn channels(show: &Show, range: std::ops::Range<usize>) -> Vec<u8> {
        show.render().universes[&1][range].to_vec()
    }

    #[test]
    fn values_reach_the_patched_channels() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 2, Some(10)).unwrap();
        set(&mut show, 2, &[(Red, 1.0), (Blue, 0.5), (Dimmer, 1.0)], 1);
        assert_eq!(channels(&show, 9..15), [0, 0, 0, 255, 0, 128]);
        assert_eq!(show.project().fixtures[1].name, "Par 2");
    }

    #[test]
    fn lights_continue_in_the_next_universe_with_gaps() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 3, Some(1)).unwrap();
        let place = Place {
            universe: 1,
            address: Some(505),
            gap: 2,
            overflow: true,
        };
        let fixtures = vec![3, 1, 2];
        show.apply(Command::ReaddressAll { fixtures, place })
            .unwrap();
        let at = |show: &Show| {
            let fixtures = &show.project().fixtures;
            let place = fixtures.iter().map(|f| (f.id, f.universe, f.address));
            place.collect::<Vec<_>>()
        };
        assert_eq!(at(&show), [(1, 1, 510), (2, 2, 1), (3, 1, 505)]);
        // Free addresses are found again, also those that the lights leave themselves.
        let place = Place {
            address: None,
            ..place
        };
        let fixtures = vec![1, 2, 3];
        show.apply(Command::ReaddressAll { fixtures, place })
            .unwrap();
        assert_eq!(at(&show), [(1, 1, 1), (2, 1, 6), (3, 1, 11)]);
    }

    #[test]
    fn a_light_hung_upside_down_moves_the_other_way() {
        let mut show = Show::default();
        patch(&mut show, "generic/moving-head-rgbw", 1, Some(1)).unwrap();
        set(&mut show, 1, &[(Pan, 1.0), (Tilt, 0.25)], 1);
        let orientation = Orientation {
            swap: true,
            invert_pan: true,
            invert_tilt: false,
        };
        show.apply(Command::SetOrientation {
            fixtures: vec![1],
            orientation,
        })
        .unwrap();
        assert_eq!(channels(&show, 0..4), [191, 255, 255, 255]);
        assert_eq!(show.render().fixtures[0].pan, Some(1.0));
    }

    #[test]
    fn a_colour_preset_holds_the_whole_colour() {
        let mut show = Show::default();
        patch(&mut show, "generic/dimmer-rgb", 1, Some(1)).unwrap();
        // Red was left at its default, which is full behind a dimmer.
        set(&mut show, 1, &[(Green, 0.0), (Blue, 0.0)], 1);
        let kind = PresetKind::Values {
            values: Values::new(),
            own: BTreeMap::new(),
        };
        let preset = Preset {
            id: 0,
            name: "Red".into(),
            page: 0,
            slot: 0,
            fade: None,
            kind,
        };
        show.apply(Command::RecordPreset {
            preset,
            fixtures: vec![1],
            attributes: [Red, Green, Blue].into(),
        })
        .unwrap();
        let saved = show.project().preset(1).unwrap().values_for(1);
        assert_eq!(saved, [(Red, 1.0), (Green, 0.0), (Blue, 0.0)].into());
    }

    #[test]
    fn free_address_skips_used_channels() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 1, Some(3)).unwrap();
        patch(&mut show, "generic/rgb", 1, None).unwrap();
        assert_eq!(show.project().fixtures[1].address, 6);
        assert!(show.snapshot().conflicts.is_empty());
        patch(&mut show, "generic/rgb", 1, Some(5)).unwrap();
        assert_eq!(show.snapshot().conflicts, [1, 2, 3].into());
    }

    #[test]
    fn refused_commands_change_nothing() {
        let mut show = Show::default();
        assert!(patch(&mut show, "generic/rgb", 1, Some(511)).is_err());
        assert!(patch(&mut show, "generic/rgb", 171, None).is_err());
        assert!(patch(&mut show, "generic/rgb", 1, Some(0)).is_err());
        patch(&mut show, "generic/rgb", 1, Some(510)).unwrap();
        assert!(show
            .apply(Command::Readdress {
                fixture: 1,
                universe: 1,
                address: 511
            })
            .is_err());
        assert_eq!(show.project().fixtures[0].address, 510);
    }

    #[test]
    fn masters_scale_dimmers_or_colours_but_never_position() {
        let mut show = Show::default();
        patch(&mut show, "generic/moving-head-rgbw", 1, Some(1)).unwrap();
        patch(&mut show, "generic/rgb", 1, Some(10)).unwrap();
        set(&mut show, 1, &[(Dimmer, 1.0), (Red, 1.0), (Pan, 0.25)], 1);
        set(&mut show, 2, &[(Red, 1.0)], 2);
        show.apply(Command::SetGrandMaster { value: 0.5 }).unwrap();
        // Pan 0.25 and tilt 0.5 as 16-bit values, then dimmer and colours.
        assert_eq!(
            channels(&show, 0..12),
            [0x40, 0x00, 0x80, 0x00, 128, 255, 255, 255, 0, 128, 0, 0]
        );
        show.apply(Command::SetHighlight {
            fixtures: [2].into(),
        })
        .unwrap();
        show.apply(Command::SetBlackout { on: true }).unwrap();
        assert_eq!(
            channels(&show, 0..12),
            [0x40, 0x00, 0x80, 0x00, 0, 255, 255, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn one_fader_drag_is_one_undo_step() {
        let mut show = Show::default();
        patch(&mut show, "generic/dimmer", 1, None).unwrap();
        for value in [0.1, 0.5, 1.0] {
            set(&mut show, 1, &[(Dimmer, value)], 7);
        }
        set(&mut show, 1, &[(Dimmer, 0.2)], 8);
        assert_eq!(channels(&show, 0..1), [51]);
        show.apply(Command::Undo).unwrap();
        assert_eq!(channels(&show, 0..1), [255]);
        show.apply(Command::Undo).unwrap();
        assert_eq!(channels(&show, 0..1), [0]);
        show.apply(Command::Redo).unwrap();
        assert_eq!(channels(&show, 0..1), [255]);
    }

    #[test]
    fn removing_a_fixture_can_be_undone_and_tracks_unsaved_work() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 1, None).unwrap();
        show.mark_saved(show.project().clone());
        assert!(!show.snapshot().unsaved);
        show.apply(Command::Unpatch {
            fixtures: [1].into(),
        })
        .unwrap();
        assert!(show.project().profiles.is_empty() && show.snapshot().unsaved);
        show.apply(Command::Undo).unwrap();
        assert!(!show.snapshot().unsaved);
    }
}
