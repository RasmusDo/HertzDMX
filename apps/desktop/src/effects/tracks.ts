import { categoryOf } from "../attributes";
import type { Attribute, Curve, Effect, EffectKind, Group, Pattern, Random, Time } from "../types";
import { touch, zoneOf } from "../zones";
import { IN_ORDER } from "./pattern";
import { colourRound, colourTimes, holdPart, members, type Rgb, round } from "./shapes";

type ColourKind = Extract<EffectKind, { type: "colour" }>;
type CurveKind = Extract<EffectKind, { type: "curve" }>;

/** The functions that always have a track. Any other function gets one when it is moved. */
export type Slot = "dimmer" | "colour" | "position";
export const SLOTS: [Slot, string][] = [["dimmer", "Dimmer"], ["colour", "Color"], ["position", "Position"]];

/** The track an effect belongs on. */
export function slotOf(kind: EffectKind): Slot | "other" {
  if (kind.type !== "curve") return kind.type;
  return kind.curves.some((c) => c.attribute === "dimmer") ? "dimmer" : "other";
}

/** The effects that move any of these lights or zones, or all of them when no light is selected. */
export function tracksOf(effects: Effect[], groups: Group[], lights: number[]): Effect[] {
  const order = [...SLOTS.map(([slot]) => slot), "other"];
  return effects.filter((e) => !lights.length || touch(members(e, groups), lights))
    .sort((a, b) => order.indexOf(slotOf(a.kind)) - order.indexOf(slotOf(b.kind)));
}

export const inBeats = ({ unit, value }: Time, bpm: number) => (unit === "beats" ? value : (value * bpm) / 60000);
export const beats = (value: number): Time => ({ unit: "beats", value });

/** How long a track takes before it repeats, in beats. For a curve that picks lights at random, how soon it picks the next. */
export function lengthOf(kind: EffectKind, bpm: number): number {
  if (kind.type === "colour") return inBeats(colourRound(kind, bpm), bpm);
  return inBeats(kind.type === "curve" && kind.random ? kind.random.every : kind.duration, bpm);
}

/** The same effect with another length. Everything in it stretches along. */
export function withLength(kind: EffectKind, length: Time, bpm: number): EffectKind {
  if (kind.type === "colour") return { ...kind, ...colourTimes(length, kind.colours.length, holdPart(kind, bpm)) };
  if (kind.type === "curve" && kind.random) return { ...kind, random: { ...kind.random, every: length } };
  return { ...kind, duration: length };
}

/** Faster below 1, slower above. */
export function scaled(kind: EffectKind, by: number): EffectKind {
  const time = ({ unit, value }: Time): Time => ({ unit, value: value * by });
  if (kind.type === "colour") return { ...kind, delay: time(kind.delay), fade: time(kind.fade) };
  if (kind.type === "curve" && kind.random) return { ...kind, duration: time(kind.duration), random: { ...kind.random, every: time(kind.random.every) } };
  return { ...kind, duration: time(kind.duration) };
}

/** What the engine picks lights with. The choices of the track are no shorter than this. */
const SOONEST = 0.25;

/** Starts about as many lights in one round as before. */
export function randomly(kind: CurveKind, lights: number, bpm: number): Random {
  const length = inBeats(kind.duration, bpm) || 1;
  const each = length / Math.max(1, lights);
  const every = Math.max(SOONEST, 2 ** Math.round(Math.log2(each)));
  return { every: beats(every), lights: Math.max(1, Math.min(lights, Math.round(every / each))) };
}

/** Travels another way. Lights that were together until now spread over one round. */
export function travel(effect: Effect, part: Partial<Pattern>, lights: number, bpm: number): Partial<Effect> {
  const { kind, phase, pattern } = effect;
  const { direction } = part;
  if (direction === "random" && kind.type === "curve") return { kind: { ...kind, random: kind.random ?? randomly(kind, lights, bpm) } };
  return {
    pattern: { ...pattern, ...part },
    phase: direction && direction !== "together" && !phase.spread ? { ...phase, spread: 360 } : phase,
    kind: direction && kind.type === "curve" ? { ...kind, random: null } : kind,
  };
}

// The color track is a row of boxes with one color each.

/** How many beats one box takes. */
export const boxSize = (kind: ColourKind, bpm: number) => lengthOf(kind, bpm) / Math.max(1, kind.colours.length);

/** Smaller or larger boxes over the same length. The colors stay where they are as well as they can. */
export function reboxed(kind: ColourKind, size: number, bpm: number): ColourKind {
  const count = Math.max(1, Math.round(lengthOf(kind, bpm) / size));
  const { colours } = kind;
  const next = Array.from({ length: count }, (_, i) => colours[Math.floor((i * colours.length) / count)]!);
  return { ...kind, colours: next, ...colourTimes(colourRound(kind, bpm), count, holdPart(kind, bpm)) };
}

/** Gives the highlighted boxes these colors in turn. */
export function painted(colours: Rgb[], boxes: number[], paint: Rgb[]): Rgb[] {
  const order = boxes.toSorted((a, b) => a - b);
  return colours.map((c, i) => (order.includes(i) ? paint[order.indexOf(i) % paint.length]! : c));
}

/** The boxes from one place on the track to another. The track shows a short round more than once. */
export function between(from: number, to: number, count: number): number[] {
  const [low, high] = [Math.min(from, to), Math.max(from, to)];
  return [...new Set(Array.from({ length: Math.min(count, high - low + 1) }, (_, i) => (low + i) % count))].sort((a, b) => a - b);
}

