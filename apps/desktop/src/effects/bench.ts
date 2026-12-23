import { useMemo } from "react";
import { create } from "zustand";
import { controlsAt, wholeLights } from "../zones";
import { newGesture, select, send, showError, stepAt, useApp } from "../store";
import type { Attribute, Effect, LiveFrame, Snapshot } from "../types";
import { lightOf, zoneOf } from "../zones";
import { copied, functionOf, type Function, gapIn, insert, keyOf, lay, loopOf, nextId, placed, sameLights, split, stretched, type Track, tracksFrom } from "./blocks";
import { made, type Preset, presetOf, withColours } from "./looks";
import { canShow, functionsOf, START_BPM } from "./parts";
import { members, type Rgb, textOf } from "./shapes";
import { hasZones } from "./zoneSets";

// What the Effects panel, the library and the block settings share.

type Project = Snapshot["project"];
/** How long the loop is before anything is on it. */
const START_SPAN = 16;
export const SPANS = [4, 8, 16, 32, 64];
export const SNAPS = [1, 0.5, 0.25];
/** Long enough for the engine to answer. After that it must have refused the change. */
const ANSWER_MS = 1000;
const NONE: Effect[] = [];

interface Bench {
  /** The open block, by the number of its effect. */
  block: number | null;
  /** Blocks and their ends stop at every so many beats. */
  snap: number;
  /** Hides the tracks of other lights. */
  only: boolean;
  /** The length of the loop while it is empty. */
  span: number;
  /** The effects as last changed here, so that a drag follows the hand instead of waiting for the engine. */
  draft: Effect[] | null;
  /** Blocks that were copied, with the length of their loop. */
  copied: Effect | null;
  /** Tracks that the user opened or closed, by their key. The one of the selected lights is open by itself. */
  open: Record<string, boolean>;
  /** Where the picture for choosing zones is open. It belongs to the track of the selected lights. */
  zones: { x: number; y: number } | null;
}
export const useBench = create<Bench>(() => ({ block: null, snap: 1, only: false, span: START_SPAN, draft: null, copied: null, open: {}, zones: null }));

const savedEffects = ({ show, editing }: ReturnType<typeof useApp.getState>) => (!show ? NONE : editing ? stepAt(show, editing.place)?.look.effects ?? NONE : show.programmerEffects);

let timer: ReturnType<typeof setTimeout> | undefined;
useApp.subscribe((now, before) => {
  const { draft } = useBench.getState();
  if (now.editing?.place !== before.editing?.place) return useBench.setState({ draft: null, block: now.editing?.effect ?? null });
  if (draft && now.show !== before.show && textOf(savedEffects(now)) === textOf(draft)) useBench.setState({ draft: null });
});

export interface Work { project: Project; effects: Effect[]; span: number; tracks: Track[] }
const work = (project: Project, effects: Effect[], empty: number): Work => {
  const span = loopOf(effects) ?? empty;
  return { project, effects, span, tracks: tracksFrom(effects, project.groups, span) };
};
/** The effects of the programmer, or of the step that is open. Null before there is a show. */
export function useWork(): Work | null {
  const project = useApp((s) => s.show?.project);
  const saved = useApp(savedEffects);
  const draft = useBench((s) => s.draft);
  const span = useBench((s) => s.span);
  return useMemo(() => (project ? work(project, draft ?? saved, span) : null), [project, draft, saved, span]);
}
export function workNow(): Work | null {
  const { draft, span } = useBench.getState();
  const app = useApp.getState();
  return app.show && work(app.show.project, draft ?? savedEffects(app), span);
}

export const tempoNow = () => useApp.getState().live?.beats.find((b) => b.master === 0)?.bpm ?? START_BPM;

/** Every change of the effects goes through here. Changes with the same gesture are one step for Undo. */
export function change(effects: Effect[], gesture = newGesture()) {
  const { editing } = useApp.getState();
  useBench.setState({ draft: effects });
  clearTimeout(timer);
  timer = setTimeout(() => useBench.setState({ draft: null }), ANSWER_MS);
  send({ type: "setEffects", effects, step: editing?.place, gesture });
}

export const trackOf = (tracks: Track[], lights: number[]) => tracks.find((t) => sameLights(t.lights, lights));

/** Opens a block, and selects its lights so that the stage shows them. */
export function openBlock(id: number | null) {
  useBench.setState({ block: id });
  const now = workNow();
  const effect = now?.effects.find((e) => e.id === id);
  if (now && effect) select(members(effect, now.project.groups));
}

