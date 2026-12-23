import type { Effect } from "../types";
import type { Place } from "../zones";
import { steps } from "./pattern";
import { holdPart, pathAt, type Point, type Rgb, sample, wrap } from "./shapes";
import { inBeats, lengthOf } from "./tracks";

// Plays effects for the pictures on the timeline, as crates/hertz-engine/src/effects.rs does on stage. Only which light
// is picked at random, and how a flame flickers, are not the same as there.

const TURN = 2 * Math.PI;
/** Heights that are worked out for a curve. Enough for a picture. */
const FINE = 256;
const FLICKERS = 8;
/** More pulses than this at once on one light cannot be told apart. */
const PULSES = 16;

/** Looks random, but is always the same for the same numbers. */
function noise(a: number, b: number): number {
  let n = Math.imul(a ^ Math.imul(b + 1, 0x9e3779b1), 0x85ebca6b);
  n = Math.imul(n ^ (n >>> 13), 0xc2b2ae35);
  return ((n ^ (n >>> 16)) >>> 0) / 2 ** 32;
}

/** How strong an effect is this many beats after its start, or null when it does not play then. */
export function strengthAt({ during }: Pick<Effect, "during">, at: number): number | null {
  if (!during) return 1;
  if (at < 0 || at >= during.length) return null;
  const part = (passed: number, fade: number) => (fade > 0 ? passed / fade : 1);
  const fades = Math.min(1, part(at, during.fadeIn), part(during.length - at, during.fadeOut));
  return Math.min(1, Math.max(0, fades * (during.from + ((during.to - during.from) * at) / during.length)));
}

/** How far a light or zone is into its round. `cycles` counts the rounds of the first one. */
function roundOf(effect: Effect, { part, light, last }: { part: number; light: number; last: number }, cycles: number, repeats: boolean): number {
  const { phase, pattern } = effect;
  const offset = (pattern.inside?.offset ?? 0) * light;
  if (!pattern.turns || pattern.turns === "onward") {
    const at = cycles - (phase.start + phase.spread * part + offset) / 360;
    return repeats ? wrap(at) : Math.min(1, Math.max(0, at));
  }
  const own = cycles - (phase.start + offset) / 360;
  const ahead = phase.spread < 0 ? last - part : part;
  const round = Math.floor(own);
  const now = own - round;
  const turnIn = (n: number) => Math.min(1, ((pattern.turns === "backAndForth" && n % 2 !== 0 ? last - ahead : ahead) * Math.abs(phase.spread)) / 360);
  const at = now - turnIn(round);
  if (at >= 0) return at;
  return pattern.turns === "backAndForth" ? Math.min(1, Math.max(0, now + 1 - turnIn(round - 1))) : 1;
}

function colourAt(colours: Rgb[], x: number, hold: number): Rgb {
  const at = x * colours.length;
  const index = Math.min(colours.length - 1, Math.floor(at));
  const mix = at - index > hold ? (at - index - hold) / (1 - hold) : 0;
  const [from, to] = [colours[index]!, colours[x < 1 ? (index + 1) % colours.length : index]!];
  return [0, 1, 2].map((c) => from[c]! + (to[c]! - from[c]!) * mix) as Rgb;
}

export interface Player {
  /** The height of a curve for one light or zone, this many beats after the effect started. */
  value: (unit: number, beat: number) => number;
  colour: (unit: number, beat: number) => Rgb;
  /** From the middle of the movement, for pan and tilt. */
  place: (unit: number, beat: number) => [number, number];
}

const DARK: Rgb = [0, 0, 0];

/** What the lights and zones of an effect do, one by one. */
export function playerOf(effect: Effect, units: Place[], closeness: number, bpm: number): Player {
  const { kind, phase, pattern } = effect;
  const { part, light, last } = steps(pattern, units, closeness);
  const length = lengthOf(kind, bpm);
  const cyclesAt = (beat: number) => (length > 0 ? beat / length : 0);
  const round = (unit: number, beat: number, repeats = true) => roundOf(effect, { part: part[unit]!, light: light[unit]!, last: last[unit]! }, cyclesAt(beat), repeats);
  const player: Player = { value: () => 0, colour: () => DARK, place: () => [0, 0] };

  if (kind.type === "colour" && kind.colours.length) {
    const { colours, style } = kind;
    const hold = holdPart(kind, bpm);
    player.colour = (unit, beat) => {
      const cycles = cyclesAt(beat) - phase.start / 360;
      if (style === "liquid") {
        const [x, y, time] = [(units[unit]!.x * phase.spread) / 360, (units[unit]!.y * phase.spread) / 360, wrap(cycles) * TURN];
        return colourAt(colours, wrap(0.5 + (Math.sin(x + time) + Math.sin(y * 1.9 - time * 2) + Math.sin((x + y) * 1.3 + time)) / 4), 0);
      }
      if (style === "flames") {
        const at = cycles * FLICKERS + noise(units[unit]!.id, 0);
        const [from, to] = [noise(units[unit]!.id, Math.floor(at)), noise(units[unit]!.id, Math.floor(at) + 1)];
        return colourAt(colours, ((from + (to - from) * wrap(at)) * (colours.length - 1)) / colours.length, 0);
      }
      // Without any time, the colors stand side by side. Rounding must not give a light the color before its own.
      return length > 0 ? colourAt(colours, round(unit, beat), hold) : colourAt(colours, wrap(1.0001 - round(unit, beat)), 1);
    };
  }
  if (kind.type === "curve") {
    const points: Point[] = kind.curves[0]?.points ?? [];
    const heights = Array.from({ length: FINE + 1 }, (_, i) => sample(points, i / FINE));
    const height = (x: number) => heights[Math.floor(x * FINE)]!;
    if (!kind.random) player.value = (unit, beat) => height(round(unit, beat, kind.loop));
    else {
      const together = Math.max(1, Math.min(units.length, kind.random.lights));
      const picks = Math.max(1, Math.floor(units.length / together));
      const lasts = (inBeats(kind.duration, bpm) || 1) / (length || 1);
      const decks = new Map<number, number[]>();
      /** At which place of the shuffled lights each one is. */
      const deck = (number: number) => {
        const known = decks.get(number);
        if (known) return known;
        const order = units.map((_, i) => i).sort((a, b) => noise(a + effect.id * 97, number) - noise(b + effect.id * 97, number));
        const at = order.map(() => 0);
        order.forEach((unit, place) => { at[unit] = place; });
        decks.set(number, at);
        return at;
      };
      const rest = heights.at(-1)!;
      player.value = (unit, beat) => {
        const now = cyclesAt(beat);
        let [up, down] = [0, 0];
        for (let pick = Math.floor(now); pick >= 0 && now - pick < lasts && Math.floor(now) - pick < PULSES; pick--) {
          if (Math.floor(deck(Math.floor(pick / picks))[unit]! / together) !== pick % picks) continue;
          const away = height((now - pick) / lasts) - rest;
          [up, down] = [Math.max(up, away), Math.min(down, away)];
        }
        return rest + up + down;
      };
    }
  }
  if (kind.type === "position") {
    player.place = (unit, beat) => {
      const side = kind.fan && last[unit]! > 0 ? (part[unit]! / last[unit]!) * 2 - 1 : 1;
      const [pan, tilt] = pathAt(kind.path, round(unit, beat));
      return [pan * side, tilt * side];
    };
  }
  return player;
}
