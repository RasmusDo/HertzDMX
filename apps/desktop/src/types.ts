// These mirror the Rust types in crates/hertz-model and crates/hertz-engine.

export type Attribute =
  | "dimmer" | "shutter" | "strobe"
  | "red" | "green" | "blue" | "white" | "warmWhite" | "coldWhite" | "amber" | "uv" | "lime" | "indigo"
  | "addCyan" | "addMagenta" | "addYellow"
  | "cyan" | "magenta" | "yellow" | "colourTemperature" | "colourWheel" | "colourWheel2" | "colourPreset"
  | "pan" | "tilt" | "pan2" | "tilt2" | "panRotation" | "tiltRotation" | "panTiltSpeed"
  | "zoom" | "zoom2" | "focus" | "iris" | "frost"
  | "gobo" | "gobo2" | "goboRotation" | "goboRotation2" | "prism" | "prismRotation"
  | "effect" | "effectSpeed" | "soundSensitivity" | "fog" | "control" | "unused"
  | `other${number}`;

/** A copy of a show on this computer. */
export interface Backup {
  id: string;
  /** In milliseconds since 1970. */
  time: number;
  /** Null if the show was never saved. */
  path: string | null;
}

export type Values = Partial<Record<Attribute, number>>;

export interface Range {
  /** 0 to 255. */
  from: number;
  to: number;
  label?: string;
  level?: { attribute: Attribute; start: number; end: number };
  /** "#rrggbb", two for a split colour. */
  colours?: string[];
  gobo?: string;
  /** Flashes a second at the start and at the end, if the manual says so. */
  hertz?: [number, number];
  /** The light moves by itself here, so no limit on its size or position can hold. */
  moves?: boolean;
}

export interface Channel {
  attribute: Attribute;
  /** 0 for a normal channel, 1 and 2 for the extra bytes of 16 and 24-bit values. */
  fine: number;
  default: number;
  label?: string;
  highlight?: number;
  /** Angle at 0.0 and at 1.0. */
  degrees?: [number, number];
  pixel?: number;
  ranges?: Range[];
  alternatives?: { slot: number; from: number; to: number; channel: Channel }[];
}

export interface Mode {
  name: string;
  /** One entry per DMX slot, in order. */
  channels: Channel[];
  /** The zones of the light. */
  pixels?: Pixel[];
}

export interface Pixel {
  label: string;
  /** Its middle. Only the places compared to each other matter. */
  x: number;
  y: number;
  /** 1 without it. */
  width?: number;
  height?: number;
  /** The dimmer of the whole light does not reach it. */
  apart?: boolean;
}

/** Shows a changed mode on one real light without saving it. */
export interface Trial {
  fixture: number;
  mode: Mode;
  /** Lights up one zone, from 1, or everything with 0. Without it, dimmers are open and colors are off. */
  zone: number | null;
  /** Channels by their place in the mode, with a value from 0 to 255. */
  levels: [slot: number, level: number][];
}

export interface FixtureProfile {
  id: string;
  manufacturer: string;
  name: string;
  aliases?: string[];
  categories?: string[];
  modes: Mode[];
  source?: { library: string; licence?: string; version?: string; url?: string; authors?: string[] };
}

export interface ModeSummary { name: string; channels: number }

/** A fixture in the library, without its channels. */
export interface FixtureSummary {
  id: string;
  manufacturer: string;
  name: string;
  aliases: string[];
  categories: string[];
  modes: ModeSummary[];
  source: FixtureProfile["source"] | null;
  own: boolean;
}

export interface Imported { added: FixtureSummary[]; errors: string[] }

/** A fixture that can be downloaded from GDTF Share. */
export interface ShareFixture {
  revisionId: number;
  /** The ID it gets in the library. */
  id: string;
  manufacturer: string;
  name: string;
  revision: string;
  /** Always show this in lists. GDTF Share asks for it. */
  uploader: "manufacturer" | "user";
  creator: string;
  rating: number | null;
  modified: number;
  modes: ModeSummary[];
}

