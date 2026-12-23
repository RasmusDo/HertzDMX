import type { Attribute, Curve, Effect, EffectKind, Pattern, Random } from "../types";
import { functionOf } from "./blocks";
import { IN_ORDER } from "./pattern";
import { between, colourTimes, type Rgb, textOf } from "./shapes";
import { beats, CURVES, withLength } from "./tracks";

// Every effect to press or to drag onto the timeline. All of them are ordinary effects, with nothing that cannot be changed.

type Points = Curve["points"];
type CurveKind = Extract<EffectKind, { type: "curve" }>;
type ColourKind = Extract<EffectKind, { type: "colour" }>;
type PositionKind = Extract<EffectKind, { type: "position" }>;

/** What is dragged from the library: the ID of an effect, or a list of colors. */
export const LOOK_DRAG = "application/x-hertz-effect";
export const PALETTE_DRAG = "application/x-hertz-palette";

export type Section = "dimmer" | "colour" | "position" | "value";
export interface Preset {
  id: string;
  name: string;
  section: Section;
  kind: EffectKind;
  /** The way over the lights. Without one, all of them do the same. */
  pattern?: Partial<Pattern>;
  spread?: number;
  /** Would not be the same with the way of the other blocks. */
  own?: boolean;
}

const linear = { type: "linear" } as const, hold = { type: "hold" } as const;
const curve = (points: Points, length: number, random: Random | null = null): CurveKind => ({ type: "curve", curves: [{ attribute: "dimmer", points }], duration: beats(length), loop: true, blend: "replace", random });

const COMET: Points = [{ x: 0, y: 1, line: linear }, { x: 0.55, y: 0, line: hold }];
const FULL: Points = [{ x: 0, y: 1, line: hold }];
/** Stays on until every light has had its turn. */
const FILL: Points = [{ x: 0, y: 1, line: hold }, { x: 1, y: 0, line: hold }];
const SHORT: Points = [{ x: 0, y: 1, line: hold }, { x: 0.3, y: 0, line: hold }];
const STEPS: Points = [{ x: 0, y: 0, line: hold }, { x: 0.25, y: 0.33, line: hold }, { x: 0.5, y: 0.67, line: hold }, { x: 0.75, y: 1, line: hold }];

const RAINBOW: Rgb[] = [[1, 0, 0], [1, 0.5, 0], [1, 1, 0], [0, 1, 0], [0, 1, 1], [0, 0, 1], [0.6, 0, 1], [1, 0, 0.7]];
const TWO: Rgb[] = [[1, 0, 0.8], [0, 1, 1]];
const FIRE: Rgb[] = [[0.5, 0.02, 0], [1, 0.12, 0], [1, 0.35, 0], [1, 0.6, 0.1]];
const colour = (colours: Rgb[], length: number, stays: number, style?: ColourKind["style"]): ColourKind => ({ type: "colour", colours, ...colourTimes(beats(length), colours.length, stays), ...(style ? { style } : {}) });
const path = (shape: PositionKind["path"]["shape"], size: [number, number], length: number, fan?: boolean): PositionKind =>
  ({ type: "position", path: { shape, size, center: [0.5, 0.5], rotation: 0 }, duration: beats(length), relative: true, ...(fan ? { fan } : {}) });
const SIDEWAYS = { type: "points", points: [[-0.5, 0], [0.5, 0]] } satisfies PositionKind["path"]["shape"];
const UP = { type: "points", points: [[0, -0.5], [0, 0.5]] } satisfies PositionKind["path"]["shape"];
const right = { direction: "right" } as const;