/** Changes effects, by their numbers. */
export function edit(ids: number[], part: (effect: Effect) => Partial<Effect>, gesture?: number) {
  const now = workNow();
  if (now) change(now.effects.map((e) => (ids.includes(e.id) ? { ...e, ...part(e) } : e)), gesture);
}

const darkAt = (live: LiveFrame, id: number) => {
  const light = live.fixtures.find((f) => f.id === lightOf(id));
  return !(zoneOf(id) ? light?.zones?.[zoneOf(id) - 1] : light)?.intensity;
};
/** Color and movement only show on lights that are on. */
function needsLight({ project, effects }: Work, lights: number[]) {
  const { live, show } = useApp.getState();
  if (!live || !show || show.blackout || show.blind || !show.grandMaster) return false;
  const dims = effects.some((e) => functionOf(e.kind) === "dimmer" && members(e, project.groups).some((id) => wholeLights(lights).includes(lightOf(id))));
  return !dims && functionsOf(project, lights).has("dimmer") && lights.every((id) => darkAt(live, id));
}

/** What a preset moves on these lights, or null when they cannot do it. */
export function functionFor(project: Project, lights: number[], { section }: Preset, wanted?: Function): Function | null {
  if (!lights.length) return null;
  if (section === "colour" || section === "position") return canShow(project, lights, section) ? section : null;
  const functions = functionsOf(project, lights);
  if (section === "dimmer") return functions.has("dimmer") ? "dimmer" : null;
  if (wanted && wanted !== "dimmer" && functions.has(wanted as Attribute)) return wanted;
  const own = othersOf(project, lights).map(([attribute]) => attribute);
  return (["zoom", "strobe"] as const).find((a) => own.includes(a)) ?? own[0] ?? null;
}

const COVERED = /^(dimmer|red|green|blue|cyan|magenta|yellow|pan|tilt)$/;
/** Functions besides the dimmer, the color and the movement, with the usual ones first. */
export function othersOf(project: Project, lights: number[]): [Attribute, string][] {
  const usual = (attribute: Attribute) => { const at = ["strobe", "zoom", "gobo", "goboRotation", "prism", "focus", "iris"].indexOf(attribute); return at < 0 ? 99 : at; };
  return [...functionsOf(project, lights)].filter(([attribute]) => !COVERED.test(attribute)).sort(([a], [b]) => usual(a) - usual(b));
}

export interface Drop { /** The lights to add it to, instead of the selected ones. */ track?: Track; start?: number; row?: Function; colours?: Rgb[] }

/** Adds an effect to the track of the selected lights. The first one fills its row, and the next ones take what is free. */
export function add(preset: Preset, { track: onto, start, row, colours }: Drop = {}) {
  const now = workNow();
  const { selection } = useApp.getState();
  const { snap, block } = useBench.getState();
  if (!now) return;
  const { project, span } = now;
  const lights = onto?.lights ?? selection;
  if (!lights.length) return showError("Select lights on the stage first. They get a track of their own.");
  const moved = functionFor(project, lights, preset, row);
  if (!moved) return showError(`${preset.name} does nothing on these lights.`);
  const bpm = tempoNow();
  const track = onto ?? trackOf(now.tracks, lights);
  const known = track?.rows.flatMap((r) => r.lanes.flat()) ?? [];
  const own = known.filter((e) => functionOf(e.kind) === moved);
  const zoned = hasZones(project, lights);
  let effect = made(preset, track ?? { fixtures: lights, groups: [] }, zoned, preset.section === "value" ? (moved as Attribute) : undefined);
  // It moves over the lights like what is already there.
  const like = preset.own ? undefined : known.find((e) => ["dimmer", "colour"].includes(functionOf(e.kind)) && e.phase.spread);
  if (like && preset.pattern) effect = { ...effect, zones: like.zones, pattern: { ...like.pattern, turns: effect.pattern.turns }, phase: { ...effect.phase, spread: like.phase.spread } };
  else if (known.length && preset.section !== "position") effect = { ...effect, zones: known[0]!.zones };
  const palette = colours ?? known.flatMap((e) => (e.kind.type === "colour" ? [e.kind.colours] : []))[0];
  if (effect.kind.type === "colour" && palette && (colours || !["flames", "one"].includes(preset.id))) effect = { ...effect, kind: withColours(effect.kind, palette) };

  const at = start ?? null;
  let part = { start: 0, length: span };
  if (at !== null) part = { start: at, length: Math.min(span - at, Math.max(snap, own.length ? gapAfter(own, at, span) : span)) };
  else {
    const hit = own.find((e) => e.id === block) ?? own[0];
    part = gapIn(own, span, snap) ?? (hit?.during ? { start: hit.during.start, length: hit.during.length } : part);
  }
  effect = { ...placed(effect, part, span), id: nextId(now.effects) };
  let next = lay(now.effects, effect, span, bpm);
  if (moved !== "dimmer" && needsLight(now, lights)) {
    const light = made(presetOf("full")!, { fixtures: effect.fixtures, groups: effect.groups }, zoned);
    next = insert(next, [{ ...placed(light, { start: 0, length: span }, span), id: nextId(next) }]);
  }
  change(next);
  openBlock(effect.id);
}
const gapAfter = (blocks: Effect[], at: number, span: number) => Math.min(span, ...blocks.map((e) => e.during?.start ?? 0).filter((start) => start > at)) - at;