export interface Fixture {
  id: number;
  name: string;
  profileId: string;
  mode: number;
  universe: number;
  address: number;
  x: number;
  y: number;
  /** How large it is drawn on the stage, where 1 is normal. */
  size: number;
  orientation: Orientation;
  /** Where it is listed. Empty is the top of the list. */
  folder: string;
  /** Only lasers have limits. */
  limits?: LaserLimits;
}

/** Values from 0 to 1 as they are sent to the laser, after its orientation. */
export interface LaserLimits {
  size: number;
  sizeDirection: "unknown" | "higherIsLarger" | "higherIsSmaller";
  brightness: number;
  /** Lowest and highest. */
  pan: [number, number];
  tilt: [number, number];
  /** Allows programs and movements of the laser itself, which ignore the size and the area. */
  programs: boolean;
}

export interface Orientation { invertPan: boolean; invertTilt: boolean; swap: boolean }

export type Time = { unit: "ms" | "beats"; value: number };
export type Wait = Time | { unit: "user" };

export interface Effect {
  /** 0 creates a new effect. */
  id: number;
  /** Lights and zones. */
  fixtures: number[];
  groups: number[];
  /** Every zone takes a step of its own. Without it, the zones of one light move together. */
  zones: boolean;
  /** Degrees. A spread of 360 divides one cycle over the steps of the pattern. */
  phase: { start: number; spread: number };
  pattern: Pattern;
  beatMaster: number | null;
  speedMaster: number | null;
  /** Without it, the effect plays all the time. */
  during?: During;
  muted?: boolean;
  kind: EffectKind;
}

/** The way over the stage as it is seen from above, with the front at the bottom. `picked` is the order of the lights in the effect. */
export type Direction = "picked" | "together" | "right" | "left" | "front" | "back" | "out" | "in" | "diagonal" | "around" | "random" | "rows" | "spiral";
/** What a light does between its turns: go on at once, wait for the way back, or stay as it is until the end of the round. */
export type Turns = "onward" | "backAndForth" | "startOver";
/** Every light runs the pattern through its own zones. */
export interface Inside {
  /** Which lights start first when they do not all start together. */
  order: Direction;
  /** Degrees of one cycle, divided over the lights. */
  offset: number;
  /** Every second light runs the other way. */
  alternate: boolean;
}
export interface Pattern {
  direction: Direction;
  mirror: boolean;
  /** How many neighbouring steps become one. */
  together: number;
  /** Starts over after this many steps. 0 goes through all lights once. */
  repeat: number;
  /** Only for effects with `zones`. Without it, all zones are one large picture. */
  inside?: Inside;
  turns?: Turns;
}

/** The part of a loop in which an effect plays, in beats. */
export interface During {
  start: number;
  length: number;
  /** How long the loop is. */
  every: number;
  fadeIn: number;
  fadeOut: number;
  /** How strong it is at the start and at the end. */
  from: number;
  to: number;
}

/** Colors to use in effects, which copy them, or for all scenes while the palette is on. */
export interface Palette {
  /** 0 creates a new palette. */
  id: number;
  name: string;
  colours: [number, number, number][];
}

export interface EffectTemplate {
  name: string;
  kind: EffectKind;
}

export type EffectKind =
  | { type: "colour"; colours: [number, number, number][]; delay: Time; fade: Time; style?: "round" | "liquid" | "flames" }
  | { type: "curve"; curves: Curve[]; duration: Time; loop: boolean; blend: "replace" | "highest" | "relative"; random: Random | null }
  | { type: "position"; path: Path; duration: Time; relative: boolean; /** The outer lights move the furthest, away from each other. */ fan?: boolean };

/** Every `every`, other lights play the curve once. It replaces the phase and `loop`. */
export interface Random { every: Time; lights: number }

export interface Curve {
  attribute: Attribute;
  points: { x: number; y: number; line: Line }[];
}

/** From one curve point to the next. */
export type Line =
  | { type: "linear" | "smooth" | "hold" }
  | { type: "bezier"; from: [number, number]; to: [number, number] };

export interface Path {
  shape: { type: "circle" | "eight" | "square" } | { type: "points"; points: [number, number][] };
  size: [number, number];
  center: [number, number];
  rotation: number;
}

export interface PresetUse {
  preset: number;
  fixtures: number[];
}

export interface Look {
  values: Record<string, Values>;
  presets: PresetUse[];
  effects: Effect[];
}

