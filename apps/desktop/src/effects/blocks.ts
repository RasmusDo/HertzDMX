import { type Category, categoryOf } from "../attributes";
import type { Attribute, During, Effect, EffectKind, Group } from "../types";
import { lightOf, touch, zoneOf } from "../zones";
import { members } from "./shapes";
import { lengthOf } from "./tracks";

// The timeline shows the effects of a look: a track for each set of lights, a row for each function, and a block for each effect.

/** What a row of a track moves. */
export type Function = "colour" | "position" | Attribute;

export interface Row { id: Function; /** Blocks that play at the same time are below each other. */ lanes: Effect[][] }
export interface Track {
  key: string;
  /** What the effects are made with. A group stays a group. */
  fixtures: number[];
  groups: number[];
  /** Every light and zone, also those of the groups. */
  lights: number[];
  rows: Row[];
  /** Zones of lights that have a track above. */
  sub: boolean;
  muted: boolean;
}

const sorted = (ids: number[]) => [...new Set(ids)].sort((a, b) => a - b);
export const keyOf = ({ fixtures, groups }: Pick<Effect, "fixtures" | "groups">) => `${sorted(fixtures).join()}/${sorted(groups).join()}`;
export const sameLights = (a: number[], b: number[]) => a.length > 0 && sorted(a).join() === sorted(b).join();

/** The row that an effect belongs on. */
export function functionOf(kind: EffectKind): Function {
  if (kind.type !== "curve") return kind.type;
  return kind.curves.some((c) => c.attribute === "dimmer") ? "dimmer" : kind.curves[0]?.attribute ?? "dimmer";
}
const ORDER: Category[] = ["Dimmer", "Color", "Position", "Beam", "Other"];
const categoryFor = (id: Function): Category => (id === "colour" ? "Color" : id === "position" ? "Position" : categoryOf(id));
const byFunction = (a: Function, b: Function) => ORDER.indexOf(categoryFor(a)) - ORDER.indexOf(categoryFor(b));

/** Where a block is. An effect without a part of its own plays all the time. */
export const placeOn = ({ during }: { during?: During }, span: number) => (during ? { start: during.start, length: during.length } : { start: 0, length: span });
const endOf = (effect: Effect, span: number) => { const { start, length } = placeOn(effect, span); return start + length; };
export const overlap = (a: Effect, b: Effect, span: number) => placeOn(a, span).start < endOf(b, span) - 1e-4 && placeOn(b, span).start < endOf(a, span) - 1e-4;

/** How long the loop is, or null while no effect says so. */
export function loopOf(effects: Effect[]): number | null {
  const loops = effects.flatMap((e) => (e.during ? [e.during.every] : []));
  return loops.length ? Math.max(...loops) : null;
}

/** The effects as tracks. The first ones are at the bottom of what the lights show, so later ones win. */
export function tracksFrom(effects: Effect[], groups: Group[], span: number): Track[] {
  const tracks = new Map<string, Track>();
  for (const effect of effects) {
    const key = keyOf(effect);
    let track = tracks.get(key);
    if (!track) {
      const lights = members(effect, groups);
      const sub = lights.length > 0 && lights.every(zoneOf) && [...tracks.values()].some((t) => t.lights.some((id) => !zoneOf(id) && lights.some((zone) => lightOf(zone) === id)));
      track = { key, fixtures: effect.fixtures, groups: effect.groups, lights, rows: [], sub, muted: true };
      tracks.set(key, track);
    }
    track.muted &&= !!effect.muted;
    const id = functionOf(effect.kind);
    let row = track.rows.find((r) => r.id === id);
    if (!row) track.rows.push(row = { id, lanes: [] });
    const lane = row.lanes.find((blocks) => !blocks.some((other) => overlap(other, effect, span)));
    if (lane) lane.push(effect);
    else row.lanes.push([effect]);
  }
  for (const track of tracks.values()) track.rows.sort((a, b) => byFunction(a.id, b.id));
  return [...tracks.values()];
}

export const nextId = (effects: Effect[]) => Math.max(0, ...effects.map((e) => e.id)) + 1;

/** The same effect in another part of the loop. */
export function placed(effect: Effect, part: Partial<During>, span: number): Effect {
  const { start, length } = placeOn(effect, span);
  const next: During = { start, length, fadeIn: 0, fadeOut: 0, from: 1, to: 1, ...effect.during, every: span, ...part };
  const [fadeIn, fadeOut] = [Math.min(next.fadeIn, next.length), Math.min(next.fadeOut, next.length)];
  return { ...effect, during: { ...next, fadeIn, fadeOut } };
}

/** Starts later without a jump in the pattern, as if it had played for these beats already. */
function skipped(effect: Effect, beats: number, bpm: number): Effect {
  const round = lengthOf(effect.kind, bpm);
  // Two rounds, because a pattern can run back in every second one.
  return round ? { ...effect, phase: { ...effect.phase, start: (effect.phase.start - (beats / round) * 360) % 720 } } : effect;
}

