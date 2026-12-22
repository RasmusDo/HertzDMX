// These mirror the Rust types in crates/hertz-model and crates/hertz-engine.

export type Attribute =
  | "dimmer" | "red" | "green" | "blue" | "white" | "amber" | "uv" | "pan" | "tilt" | "strobe";

export type Values = Partial<Record<Attribute, number>>;

export interface Mode {
  name: string;
  channels: { attribute: Attribute; fine: boolean; default: number }[];
}

export interface FixtureProfile {
  id: string;
  manufacturer: string;
  name: string;
  modes: Mode[];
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
  project: { version: number; profiles: FixtureProfile[]; fixtures: Fixture[] };
  programmer: Record<string, Values>;
  conflicts: number[];
  grandMaster: number;
  blackout: boolean;
  highlight: number[];
  canUndo: boolean;
  canRedo: boolean;
  unsaved: boolean;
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
  | { type: "undo" }
  | { type: "redo" };