export interface Preset {
  /** 0 creates a new preset. */
  id: number;
  name: string;
  page: number;
  slot: number;
  /** Empty uses the project's preset fade. */
  fade: Time | null;
  kind:
    | { type: "selection"; fixtures: number[]; groups: number[] }
    | { type: "values"; values: Values; own: Record<string, Values> }
    | { type: "look"; look: Look };
}

/** One step of one scene. */
export interface StepPlace { scene: number; step: number }

export interface SceneSettings {
  name: string;
  loop: boolean;
  fadeOut: Time;
  beatMaster: number | null;
  speedMaster: number | null;
  restartEffects: boolean;
  folder: string;
  /** The colors that a palette replaces, the main one first. Found in the scene without it, and none keeps its own colors. */
  colours?: [number, number, number][] | null;
}

export interface StepTiming {
  name: string;
  fade: Time;
  wait: Wait;
}

export interface Scene extends SceneSettings {
  id: number;
  steps: (StepTiming & { id: number; look: Look })[];
}

export interface TimelineSettings {
  name: string;
  /** Everything timed in beats follows this tempo while the timeline plays. */
  bpm: number;
  /** Where the beat grid starts. */
  firstBeatMs: number;
  loop: boolean;
  fadeOut: Time;
}

export interface Timeline extends TimelineSettings {
  id: number;
  /** The first lane is on top. */
  lanes: Lane[];
  clips: Clip[];
}

export interface Lane {
  /** 0 creates a new lane. */
  id: number;
  name: string;
  muted: boolean;
}

export interface Clip {
  /** 0 creates a new clip. */
  id: number;
  lane: number;
  startMs: number;
  lengthMs: number;
  /** How far into the scene or sound the clip begins. */
  offsetMs: number;
  content: ClipContent;
}

export type ClipContent =
  /** `timing` changes single steps for this clip only, where null keeps the timing of the scene. `speed` goes from 0 to 10. */
  | { type: "scene"; scene: number; timing: { step: number; fade: Time | null; wait: Wait | null }[]; opacity: Automation; speed: Automation }
  | { type: "audio"; media: string; volume: Automation };

/** Sorted by time, which counts from the start of the scene or sound. No points at all means 1. */
export type Automation = { atMs: number; value: number; line: Line }[];

/** A sound file in the project. Its ID is made from its contents. */
export interface MediaFile {
  id: string;
  name: string;
  size: number;
}

/** What `import_sound` returns. Pass `media` along with the first clip that uses it. */
export interface AddedSound {
  media: MediaFile;
  durationMs: number;
}

/** How many slices per second `waveform` can return. Each slice is two signed bytes, the lowest and the highest point. */
export type WaveformDetail = 200 | 40 | 5;

export interface SoundSettings {
  /** null for the sound card the system chooses. */
  device: string | null;
  volume: number;
  /** Makes the lights later. Below zero makes them earlier. */
  lightDelayMs: number;
}

export interface SoundDevice {
  id: string;
  name: string;
}

/** Sent as "sound-changed". */
export interface SoundStatus {
  /** The sound card in use, or null while no sound is needed. */
  device: string | null;
  error: string | null;
}

export interface MicrophoneSettings {
  /** Listens all the time, and not only while the lights react to the music. */
  on: boolean;
  /** null for the one the system uses. */
  device: string | null;
  /** The most flashes in a second when the music drops. 0 is none. */
  flashes: number;
}

export interface MicrophoneDevice {
  id: string;
  name: string;
}

export interface MicrophoneStatus {
  /** null while nothing listens. */
  device: string | null;
  error: string | null;
}

export interface SyncSettings {
  /** While this is off, Hertz stays invisible to the players. */
  on: boolean;
  /** null follows the master deck. */
  deck: number | null;
  /** Makes the lights later. Below zero makes them earlier. */
  lightDelayMs: number;
}

export interface AgentSettings {
  on: boolean;
  port: number;
  key: string;
  /** Flashes per second. */
  strobeLimit: number;
}

/** What an app needs to connect. */
export interface AgentSetup {
  settings: AgentSettings;
  program: string;
  args: string[];
}