/** Puts colors into the open block, or into all of the track, or adds an effect with them. */
export function paintWith(colours: Rgb[], to: Drop = {}) {
  const now = workNow();
  if (!now) return;
  const paint = (ids: number[]) => edit(ids, (e) => (e.kind.type === "colour" ? { kind: withColours(e.kind, colours) } : {}));
  const track = to.track ?? trackOf(now.tracks, useApp.getState().selection);
  const own = track?.rows.find((r) => r.id === "colour")?.lanes.flat() ?? [];
  const open = own.find((e) => e.id === useBench.getState().block);
  if (to.start !== undefined) {
    const hit = own.find((e) => { const [from, length] = e.during ? [e.during.start, e.during.length] : [0, now.span]; return to.start! >= from && to.start! < from + length; });
    return hit ? paint([hit.id]) : add(presetOf("flow")!, { ...to, colours });
  }
  if (open) paint([open.id]);
  else if (own.length) paint(own.map((e) => e.id));
  else add(presetOf("flow")!, { ...to, colours });
}

export function removeBlocks(ids: number[]) {
  const now = workNow();
  if (now && ids.length) change(now.effects.filter((e) => !ids.includes(e.id)));
  if (ids.includes(useBench.getState().block ?? -1)) useBench.setState({ block: null });
}

/** Puts a copy of a block on the timeline, right after another beat of it. */
export function paste(effect: Effect, start: number) {
  const now = workNow();
  if (!now || start >= now.span) return;
  const copy = { ...placed(effect, { start, length: Math.min(effect.during?.length ?? now.span, now.span - start) }, now.span), id: nextId(now.effects) };
  change(lay(now.effects, copy, now.span, tempoNow()));
  openBlock(copy.id);
}

export function cut(id: number, beat: number) {
  const now = workNow();
  if (now) change(split(now.effects, id, beat, now.span, tempoNow()));
}

export function setSpan(span: number) {
  const now = workNow();
  useBench.setState({ span });
  if (now && now.effects.some((e) => e.during)) change(stretched(now.effects, now.span, span, tempoNow()));
}

export const idsOn = (track: Track) => track.rows.flatMap((r) => r.lanes.flat().map((e) => e.id));

/** Gives a track other lights or zones. Everything on it stays. */
export function setLights(track: Track, lights: number[]) {
  const ids = idsOn(track);
  edit(ids, (e) => ({ fixtures: lights, groups: [], zones: e.zones || lights.some(zoneOf) }));
  select(lights);
}

/** Splits a track in two that do the same, so that nothing changes on the stage until one of them does. */
export function apart(track: Track, one: number[], other: number[]) {
  const now = workNow();
  if (!now || !one.length || !other.length) return;
  const ids = idsOn(track);
  const own = now.effects.filter((e) => ids.includes(e.id));
  const moved = (e: Effect, lights: number[]) => ({ ...e, fixtures: lights, groups: [], zones: true });
  const next = now.effects.map((e) => (ids.includes(e.id) ? moved(e, one) : e));
  // The second track leaves out what its zones cannot do, such as the color of a white strobe bar.
  const fits = own.filter((e) => (e.kind.type === "curve" ? e.kind.curves.some((c) => c.attribute === "dimmer" || other.some((id) => controlsAt(now.project, id).some((o) => o.attribute === c.attribute))) : canShow(now.project, other, e.kind.type)));
  const at = next.findLastIndex((e) => ids.includes(e.id)) + 1;
  change(next.toSpliced(at, 0, ...copied(next, fits, { fixtures: other, groups: [], zones: true })));
  useBench.setState({ block: null });
  select(other);
}

/** Moves a track before or after the others. Later ones win where both do something. */
export function moveTrack(track: Track, by: number) {
  const now = workNow();
  if (!now) return;
  const keys = now.tracks.map((t) => t.key);
  const from = keys.indexOf(track.key);
  const order = keys.toSpliced(from, 1).toSpliced(from + by, 0, track.key);
  change(order.flatMap((key) => now.effects.filter((e) => keyOf(e) === key)));
}

