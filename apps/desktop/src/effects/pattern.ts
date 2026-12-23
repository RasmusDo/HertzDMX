import type { Direction, Effect, Fixture, Inside, Pattern } from "../types";
import { lightOf, wholeLights, zoneOf } from "../zones";

// The drawing side of crates/hertz-model/src/pattern.rs. Both are tested with patterns.json.

export type Placed = Pick<Fixture, "id" | "x" | "y">;

/** Lights this close to each other on the way take the same step. Neighbors on the stage are 1 apart. */
const SAME_STEP = 0.35;
/** The same for "around", in radians. */
const SAME_ANGLE = 0.09;
const TURN = 2 * Math.PI;

export const IN_ORDER: Pattern = { direction: "picked", mirror: false, together: 1, repeat: 0 };

export const DIRECTIONS: [Direction, string][] = [
  ["together", "Together"], ["right", "To the right"], ["left", "To the left"], ["front", "To the front"], ["back", "To the back"],
  ["out", "Middle out"], ["in", "Outside in"], ["diagonal", "Diagonal"], ["around", "Around"], ["rows", "Row by row"], ["spiral", "Spiral"], ["random", "Random"], ["picked", "As picked"],
];

/** Looks random, but is the same in the engine. This is the end of MurmurHash3. */
function mixed(id: number): number {
  let number = Math.imul(id, 0x9e3779b1);
  number = Math.imul(number ^ (number >>> 16), 0x85ebca6b);
  number = Math.imul(number ^ (number >>> 13), 0xc2b2ae35);
  return (number ^ (number >>> 16)) >>> 0;
}

/** The angle clockwise from the top. */
function around(x: number, y: number): number {
  const angle = (Math.atan2(x, -y) + TURN) % TURN;
  // Rounding must not put a light at the top last.
  return angle > TURN - SAME_ANGLE / 2 ? 0 : angle;
}

const middle = (along: number[]) => (Math.min(...along) + Math.max(...along)) / 2;

/** Numbers lights that are at about the same place alike, from the lowest key to the highest. */
function inSteps(key: number[], tolerance: number): number[] {
  const order = key.map((_, i) => i).sort((a, b) => key[a]! - key[b]!);
  const at = key.map(() => 0);
  let step = 0;
  let first = key[order[0]!] ?? 0;
  for (const light of order) {
    if (key[light]! - first > tolerance) {
      step += 1;
      first = key[light]!;
    }
    at[light] = step;
  }
  return at;
}

/** Where each light is along the way. */
function keys(direction: Direction, lights: Placed[], closeness: number): number[] {
  const [mx, my] = [middle(lights.map((l) => l.x)), middle(lights.map((l) => l.y))];
  const rows = direction === "rows" ? inSteps(lights.map((l) => l.y - my), SAME_STEP * closeness) : [];
  // More than the way along one row, so that the next one follows after it.
  const width = Math.max(0, ...lights.map((l) => Math.abs(l.x - mx))) * 2 + 1;
  const reach = Math.max(Number.MIN_VALUE, ...lights.map((l) => Math.hypot(l.x - mx, l.y - my)));
  return lights.map(({ id, ...light }, i) => {
    const [x, y] = [light.x - mx, light.y - my];
    switch (direction) {
      case "picked": return i;
      case "together": return 0;
      case "right": return x;
      case "left": return -x;
      case "front": return y;
      case "back": return -y;
      case "out": return Math.hypot(x, y);
      case "in": return -Math.hypot(x, y);
      case "diagonal": return x + y;
      case "around": return around(x, y);
      case "random": return mixed(id);
      case "rows": return rows[i]! * width + (rows[i]! % 2 ? -x : x);
      // The middle itself has no angle.
      case "spiral": return Math.hypot(x, y) < 1e-6 ? 0 : around(x, y) + (Math.hypot(x, y) / reach) * TURN;
    }
  });
}

export interface Steps {
  /** Counted from 0. */
  at: number[];
  /** The most that any light has. */
  total: number;
  /** How far along the way each one is, from 0 to below 1. */
  part: number[];
  /** The same from light to light, for a pattern inside each light. */
  light: number[];
  /** The `part` of the last one on the way that each one is on. */
  last: number[];
}

/** The step of each light. Zones sit closer to each other than lights, by `closeness`. */
export function steps(pattern: Pattern, lights: Placed[], closeness = 1): Steps {
  const { inside } = pattern;
  if (inside && lights.some(({ id }) => zoneOf(id))) return stepsInside(pattern, inside, lights, closeness);
  const { at, total } = along(pattern, lights, closeness);
  return { at, total, part: at.map((step) => step / total), light: at.map(() => 0), last: at.map(() => (total - 1) / total) };
}

/** Every light has steps of its own. The total is the most that any of them has. */
function stepsInside(pattern: Pattern, { order, alternate }: Inside, units: Placed[], closeness: number): Steps {
  const numbered = units.map((unit, i) => ({ unit, i }));
  const lights = wholeLights(units.map(({ id }) => id)).map((id) => [id, numbered.filter(({ unit }) => lightOf(unit.id) === id)] as const);
  const middles = lights.map(([id, own]) => ({ id, x: middle(own.map(({ unit }) => unit.x)), y: middle(own.map(({ unit }) => unit.y)) }));
  const { at: turns, total: count } = along({ ...IN_ORDER, direction: order }, middles, 1);
  const [at, part, light, last] = [units.map(() => 0), units.map(() => 0), units.map(() => 0), units.map(() => 0)];
  let most = 1;
  lights.forEach(([, own], index) => {
    const { at: steps, total } = along(pattern, own.map(({ unit }) => unit), closeness);
    const back = alternate && turns[index]! % 2 === 1;
    own.forEach(({ i }, n) => {
      at[i] = back ? total - 1 - steps[n]! : steps[n]!;
      part[i] = at[i]! / total;
      light[i] = turns[index]! / count;
      last[i] = (total - 1) / total;
    });
    most = Math.max(most, total);
  });
  return { at, total: most, part, light, last };
}

/** The steps of these lights or zones as one picture. */
function along({ direction, mirror, together, repeat }: Pattern, lights: Placed[], closeness: number): { at: number[]; total: number } {
  const angle = direction === "around" || direction === "spiral";
  const tolerance = (direction === "picked" || direction === "random" ? 0 : angle ? SAME_ANGLE : SAME_STEP) * closeness;
  let at = inSteps(keys(direction, lights, closeness), tolerance);
  let total = Math.max(0, ...at) + 1;
  if (mirror) {
    const last = total - 1;
    at = at.map((s) => Math.min(s, last - s));
    total = Math.ceil(total / 2);
  }
  const group = Math.max(1, together);
  at = at.map((s) => Math.floor(s / group));
  total = Math.ceil(total / group);
  if (repeat > 0 && repeat < total) {
    at = at.map((s) => s % repeat);
    total = repeat;
  }
  return { at, total };
}

/** The pattern as the user sees it. A curve can pick lights at random by itself, and without a spread all lights are together. */
export function seenPattern({ pattern, phase, kind }: Effect): Pattern {
  if (kind.type === "curve" && kind.random) return { ...IN_ORDER, direction: "random" };
  return phase.spread ? pattern : { ...pattern, direction: "together" };
}
