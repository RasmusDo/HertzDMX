// These mirror the Rust types in crates/hertz-autoscript.

import type { Rgb } from "../effects/shapes";

export interface Scheme { name: string; colours: Rgb[] }

export type Energy = "calm" | "groove" | "build" | "drop" | "peak" | "strobe";

/** One thing that a scene does, so that several can play at the same time. */
export type Function = "movement" | "beam" | "dimmer" | "strobe" | "colour";

export interface Choices {
  /** Another number gives other variations. */
  seed: number;
  /** All lights when empty. */
  fixtures: number[];
  schemes: Scheme[];
  energies: Energy[];
  loops: boolean;
  /** Also makes looks for lasers, in a folder of their own. */
  lasers: boolean;
  /** Flashes per second that no strobe goes above. */
  strobeLimit: number;
  /** Beats between two moving lights that stand next to each other. */
  trail: number;
  /** One set of looks for all schemes, which palettes then recolor. */
  oneSet: boolean;
  /** Makes single functions instead of whole looks. */
  parts: { functions: Function[]; speed: number } | null;
}

export interface Made {
  scene: number;
  name: string;
  folder: string;
  /** Null for loops, which play on top of other scenes. */
  energy: Energy | null;
  /** Null for whole looks and loops. */
  function: Function | null;
}

export interface Plan {
  scenes: Made[];
  groups: number;
  presets: number;
  palettes: number;
  /** IDs of the palettes for the color schemes, new or already in the show. */
  schemes: number[];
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
  /** The parts of lights that show something of their own, in the grid of the stage view. */
  zones: { fixture: number; middle: [number, number]; half: [number, number] }[];
  /** For every fixture and then every zone in turn: red, green, blue, pan, tilt and strobe from 0 to 255. */
  frames: number[][];
}
