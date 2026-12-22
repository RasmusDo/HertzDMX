import type { Curve, Effect, EffectKind, Group, Line, Path, Time } from "../types";

// The drawing side of crates/hertz-engine/src/effects.rs. Both must work out the same places.

export type Rgb = [number, number, number];
export type Point = Curve["points"][number];

const clamp = (value: number, low = 0, high = 1) => Math.min(high, Math.max(low, value));
/** Four decimals are finer than 16-bit DMX needs, and survive the trip to the engine and back. */
export const round = (value: number) => Math.round(value * 10000) / 10000;
const mix = (from: number, to: number, at: number) => from + (to - from) * at;
/** Text that is the same for the same settings. The engine keeps 32-bit numbers and its own order of the fields. */
export const textOf = (value: unknown) => JSON.stringify(value, (_, part: unknown) => {
  if (typeof part === "number") return round(part);
  return part && typeof part === "object" && !Array.isArray(part) ? Object.fromEntries(Object.entries(part).sort(([a], [b]) => (a < b ? -1 : 1))) : part;
});
export const wrap = (value: number) => value - Math.floor(value);

/** Finds the point on a CSS `cubic-bezier` at time `x` and returns its height. */
function bezier(a: [number, number], b: [number, number], x: number): number {
  const axis = (from: number, to: number, t: number) => 3 * (1 - t) ** 2 * t * from + 3 * (1 - t) * t ** 2 * to + t ** 3;
  let [low, high] = [0, 1];
  for (let i = 0; i < 20; i++) {
    const middle = (low + high) / 2;
    if (axis(clamp(a[0]), clamp(b[0]), middle) < x) low = middle;
    else high = middle;
  }
  return axis(a[1], b[1], (low + high) / 2);
}

function along(line: Line, at: number): number {
  if (line.type === "bezier") return bezier(line.from, line.to, at);
  if (line.type === "smooth") return at * at * (3 - 2 * at);
  return line.type === "hold" ? 0 : at;
}

/** The height of a curve at `x`, both from 0 to 1. */
export function sample(points: Point[], x: number): number {
  const next = points.findIndex((p) => p.x > x);
  if (next === 0 || !points.length) return points[0]?.y ?? 0;
  const from = points.at(next === -1 ? -1 : next - 1)!;
  const to = points[next];
  return to ? mix(from.y, to.y, along(from.line, (x - from.x) / (to.x - from.x))) : from.y;
}

const SQUARE: [number, number][] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
const EDITABLE_POINTS = 12;

function outline(shape: Path["shape"], x: number): [number, number] {
  const turn = x * 2 * Math.PI;
  if (shape.type === "circle") return [Math.cos(turn) / 2, Math.sin(turn) / 2];
  if (shape.type === "eight") return [Math.sin(turn) / 2, Math.sin(turn * 2) / 2];
  const points = shape.type === "points" ? shape.points : SQUARE;
  if (!points.length) return [0, 0];
  const at = x * points.length;
  const index = Math.min(points.length - 1, Math.floor(at));
  const [from, to] = [points[index]!, points[(index + 1) % points.length]!];
  return [mix(from[0], to[0], at - index), mix(from[1], to[1], at - index)];
}

/** From a place in the shape, -0.5 to 0.5, to the distance from the middle of the path. */
export function place({ size, rotation }: Path, [x, y]: [number, number]): [number, number] {
  const [sin, cos] = [Math.sin((rotation * Math.PI) / 180), Math.cos((rotation * Math.PI) / 180)];
  return [x * size[0] * cos - y * size[1] * sin, x * size[0] * sin + y * size[1] * cos];
}

/** The other way around, kept within the shape. */
export function unplace({ size, rotation }: Path, [x, y]: [number, number]): [number, number] {
  const [sin, cos] = [Math.sin((rotation * Math.PI) / 180), Math.cos((rotation * Math.PI) / 180)];
  const part = (value: number, length: number) => (length ? round(clamp(value / length, -0.5, 0.5)) : 0);
  return [part(x * cos + y * sin, size[0]), part(y * cos - x * sin, size[1])];
}

/** Distance from the middle of the path at `x`. */
export const pathAt = (path: Path, x: number) => place(path, outline(path.shape, x));

/** The corners of a shape, so that they can be moved one by one. */
export function pointsOf(shape: Path["shape"]): [number, number][] {
  if (shape.type === "points") return shape.points;
  if (shape.type === "square") return SQUARE;
  return Array.from({ length: EDITABLE_POINTS }, (_, i) => {
    const [x, y] = outline(shape, i / EDITABLE_POINTS);
    return [round(x), round(y)];
  });
}