/** Sent as "agents-changed". */
export interface AgentStatus {
  on: boolean;
  error: string | null;
  /** The newest first. */
  done: { time: number; agent: string | null; what: string }[];
}

/** Sent as "dj-changed". */
export interface SyncStatus {
  state: "off" | "searching" | "waiting" | "following" | "error";
  message: string;
  advice: string | null;
  /** The deck the tempo follows now. */
  following: number | null;
  decks: DeckStatus[];
}

export interface DeckStatus {
  number: number;
  name: string;
  playing: boolean;
  /** Sets the tempo of the mix. */
  master: boolean;
  /** null when the player does not say. */
  onAir: boolean | null;
  /** With the tempo slider. */
  bpm: number | null;
  /** 1 to 4, only while it plays. */
  beat: number | null;
  /** 1 without any change by the tempo slider, 0 while it stands still. */
  speed: number;
  track: DeckTrack | null;
  positionMs: number | null;
  lengthMs: number | null;
}

export interface DeckTrack {
  /** Its number in the rekordbox library. */
  id: number;
  /** Empty until the player has sent them, like the artist. */
  title: string;
  artist: string;
  /** The part of the track that plays now, such as "Chorus". */
  phrase: string | null;
  /** For `dj_track` and `dj_waveform`. Changes when they have something new, and is null while they have nothing. */
  version: number | null;
  /** Why there is no title. */
  problem: string | null;
}

/** What `dj_track` returns. `dj_waveform` returns red, green, blue and height for each slice, from 0 to 255. */
export interface TrackData {
  title: string;
  artist: string;
  lengthMs: number;
  /** When each beat comes, and its place in the bar from 1 to 4. */
  beats: [number, number][];
  phrases: { name: string; fromMs: number; toMs: number }[];
}

export interface Group {
  /** 0 creates a new group. */
  id: number;
  name: string;
  fixtures: number[];
  folder: string;
}

export interface Master {
  /** 0 creates a new master. In commands, 0 is the main speed, tempo or grand master. */
  id: number;
  name: string;
  kind: { type: "group"; fixtures: number[]; groups: number[] } | { type: "speed" } | { type: "beat" };
}

/** Buttons and faders that the user placed on the touch screen. */
export interface TouchPage {
  /** 0 creates a new page. */
  id: number;
  name: string;
  /** The last one is on top. */
  items: TouchItem[];
}

/** In cells of a page that is 16 wide and 9 high. */
export interface TouchItem {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
  /** Empty shows the name of what it controls. */
  label: string;
  /** null uses the normal color. */
  hue: number | null;
  content:
    /** A preset without lights is for the selected ones. */
    | { type: "control"; action: Action; button: Mapping["button"] }
    | { type: "stage" }
    | { type: "text" };
}

/** What a running scene is doing. */
export interface LiveScene {
  scene: number;
  step: number;
  nextStep: number | null;
  phase: "fadeIn" | "hold" | "waitForUser" | "end" | "fadeOut";
  paused: boolean;
  level: number;
  progress: number;
  remainingMs: number | null;
}

export interface LiveTimeline {
  timeline: number;
  positionMs: number;
  paused: boolean;
  /** It was stopped and its lights are disappearing. */
  fadingOut: boolean;
}

/** What the engine sends after a change. The project is null when it is still the same. */
export type Project = Snapshot["project"];

export type ShowUpdate = Omit<Snapshot, "project"> & { project: Snapshot["project"] | null };

export interface Snapshot {
  project: {
    version: number;
    profiles: FixtureProfile[];
    fixtures: Fixture[];
    groups: Group[];
    presets: Preset[];
    scenes: Scene[];
    timelines: Timeline[];
    media: MediaFile[];
    masters: Master[];
    palettes: Palette[];
    touchPages: TouchPage[];
    presetFade: Time;
    controls: ControlMap;
  };
  programmer: Record<string, Values>;
  programmerPresets: PresetUse[];
  programmerEffects: Effect[];
  blind: boolean;
  /** Whether the lights react to the music. */
  visuals: boolean;
  /** The palette that is on. */
  palette: number | null;
  /** What it does to the colors of each scene, as pairs of the old and the new one. */
  swaps: Record<string, [[number, number, number], [number, number, number]][]>;
  groupMasters: Record<string, number>;
  /** Masters held at a value. 0 is the grand master. */
  heldMasters: Record<string, number>;
  speeds: Record<string, number>;
  conflicts: number[];
  grandMaster: number;
  blackout: boolean;
  /** Whether lasers may give light. Off whenever a show opens. */
  lasers: boolean;
  highlight: number[];
  lowlight: boolean;
  canUndo: boolean;
  canRedo: boolean;
  unsaved: boolean;
}

