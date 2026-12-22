// These mirror the Rust types in crates/hertz-model and crates/hertz-engine.

export type Attribute =
  | "dimmer" | "shutter" | "strobe"
  | "red" | "green" | "blue" | "white" | "warmWhite" | "coldWhite" | "amber" | "uv" | "lime" | "indigo"
  | "cyan" | "magenta" | "yellow" | "colourTemperature" | "colourWheel" | "colourWheel2" | "colourPreset"
  | "pan" | "tilt" | "panRotation" | "tiltRotation" | "panTiltSpeed"
  | "zoom" | "focus" | "iris" | "frost"
  | "gobo" | "gobo2" | "goboRotation" | "goboRotation2" | "prism" | "prismRotation"
  | "effect" | "effectSpeed" | "soundSensitivity" | "fog" | "control" | "unused"
  | `other${number}`;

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
  pixels?: { label: string; x: number; y: number }[];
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

export interface Fixture {
  id: number;
  name: string;
  profileId: string;
  mode: number;
  universe: number;
  address: number;
  x: number;
  y: number;
}

export interface Snapshot {
  project: { version: number; profiles: FixtureProfile[]; fixtures: Fixture[]; controls: ControlMap };
  programmer: Record<string, Values>;
  conflicts: number[];
  grandMaster: number;
  blackout: boolean;
  highlight: number[];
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
  | { type: "blackout" | "grandMaster" | "clearProgrammer" | "undo" | "redo" }
  | { type: "level"; fixtures: number[]; attribute: Attribute }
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
}

export interface LiveFrame {
  fixtures: LiveFixture[];
  universes: Record<string, number[]>;
  outputs: { label: string; universe: number; error: string | null }[];
}

export interface ArtNetConfig {
  enabled: boolean;
  ip: string;
  universe: number;
  portAddress: number;
}

export type Command =
  | { type: "patch"; profile: FixtureProfile; mode: number; name: string; count: number; universe: number; address: number | null }
  | { type: "unpatch"; fixtures: number[] }
  | { type: "readdress"; fixture: number; universe: number; address: number }
  | { type: "moveFixtures"; fixtures: number[]; dx: number; dy: number }
  | { type: "setValues"; fixtures: number[]; values: Values; gesture: number }
  | { type: "clearProgrammer" }
  | { type: "setGrandMaster"; value: number }
  | { type: "setBlackout"; on: boolean }
  | { type: "setHighlight"; fixtures: number[] }
  | { type: "setControls"; controls: ControlMap }
  | { type: "undo" }
  | { type: "redo" };
