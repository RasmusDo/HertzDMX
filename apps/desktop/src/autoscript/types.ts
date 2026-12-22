// These mirror the Rust types in crates/hertz-autoscript.

import type { Rgb } from "../effects/shapes";

export interface Scheme { name: string; colours: Rgb[] }

export type Energy = "calm" | "groove" | "build" | "drop" | "peak" | "strobe";

export interface Choices {
  /** Another number gives other variations. */
  seed: number;
  /** All lights when empty. */
  fixtures: number[];
  schemes: Scheme[];
  energies: Energy[];
  loops: boolean;
  /** Flashes per second that no strobe goes above. */
  strobeLimit: number;
}

export interface Made {
  scene: number;
  name: string;
  folder: string;
  /** Null for loops, which play on top of other scenes. */
  energy: Energy | null;
}

export interface Plan {
  scenes: Made[];
  groups: number;
  presets: number;
  palettes: number;
  /** Looks that were added to the show before. */
  inShow: Made[];
  leftOut: { fixture: number; reason: "cannotDim" | "laser" | "fog" | "notALight" }[];
}

export interface Song {
  timeline: number;
  /** How many bars a look stays on. */
  bars: number;
  /** Uses the looks that are in the show instead of new ones. */
  inShow: boolean;
  /** What the user chose for a part, by its place in the song. */
  energies: Record<number, Energy>;
}

export interface Part {
  startMs: number;
  endMs: number;
  energy: Energy;
  /** How loud each bar is, from 0 to 1. */
  levels: number[];
}

export interface Along {
  parts: Part[];
  clips: { startMs: number; endMs: number; scene: number }[];
}

export interface Preview {
  framesPerSecond: number;
  fixtures: number[];
  /** For every fixture in turn: red, green, blue, pan, tilt and strobe from 0 to 255. */
  frames: number[][];
}