export type MidiAddress =
  | { type: "note"; channel: number; note: number }
  | { type: "cc" | "cc14"; channel: number; controller: number }
  | { type: "pitchBend"; channel: number };

export type Control =
  /** `code` is `KeyboardEvent.code`, so it stays the same key on every keyboard language. */
  | { type: "key"; code: string }
  | { type: "midi"; device: string; address: MidiAddress; kind: { type: "button" | "fader" | "encoder"; steps?: string } };

export type Action =
  | { type: "blackout" | "grandMaster" | "clearProgrammer" | "undo" | "redo" | "blind" | "stopAll" | "pauseTimeline" | "visuals" }
  | { type: "level"; fixtures: number[]; groups: number[]; attribute: Attribute }
  | { type: "preset"; preset: number; fixtures: number[]; groups: number[] }
  | { type: "scene" | "nextStep" | "pauseScene" | "sceneLevel"; scene: number }
  | { type: "timeline"; timeline: number }
  | { type: "groupMaster" | "speed" | "tapTempo" | "syncBeat" | "doubleTempo" | "halfTempo"; master: number }
  /** 0 for the own colors of the scenes. */
  | { type: "palette"; palette: number }
  | { type: "layer"; layer: number };

export interface Mapping {
  id: number;
  /** null for a mapping that always works. */
  layer: number | null;
  control: Control;
  action: Action;
  button: "toggle" | "hold";
  low: number;
  high: number;
  pickup: boolean;
  feedback: { off: number; on: number; blink: boolean } | null;
}

export interface ControlMap {
  layers: { id: number; name: string }[];
  mappings: Mapping[];
}

export interface ControlStatus {
  devices: { device: string; port: string | null; error: string | null }[];
  ports: string[];
  /** Layers that are on. */
  layers: number[];
  learn: { type: "waiting" | "turnBack" } | { type: "learned"; control: Control } | null;
}

export interface LiveFixture {
  id: number;
  colour: [number, number, number];
  intensity: number;
  pan: number | null;
  tilt: number | null;
  /** 0 is steady light. Above that, slow to fast. */
  strobe: number;
  gobo: number | null;
  /** In the order of the pixels, for a light that has zones. */
  zones?: LiveZone[];
}

export type LiveZone = Pick<LiveFixture, "colour" | "intensity" | "strobe">;

export interface LiveFrame {
  fixtures: LiveFixture[];
  universes: Record<string, number[]>;
  /** One digit per channel: 0 default, 1 scene, 2 programmer, 3 highlight or a held button. */
  sources: Record<string, string>;
  /** Only outputs that are on, in the order of the settings. */
  outputs: OutputStatus[];
  scenes: LiveScene[];
  timelines: LiveTimeline[];
  /** Effects in the programmer. The fraction of `cycles` is how far the first light is into its round, before `phase.start`. */
  effects: { effect: number; cycles: number; /** Only for random effects: how far each light or zone is along the curve. 1 waits for its turn. */ places: number[]; /** Only for effects with `during`: how many beats of the loop have passed. */ beat: number | null }[];
  /** `beat` counts up, and its fraction is how far into the beat it is. */
  beats: { master: number; bpm: number; beat: number }[];
  /** null while nothing listens. */
  music: Music | null;
  /** The tempo that was found in it. */
  musicBpm: number | null;
  /** Only while the lights react to the music. */
  visuals: { look: SoundLook; colours: [number, number, number][] } | null;
}

export type MusicPart = "quiet" | "calm" | "groove" | "build" | "drop";
export type SoundLook = "rest" | "waves" | "pulse" | "sides" | "run" | "meter" | "rise" | "burst";

