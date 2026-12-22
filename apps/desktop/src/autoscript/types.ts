// These mirror the Rust types in crates/hertz-autoscript.

import type { Rgb } from "../effects/shapes";

export interface Scheme { name: string; colours: Rgb[] }

export type Energy = "calm" | "groove" | "peak" | "strobe";

export interface Choices {
  /** Another number gives other variations. */
  seed: number;
  /** All lights when empty. */
  fixtures: number[];
  schemes: Scheme[];
  energies: Energy[];
  loops: boolean;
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
  leftOut: { fixture: number; reason: "cannotDim" | "laser" | "fog" | "notALight" }[];
}

export interface Preview {
  framesPerSecond: number;
  fixtures: number[];
  /** For every fixture in turn: red, green, blue, pan, tilt and strobe from 0 to 255. */
  frames: number[][];
}