const strengthIn = ({ from, to, length }: During, at: number) => from + ((to - from) * at) / length;

/** The part of a block between two beats of the loop. */
function clipped(effect: Effect, from: number, to: number, span: number, bpm: number): Effect {
  const whole = placed(effect, {}, span);
  const during = whole.during!;
  const [start, end] = [Math.max(from, during.start), Math.min(to, during.start + during.length)];
  const [cutStart, cutEnd] = [start > during.start, end < during.start + during.length];
  if (!cutStart && !cutEnd) return effect;
  const part = placed(whole, {
    start, length: end - start, fadeIn: cutStart ? 0 : during.fadeIn, fadeOut: cutEnd ? 0 : during.fadeOut,
    from: strengthIn(during, start - during.start), to: strengthIn(during, end - during.start),
  }, span);
  return cutStart ? skipped(part, start - during.start, bpm) : part;
}

/**
 * Puts a block on its row. What it covers there gives way, except for the blocks in `keep`, which played at the same time
 * before. A new block goes to the end of its track.
 */
export function lay(effects: Effect[], block: Effect, span: number, bpm: number, keep: number[] = []): Effect[] {
  const { start, length } = placeOn(block, span);
  const end = start + length;
  const [key, row] = [keyOf(block), functionOf(block.kind)];
  let id = Math.max(nextId(effects), block.id + 1);
  const next = effects.flatMap((other) => {
    if (other.id === block.id) return [block];
    if (keep.includes(other.id) || keyOf(other) !== key || functionOf(other.kind) !== row || !overlap(other, block, span)) return [other];
    const parts: Effect[] = [];
    if (placeOn(other, span).start < start - 1e-4) parts.push(clipped(other, 0, start, span, bpm));
    if (endOf(other, span) > end + 1e-4) parts.push({ ...clipped(other, end, span, span, bpm), id: parts.length ? id++ : other.id });
    return parts;
  });
  return effects.some((e) => e.id === block.id) ? next : insert(next, [block]);
}

/** Adds effects to the end of their track. A new track for whole lights goes before the tracks for their zones, which would do nothing otherwise. */
export function insert(effects: Effect[], added: Effect[]): Effect[] {
  if (!added.length) return effects;
  const key = keyOf(added[0]!);
  const last = effects.findLastIndex((e) => keyOf(e) === key);
  if (last >= 0) return effects.toSpliced(last + 1, 0, ...added);
  const whole = added[0]!.fixtures.filter((id) => !zoneOf(id));
  const zones = effects.findIndex((e) => e.fixtures.some((id) => zoneOf(id) && whole.includes(lightOf(id))));
  return zones < 0 ? [...effects, ...added] : effects.toSpliced(zones, 0, ...added);
}

export function split(effects: Effect[], id: number, beat: number, span: number, bpm: number): Effect[] {
  return effects.flatMap((e) => {
    if (e.id !== id || beat <= placeOn(e, span).start || beat >= endOf(e, span)) return [e];
    return [clipped(e, 0, beat, span, bpm), { ...clipped(e, beat, span, span, bpm), id: nextId(effects) }];
  });
}

/** A longer loop repeats what is there, and a shorter one cuts it off. */
export function stretched(effects: Effect[], from: number, to: number, bpm: number): Effect[] {
  let id = nextId(effects);
  return effects.flatMap((effect) => {
    if (!effect.during) return [effect];
    const { start } = effect.during;
    if (to < from) return start < to ? [placed(clipped(effect, 0, to, from, bpm), {}, to)] : [];
    return Array.from({ length: Math.floor((to - start) / from) + 1 }, (_, n) => ({ n, at: start + n * from })).filter(({ at }) => at < to)
      .map(({ n, at }) => ({ ...placed(effect, { start: at, length: Math.min(effect.during!.length, to - at) }, to), id: n ? id++ : effect.id }));
  });
}

/** The first free place on a row, up to the next block. Null when the row is full. */
export function gapIn(blocks: Effect[], span: number, snap: number): { start: number; length: number } | null {
  const taken = (at: number) => blocks.some((e) => at >= placeOn(e, span).start - 1e-4 && at < endOf(e, span) - 1e-4);
  const start = Array.from({ length: Math.ceil(span / snap) }, (_, i) => i * snap).find((at) => !taken(at));
  if (start === undefined) return null;
  return { start, length: Math.min(span, ...blocks.map((e) => placeOn(e, span).start).filter((at) => at > start)) - start };
}

/** The same effects for other lights or zones, with new numbers. */
export function copied(effects: Effect[], from: Effect[], to: Pick<Effect, "fixtures" | "groups" | "zones">): Effect[] {
  const first = nextId(effects);
  return from.map((effect, i) => ({ ...effect, ...to, id: first + i }));
}

/** The effects that touch none of these lights. */
export const without = (effects: Effect[], groups: Group[], lights: number[]) => effects.filter((e) => !touch(members(e, groups), lights));