const FRACTIONS: Record<number, string> = { 0.25: "¼", 0.5: "½", 0.75: "¾" };
/** A number of beats as people write it, such as 1½. */
export function beatText(value: number): string {
  const whole = Math.floor(value + 0.001);
  const fraction = FRACTIONS[round(value - whole)];
  return fraction ? `${whole || ""}${fraction}` : String(Math.round(value * 100) / 100);
}

/** Which beats the highlighted boxes are, such as "Beats 1 to 4" or "Beats 1, 3 and 5". */
export function boxesText(boxes: number[], size: number): string {
  if (!boxes.length) return "Nothing highlighted";
  const start = (box: number) => box * size + 1;
  const end = (box: number) => (size > 1 ? start(box) + size - 1 : start(box));
  const [first, last] = [boxes[0]!, boxes.at(-1)!];
  if (last - first + 1 === boxes.length) {
    const [from, to] = [beatText(start(first)), beatText(end(last))];
    return from === to ? `Beat ${from}` : `Beats ${from} to ${to}`;
  }
  if (boxes.length > 6) return `${boxes.length} boxes`;
  const names = boxes.map((box) => beatText(start(box)));
  return `Beats ${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
}

/** One color for each run of the same color, to save as a palette. */
export const runs = (colours: Rgb[]) => colours.filter((c, i) => !i || c.join() !== colours[i - 1]!.join());

// Quick starts.

const curve = (points: Curve["points"], length: number, random: Random | null = null, attribute: Attribute = "dimmer"): CurveKind =>
  ({ type: "curve", curves: [{ attribute, points }], duration: beats(length), loop: true, blend: "replace", random });
const smooth = { type: "smooth" } as const, hold = { type: "hold" } as const, linear = { type: "linear" } as const;
const dying = { type: "bezier", from: [0.2, 0.8], to: [0.4, 1] } as Curve["points"][number]["line"];

export const CURVES = {
  wave: [{ x: 0, y: 0, line: smooth }, { x: 0.5, y: 1, line: smooth }, { x: 1, y: 0, line: smooth }],
  pulse: [{ x: 0, y: 1, line: dying }, { x: 1, y: 0, line: dying }],
  onOff: [{ x: 0, y: 1, line: hold }, { x: 0.5, y: 0, line: hold }],
  rise: [{ x: 0, y: 0, line: linear }, { x: 1, y: 1, line: linear }],
  fall: [{ x: 0, y: 1, line: linear }, { x: 1, y: 0, line: linear }],
} satisfies Record<string, Curve["points"]>;

const RED: Rgb = [1, 0, 0], BLUE: Rgb = [0, 0, 1];
const RAINBOW: Rgb[] = [RED, [1, 0.35, 0], [1, 1, 0], [0, 1, 0], [0, 1, 1], BLUE, [0.5, 0, 1], [1, 0, 1]];
const coloured = (colours: Rgb[], length: number, stays: number): ColourKind => ({ type: "colour", colours, ...colourTimes(beats(length), colours.length, stays) });
const circle: EffectKind = { type: "position", path: { shape: { type: "circle" }, size: [0.25, 0.25], center: [0.5, 0.5], rotation: 0 }, duration: beats(8), relative: true };

/** What an empty track starts with. */
export const FIRST: Record<Slot, EffectKind> = {
  dimmer: curve(CURVES.wave, 4),
  colour: coloured([RED, RED, RED, RED, BLUE, BLUE, BLUE, BLUE], 8, 1),
  position: circle,
};
export const firstCurve = (attribute: Attribute) => curve(CURVES.wave, 4, null, attribute);

export interface Start { name: string; kind: EffectKind; pattern: Partial<Pattern> }
export const STARTS: Start[] = [
  { name: "Wave", kind: curve(CURVES.wave, 4), pattern: { direction: "right" } },
  { name: "Chase", kind: curve(CURVES.pulse, 2), pattern: { direction: "right", repeat: 4 } },
  { name: "Pulse", kind: curve(CURVES.pulse, 1), pattern: { direction: "together" } },
  { name: "Random pulse", kind: curve(CURVES.pulse, 1, { every: beats(0.5), lights: 1 }), pattern: {} },
  { name: "Rainbow", kind: coloured(RAINBOW, 8, 0), pattern: { direction: "diagonal" } },
  { name: "Two colors", kind: coloured([RED, RED, BLUE, BLUE], 4, 1), pattern: { direction: "right", repeat: 2 } },
  { name: "Circles", kind: circle, pattern: { direction: "right" } },
];

/** An effect that is not saved yet. */
export const fresh = (kind: EffectKind, fixtures: number[], pattern: Partial<Pattern>): Effect => ({
  id: 0, fixtures, groups: [], zones: fixtures.some((id) => zoneOf(id) > 0), phase: { start: 0, spread: 360 }, pattern: { ...IN_ORDER, ...pattern }, beatMaster: null, speedMaster: null, kind,
});

/** The functions an effect moves, for saving them as a scene. */
export const categoriesOf = (kind: EffectKind) =>
  (kind.type === "colour" ? ["Color" as const] : kind.type === "position" ? ["Position" as const] : [...new Set(kind.curves.map((c) => categoryOf(c.attribute)))]);