/** What a microphone hears. The levels go from 0 to 1. */
export interface Music {
  part: MusicPart;
  energy: number;
  level: number;
  bass: number;
  mid: number;
  high: number;
  /** Counts up with every song that begins. */
  songs: number;
}

export interface OutputStatus {
  label: string;
  universe: number;
  state: "connecting" | "sending" | "warning" | "error";
  message: string;
}

interface OutputBase {
  enabled: boolean;
  /** Show universe, from 1. */
  universe: number;
}

export interface ArtNetConfig extends OutputBase {
  protocol: "artNet";
  ip: string;
  /** From 0. */
  portAddress: number;
}

export interface SacnConfig extends OutputBase {
  protocol: "sacn";
  /** From 1. */
  sacnUniverse: number;
  priority: number;
  /** Null sends to every device that listens. */
  ip: string | null;
  /** This computer's address on the network to use. Null uses all networks. */
  network: string | null;
}

export type OutputConfig = ArtNetConfig | SacnConfig;

export interface NetworkInfo {
  name: string;
  address: string;
}

/** An Art-Net device that answered a search. */
export interface FoundDevice {
  name: string;
  ip: string;
  /** Art-Net universes that it turns into DMX. */
  universes: number[];
  /** Whether its address is on one of this computer's networks. */
  reachable: boolean;
  /** Why DMX would not get through, and what to change. */
  problem: string | null;
}

export interface Found {
  devices: FoundDevice[];
  /** What to do when a device is missing. */
  advice: string;
}

/** Where a light would end up. */
export interface Planned {
  id: number;
  name: string;
  universe: number;
  address: number;
  channels: number;
  /** Shares channels with another light. */
  clash: boolean;
}

/** Where a row of lights goes. */
export interface Place {
  universe: number;
  /** null uses the first free addresses. */
  address: number | null;
  /** Unused channels between two lights. */
  gap: number;
  /** Goes on in the next universe when this one is full. */
  overflow: boolean;
}