export const PRESETS: Preset[] = [
  { id: "comet", name: "Comet", section: "dimmer", kind: curve(COMET, 2), pattern: right },
  { id: "wave", name: "Wave", section: "dimmer", kind: curve(CURVES.wave, 4), pattern: right },
  { id: "chase", name: "Chase", section: "dimmer", kind: curve([{ x: 0, y: 1, line: hold }, { x: 0.25, y: 0, line: hold }], 2), pattern: right },
  { id: "burst", name: "Burst", section: "dimmer", kind: curve(CURVES.pulse, 2), pattern: { direction: "out" }, own: true },
  { id: "bounce", name: "Back and forth", section: "dimmer", kind: curve([{ x: 0, y: 1, line: linear }, { x: 0.35, y: 0, line: hold }], 2), pattern: { direction: "right", turns: "backAndForth" }, own: true },
  { id: "spin", name: "Spin", section: "dimmer", kind: curve(COMET, 2), pattern: { direction: "around" }, own: true },
  { id: "fill", name: "Fill up", section: "dimmer", kind: curve(FILL, 4), pattern: { direction: "right", turns: "startOver" }, own: true },
  { id: "snake", name: "Snake", section: "dimmer", kind: curve(COMET, 4), pattern: { direction: "rows" }, own: true },
  { id: "sparkle", name: "Sparkle", section: "dimmer", kind: curve(CURVES.pulse, 1, { every: beats(0.25), lights: 1 }) },
  { id: "breathe", name: "Breathe", section: "dimmer", kind: curve(CURVES.wave, 4) },
  { id: "strobe", name: "Strobe", section: "dimmer", kind: curve(SHORT, 0.25) },
  { id: "full", name: "Full on", section: "dimmer", kind: curve(FULL, 4) },
  { id: "flow", name: "Color flow", section: "colour", kind: colour(RAINBOW, 8, 0), pattern: right },
  { id: "swap", name: "Swap", section: "colour", kind: colour(TWO, 4, 1), pattern: { direction: "right", repeat: 2 } },
  { id: "still", name: "Side by side", section: "colour", kind: { ...colour(TWO, 4, 1), delay: beats(0), fade: beats(0) }, pattern: right },
  { id: "liquid", name: "Liquid", section: "colour", kind: colour([...TWO, [0.3, 0, 1]], 16, 0, "liquid"), pattern: right },
  { id: "flames", name: "Flames", section: "colour", kind: colour(FIRE, 8, 0, "flames") },
  { id: "one", name: "One color", section: "colour", kind: { ...colour([[0, 0, 1]], 4, 1), delay: beats(0), fade: beats(0) } },
  { id: "circles", name: "Circles", section: "position", kind: path({ type: "circle" }, [0.25, 0.25], 8), pattern: right },
  { id: "eight", name: "Eight", section: "position", kind: path({ type: "eight" }, [0.3, 0.2], 8), pattern: right },
  { id: "sweep", name: "Sweep", section: "position", kind: path(SIDEWAYS, [0.35, 0.35], 8), pattern: right },
  { id: "nod", name: "Nod", section: "position", kind: path(UP, [0.3, 0.3], 8), pattern: right },
  { id: "fan", name: "Fan", section: "position", kind: path(SIDEWAYS, [0.35, 0.35], 8, true), pattern: right, spread: 0, own: true },
  { id: "swing", name: "Swing", section: "value", kind: curve(CURVES.wave, 4), pattern: { direction: "out" } },
  { id: "steps", name: "Steps", section: "value", kind: curve(STEPS, 4), pattern: right },
  { id: "ramp", name: "Ramp up", section: "value", kind: curve(CURVES.rise, 8) },
  { id: "hold", name: "Hold", section: "value", kind: curve(FULL, 4) },
];
export const presetOf = (id: string) => PRESETS.find((p) => p.id === id);
export const SECTIONS: [Section, string][] = [["dimmer", "Dimmer"], ["colour", "Color"], ["position", "Movement"], ["value", "Strobe, zoom and more"]];
/** Color effects that need only as many colors as they are given. */
export const withColours = (kind: ColourKind, colours: Rgb[]): ColourKind => {
  const factor = kind.colours.length / Math.max(1, colours.length);
  const time = ({ unit, value }: ColourKind["delay"]) => ({ unit, value: value * factor });
  return { ...kind, colours, delay: time(kind.delay), fade: time(kind.fade) };
};

/** A new effect. Every zone takes a step of its own, in each light by itself, unless the lights have none. */
export function made({ kind, pattern, spread = 360 }: Preset, to: Pick<Effect, "fixtures" | "groups">, zoned: boolean, attribute?: Attribute): Effect {
  const moved = attribute && kind.type === "curve" ? { ...kind, curves: kind.curves.map((c) => ({ ...c, attribute })) } : kind;
  return {
    id: 0, fixtures: to.fixtures, groups: to.groups, zones: zoned, beatMaster: null, speedMaster: null, kind: moved,
    phase: { start: 0, spread: pattern ? spread : 0 },
    pattern: { ...IN_ORDER, ...(pattern ?? right), ...(zoned ? { inside: { order: "right" as const, offset: 0, alternate: false } } : {}) },
  };
}

const flat = (kind: CurveKind) => kind.curves.map((c) => between(c.points, 0, 1));
const shaped = (kind: EffectKind) => {
  if (kind.type === "colour") {
    if (kind.style === "liquid" || kind.style === "flames") return kind.style;
    if (kind.colours.length === 1) return "one";
    if (!kind.delay.value && !kind.fade.value) return "still";
    return kind.fade.value ? "flow" : "swap";
  }
  if (kind.type === "position") return textOf([kind.path.shape, !!kind.fan]);
  return textOf([flat(kind)[0], !!kind.random]);
};
/** Which of the presets an effect still is, or null when it was changed into something else. */
export function presetFor({ kind, pattern, phase }: Effect): Preset | null {
  const section: Section = functionOf(kind) === "dimmer" ? "dimmer" : kind.type === "curve" ? "value" : kind.type;
  const same = PRESETS.filter((p) => p.section === section && shaped(p.kind) === shaped(kind));
  const runs = pattern.turns ?? "onward";
  const direction = phase.spread ? pattern.direction : "together";
  return same.find((p) => p.own && section === "position")
    ?? same.find((p) => p.own && (p.pattern?.turns ?? "onward") === runs && (runs !== "onward" || p.pattern?.direction === direction))
    ?? same.find((p) => !p.own && !p.pattern && direction === "together") ?? same.find((p) => !p.own) ?? null;
}

const PLAIN: Record<string, string> = { dimmer: "Own curve", colour: "Colors", position: "Own path" };
export const titleFor = (effect: Effect) => presetFor(effect)?.name ?? PLAIN[functionOf(effect.kind)] ?? "Own curve";

/** Which lengths make sense to choose from, for how often an effect repeats. */
export const ROUNDS = [0.25, 0.5, 1, 2, 4, 8, 16];
export const isStill = (kind: EffectKind) => (kind.type === "colour" ? kind.style === undefined && (kind.colours.length < 2 || (!kind.delay.value && !kind.fade.value)) : kind.type === "curve" && !kind.random && kind.curves.every((c) => new Set(c.points.map((p) => p.y)).size < 2));
/** Lights and zones differ only in where they are, or at random, so the way over the stage changes nothing. */
export const isAimless = (kind: EffectKind) => (kind.type === "colour" ? kind.style === "flames" || kind.style === "liquid" || kind.colours.length < 2 : kind.type === "curve" && (!!kind.random || isStill(kind)));
export const lasting = (kind: EffectKind, length: number, bpm: number) => withLength(kind, beats(length), bpm);
