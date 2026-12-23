import type { Curve, Effect, EffectKind, Pattern, Random, Time } from "../types";
import { colourRound, colourTimes, holdPart, round } from "./shapes";

/** Changes with the same gesture are one step for Undo. */
export type Change = (part: Partial<Effect>, gesture?: number) => void;
type CurveKind = Extract<EffectKind, { type: "curve" }>;

export const inBeats = ({ unit, value }: Time, bpm: number) => (unit === "beats" ? value : (value * bpm) / 60000);
export const beats = (value: number): Time => ({ unit: "beats", value });

/** How long an effect takes before it repeats, in beats. For a curve that picks lights at random, how soon it picks the next. */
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

/** What the engine picks lights with. The choices for a round are no shorter than this. */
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

const FRACTIONS: Record<number, string> = { 0.25: "¼", 0.5: "½", 0.75: "¾" };
/** A number of beats as people write it, such as 1½. */
export function beatText(value: number): string {
  const whole = Math.floor(value + 0.001);
  const fraction = FRACTIONS[round(value - whole)];
  return fraction ? `${whole || ""}${fraction}` : String(Math.round(value * 100) / 100);
}

const smooth = { type: "smooth" } as const, hold = { type: "hold" } as const, linear = { type: "linear" } as const;
const dying = { type: "bezier", from: [0.2, 0.8], to: [0.4, 1] } as Curve["points"][number]["line"];

export const CURVES = {
  wave: [{ x: 0, y: 0, line: smooth }, { x: 0.5, y: 1, line: smooth }, { x: 1, y: 0, line: smooth }],
  pulse: [{ x: 0, y: 1, line: dying }, { x: 1, y: 0, line: dying }],
  onOff: [{ x: 0, y: 1, line: hold }, { x: 0.5, y: 0, line: hold }],
  rise: [{ x: 0, y: 0, line: linear }, { x: 1, y: 1, line: linear }],
  fall: [{ x: 0, y: 1, line: linear }, { x: 1, y: 0, line: linear }],
  full: [{ x: 0, y: 1, line: hold }],
} satisfies Record<string, Curve["points"]>;