export type Command =
  | ({ type: "patch"; profile: FixtureProfile; mode: number; name: string; count: number } & Place)
  | ({ type: "readdressAll"; fixtures: number[] } & Place)
  | { type: "rename"; fixtures: number[]; name: string }
  | { type: "setMode"; fixtures: number[]; mode: number }
  | { type: "adjust"; from: string; profile: FixtureProfile }
  | { type: "setLimits"; fixtures: number[]; limits: LaserLimits | null }
  | { type: "setOrientation"; fixtures: number[]; orientation: Orientation }
  | { type: "moveAddresses"; fixtures: number[]; by: number }
  | { type: "setFolder"; fixtures: number[]; folder: string }
  | { type: "placeFixtures"; positions: [id: number, x: number, y: number][] }
  | { type: "unpatch"; fixtures: number[] }
  | { type: "readdress"; fixture: number; universe: number; address: number }
  | { type: "moveFixtures"; fixtures: number[]; dx: number; dy: number }
  | { type: "setSize"; fixtures: number[]; size: number; gesture: number | null }
  | { type: "setValues"; fixtures: number[]; values: Values; gesture: number }
  | { type: "setEach"; values: [fixture: number, values: Values][]; gesture: number }
  | { type: "clearProgrammer" }
  | { type: "setGrandMaster"; value: number }
  | { type: "setLasers"; on: boolean }
  | { type: "setBlackout"; on: boolean }
  | { type: "setHighlight"; fixtures: number[] }
  | { type: "setTrial"; trial: Trial | null }
  | { type: "setLowlight"; on: boolean }
  | { type: "setControls"; controls: ControlMap }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "savePalette"; palette: Palette; gesture?: number }
  | { type: "deletePalette"; palette: number }
  | { type: "saveTouchPage"; page: TouchPage; gesture?: number }
  | { type: "deleteTouchPage"; page: number }
  | { type: "saveGroup"; group: Group }
  | { type: "deleteGroup"; group: number }
  | { type: "saveMaster"; master: Master }
  | { type: "deleteMaster"; master: number }
  | { type: "savePreset"; preset: Preset; gesture?: number }
  // Fills the preset from the programmer. Empty lists mean everything.
  | { type: "recordPreset"; preset: Preset; fixtures?: number[]; attributes?: Attribute[] }
  | { type: "deletePreset"; preset: number }
  | { type: "setPresetFade"; fade: Time }
  /** `attributes` leaves everything else in the programmer. `start` hands the lights over to the scene. */
  | { type: "createScene"; name: string; folder?: string; attributes?: Attribute[]; start?: boolean }
  | { type: "deleteScene"; scene: number }
  /** Scenes that are left out keep their folder and follow after the others. */
  | { type: "arrangeScenes"; scenes: { scene: number; folder: string }[] }
  | { type: "setSceneSettings"; scene: number; settings: SceneSettings }
  | { type: "addStep"; scene: number; after?: number; timing?: StepTiming; start?: boolean }
  | { type: "storeStep"; scene: number; step: number; merge: boolean; start?: boolean }
  | { type: "setStepTiming"; scene: number; step: number; timing: StepTiming }
  | { type: "moveStep"; scene: number; step: number; to: number }
  | { type: "duplicateStep"; scene: number; step: number }
  | { type: "deleteStep"; scene: number; step: number }
  | { type: "loadStep"; scene: number; step: number }
  | { type: "usePreset"; preset: number; fixtures?: number[] }
  | { type: "releasePreset"; preset: number }
  | { type: "saveEffect"; effect: Effect; /** Takes its lights out of the other effects that move the same functions. */ replace?: boolean; /** Without one, the effect goes to the programmer. */ step?: StepPlace; gesture?: number }
  | { type: "deleteEffect"; effect: number; step?: StepPlace }
  /** All effects of the step or the programmer at once. An effect goes on where it is while it keeps its number. */
  | { type: "setEffects"; effects: Effect[]; step?: StepPlace; gesture?: number }
  | { type: "releaseProgrammer"; fixtures?: number[]; fade?: Time }
  // Timelines. Numbers inside a timeline belong to that timeline only.
  | { type: "createTimeline"; name: string }
  | { type: "duplicateTimeline"; timeline: number; name: string }
  | { type: "setTimelineSettings"; timeline: number; settings: TimelineSettings }
  | { type: "deleteTimeline"; timeline: number }
  | { type: "saveLane"; timeline: number; lane: Lane; to?: number }
  | { type: "moveLane"; timeline: number; lane: number; to: number }
  | { type: "deleteLane"; timeline: number; lane: number }
  | { type: "saveClips"; timeline: number; clips: Clip[]; media?: MediaFile[]; gesture?: number }
  | { type: "splitClips"; timeline: number; clips: number[]; atMs: number }
  | { type: "deleteClips"; timeline: number; clips: number[] }
  // Live control, which undo leaves alone.
  /** `onTop` leaves the programmer and the other scenes as they are, for a button that is held. */
  | { type: "go"; scene: number; step?: number; onTop?: boolean }
  | { type: "next" | "pause" | "stop"; scene: number }
  | { type: "setNextStep"; scene: number; step: number }
  | { type: "stopAll" }
  // Starts the timeline, or carries on where it was paused.
  | { type: "playTimeline"; timeline: number; fromMs?: number }
  | { type: "seekTimeline"; timeline: number; positionMs: number }
  | { type: "pauseTimeline" | "stopTimeline" }
  | { type: "setSceneLevel"; scene: number; value: number }
  /** Moves all effects in the programmer to a beat of their loop, from 0. */
  | { type: "playEffectsFrom"; beat: number }
  // For flash buttons: on top of the programmer until released by the same key.
  | { type: "holdValues"; key: number; fixtures: number[]; values: Values }
  | { type: "releaseValues"; key: number }
  | { type: "setBlind"; on: boolean }
  | { type: "setVisuals"; on: boolean }
  /** null gives scenes their own colors back. */
  | { type: "usePalette"; palette: number | null }
  | { type: "setGroupMaster"; master: number; value: number }
  | { type: "holdMaster"; master?: number; value: number | null }
  | { type: "setSpeed"; master?: number; value: number }
  | { type: "setTempo"; master?: number; bpm: number }
  | { type: "scaleTempo"; master?: number; factor: number }
  | { type: "tapTempo"; master?: number; sync?: boolean }
  | { type: "syncBeat"; master?: number };