/** The part of each color's time that it holds still. */
export function holdPart({ delay, fade }: { delay: Time; fade: Time }, bpm: number): number {
  const ms = ({ unit, value }: Time) => Math.max(0, unit === "ms" ? value : (value * 60000) / bpm);
  const length = ms(delay) + ms(fade);
  return length ? ms(delay) / length : 1;
}

export const toHex = (colour: Rgb) => `#${colour.map((c) => Math.round(clamp(c) * 255).toString(16).padStart(2, "0")).join("")}`;
export const fromHex = (hex: string) => [1, 3, 5].map((at) => round(parseInt(hex.slice(at, at + 2), 16) / 255)) as Rgb;

/** One round of a color effect as a CSS background, from left to right. */
export function gradient(colours: Rgb[], hold: number): string {
  const percent = (value: number) => `${round((value / colours.length) * 100)}%`;
  const stops = colours.flatMap((colour, i) => [
    `${toHex(colour)} ${percent(i)} ${percent(i + hold)}`, `${toHex(colours[(i + 1) % colours.length]!)} ${percent(i + 1)}`,
  ]);
  return `linear-gradient(to right, ${stops.join(", ")})`;
}

/** The lights and zones of an effect, in the order they were picked. */
export function members(effect: Pick<Effect, "fixtures" | "groups">, groups: Group[]): number[] {
  const grouped = effect.groups.flatMap((id) => groups.find((g) => g.id === id)?.fixtures ?? []);
  return [...new Set([...effect.fixtures, ...grouped])];
}

/** How far a light on this step of the pattern is into its round. */
export function progress({ phase, kind }: Pick<Effect, "phase" | "kind">, cycles: number, step: number, total: number): number {
  const at = cycles - (phase.start + (phase.spread * step) / total) / 360;
  return kind.type === "curve" && !kind.loop ? clamp(at) : wrap(at);
}

type ColourKind = Extract<EffectKind, { type: "colour" }>;
const times = ({ unit, value }: Time, factor: number): Time => ({ unit, value: value * factor });

/** How long all colors take together. */
export function colourRound({ colours, delay, fade }: ColourKind, bpm: number): Time {
  const { unit } = fade.value ? fade : delay;
  const inUnit = (time: Time) => (time.unit === unit ? time.value : unit === "ms" ? (time.value * 60000) / bpm : (time.value * bpm) / 60000);
  return { unit, value: (inUnit(delay) + inUnit(fade)) * colours.length };
}

/** The hold and fade of each color, so that all of them take one `round`. Not rounded, because the round has to end on the beat. */
export const colourTimes = (round: Time, colours: number, hold: number) => ({ delay: times(round, hold / colours), fade: times(round, (1 - hold) / colours) });

/** Other colors in the same round, so that an effect stays in step with the others when a color is added. */
export function recolour({ colours, delay, fade }: ColourKind, next: Rgb[]) {
  const factor = next.length ? colours.length / next.length : 1;
  return { colours: next, delay: times(delay, factor), fade: times(fade, factor) };
}

/** Moves the picked points together. They stay in order and inside the graph. */
export function movePoints(points: Point[], picked: number[], dx: number, dy: number): Point[] {
  const rest = points.map((p, i) => (picked.includes(i) ? null : p.x));
  for (const i of picked) {
    const { x, y } = points[i]!;
    const left = rest.slice(0, i).findLast((other) => other !== null) ?? 0;
    const right = rest.slice(i + 1).find((other) => other !== null) ?? 1;
    dx = clamp(dx, left - x, right - x);
    dy = clamp(dy, -y, 1 - y);
  }
  return points.map((p, i) => (picked.includes(i) ? { ...p, x: round(p.x + dx), y: round(p.y + dy) } : p));
}

/** Adds a point and returns where in the list it went. */
export function addPoint(points: Point[], x: number, y: number): [points: Point[], index: number] {
  const next = points.findIndex((p) => p.x > x);
  const index = next === -1 ? points.length : next;
  const line = points[Math.max(0, index - 1)]?.line ?? { type: "linear" };
  return [points.toSpliced(index, 0, { x: round(clamp(x)), y: round(clamp(y)), line }), index];
}

/** Fits a curve between two heights without changing its shape. */
export function between(points: Point[], low: number, high: number): Point[] {
  const heights = points.map((p) => p.y);
  const [bottom, top] = [Math.min(...heights), Math.max(...heights)];
  return points.map((p) => ({ ...p, y: round(top === bottom ? high : mix(low, high, (p.y - bottom) / (top - bottom))) }));
}
