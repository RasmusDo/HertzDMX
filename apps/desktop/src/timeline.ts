import type { Automation, Clip, ClipContent, Line, Scene, Timeline, WaveformDetail } from "./types";

export const BEATS_PER_BAR = 4;
export const MAX_SPEED = 10;
/** Marks a scene that is dragged from the scene list. */
export const SCENE_DRAG = "application/x-hertz-scene";
/** Shorter clips are too narrow to grab. */
const MIN_CLIP_MS = 50;

export const beatMs = (bpm: number) => 60_000 / bpm;
export const endOf = (clip: Clip) => clip.startMs + clip.lengthMs;
export const lengthOf = (timeline: Timeline) => Math.max(0, ...timeline.clips.map(endOf));

/** "1:05.250" */
export function clock(ms: number) {
  const whole = Math.max(0, Math.round(ms));
  const seconds = Math.floor(whole / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}.${String(whole % 1000).padStart(3, "0")}`;
}

/** "5.2" is the second beat of the fifth bar. Before the first beat the bars count down. */
export function barAndBeat(ms: number, bpm: number, firstBeatMs: number) {
  // Rounding errors must not show the end of the beat before.
  const beat = Math.floor((ms - firstBeatMs) / beatMs(bpm) + 1e-6);
  const bar = Math.floor(beat / BEATS_PER_BAR);
  return `${bar + 1}.${beat - bar * BEATS_PER_BAR + 1}`;
}

export interface Tick { ms: number; bar: boolean; label: string | null }

/** The grid lines that can be seen, never closer together than `closest` pixels. */
export function ticks(fromMs: number, toMs: number, pxPerMs: number, bpm: number, firstBeatMs: number, closest = 9): Tick[] {
  const beat = beatMs(bpm);
  let step = 1;
  while (step * beat * pxPerMs < closest) step *= step === 1 ? BEATS_PER_BAR : 2;
  let labels = BEATS_PER_BAR;
  while (labels * beat * pxPerMs < 64) labels *= 2;
  const result: Tick[] = [];
  const first = Math.ceil((Math.max(0, fromMs) - firstBeatMs) / beat / step) * step;
  for (let i = first; firstBeatMs + i * beat <= toMs; i += step) {
    result.push({ ms: firstBeatMs + i * beat, bar: i % BEATS_PER_BAR === 0, label: i % labels === 0 ? String(i / BEATS_PER_BAR + 1) : null });
  }
  return result;
}

/** The place nearest to `ms` on a grid of `beats`, or on one of `edges` when that is within `reachMs`. */
export function snap(ms: number, beats: number | null, edges: number[], reachMs: number, bpm: number, firstBeatMs: number) {
  const nearest = edges.reduce<number | null>((best, edge) => (best === null || Math.abs(edge - ms) < Math.abs(best - ms) ? edge : best), null);
  if (nearest !== null && Math.abs(nearest - ms) <= reachMs) return nearest;
  if (beats === null) return Math.max(0, ms);
  const grid = beats * beatMs(bpm);
  const place = firstBeatMs + Math.round((ms - firstBeatMs) / grid) * grid;
  // The grid can start before the timeline does.
  return place < 0 ? 0 : place;
}

/** Moves clips together. The first one stops at the start of the timeline, and lanes at the top and bottom. */
export function moveClips(clips: Clip[], byMs: number, byLanes: number, lanes: number[]): Clip[] {
  const rows = clips.map((clip) => lanes.indexOf(clip.lane));
  const ms = Math.max(byMs, -Math.min(...clips.map((clip) => clip.startMs)));
  const down = Math.min(lanes.length - 1 - Math.max(...rows), Math.max(-Math.min(...rows), byLanes));
  return clips.map((clip, i) => ({ ...clip, startMs: clip.startMs + ms, lane: lanes[rows[i]! + down]! }));
}

/** Moves one end of a clip to `ms`. Its content stays where it is, as if a cover was pulled over it. */
export function trimClip(clip: Clip, edge: "start" | "end", ms: number): Clip {
  if (edge === "end") return { ...clip, lengthMs: Math.max(MIN_CLIP_MS, ms - clip.startMs) };
  const earliest = Math.max(0, clip.startMs - clip.offsetMs);
  const start = Math.max(earliest, Math.min(ms, endOf(clip) - MIN_CLIP_MS));
  return { ...clip, startMs: start, lengthMs: endOf(clip) - start, offsetMs: clip.offsetMs + start - clip.startMs };
}

type Timing = Extract<ClipContent, { type: "scene" }>["timing"];

/** Fade and wait of every step in milliseconds. A step that waits for the user has an endless wait. */
export function stepTimes(scene: Scene, timing: Timing, bpm: number) {
  return scene.steps.map((step) => {
    const own = timing.find((t) => t.step === step.id);
    const ms = (time: { unit: string; value?: number }) =>
      time.unit === "user" ? Infinity : time.unit === "beats" ? time.value! * beatMs(bpm) : time.value!;
    return { step: step.id, fade: ms(own?.fade ?? step.fade), wait: ms(own?.wait ?? step.wait) };
  });
}

/** How long a new clip of the scene is: one time through, and at least a bar. */
export function sceneLength(scene: Scene, bpm: number) {
  const once = stepTimes(scene, [], bpm).reduce((sum, step) => sum + step.fade + step.wait, 0);
  const bar = BEATS_PER_BAR * beatMs(bpm);
  return Number.isFinite(once) && once > 0 ? Math.max(bar, once) : 2 * bar;
}

/** Where steps begin inside a clip, in milliseconds from its left edge. */
export function stepStarts(clip: Clip, scene: Scene, bpm: number): { ms: number; index: number }[] {
  if (clip.content.type !== "scene") return [];
  const times = stepTimes(scene, clip.content.timing, bpm);
  const lap = times.reduce((sum, step) => sum + step.fade + step.wait, 0);
  const to = clip.offsetMs + clip.lengthMs;
  const looped = scene.loop && Number.isFinite(lap) && lap > 0;
  const starts: { ms: number; index: number }[] = [];
  for (let start = looped ? Math.floor(clip.offsetMs / lap) * lap : 0; start < to; start += lap) {
    let at = start;
    for (const [index, step] of times.entries()) {
      if (at >= clip.offsetMs && at < to) starts.push({ ms: at - clip.offsetMs, index });
      // More marks than this are only noise.
      if (starts.length >= 500) return starts;
      at += step.fade + step.wait;
    }
    if (!looped) break;
  }
  return starts;
}

function lineMix(line: Line, t: number): number {
  if (line.type === "linear") return t;
  if (line.type === "smooth") return t * t * (3 - 2 * t);
  if (line.type !== "bezier") return 0;
  const axis = (a: number, b: number, at: number) => 3 * (1 - at) ** 2 * at * a + 3 * (1 - at) * at * at * b + at ** 3;
  let [low, high] = [0, 1];
  for (let i = 0; i < 20; i++) {
    const middle = (low + high) / 2;
    if (axis(line.from[0], line.to[0], middle) < t) low = middle;
    else high = middle;
  }
  return axis(line.from[1], line.to[1], (low + high) / 2);
}

/** The value of a curve, the same as `Automation::at` in hertz-model. */
export function valueAt(curve: Automation, ms: number): number {
  const next = curve.findIndex((point) => point.atMs > ms);
  const from = curve[next < 0 ? curve.length - 1 : next - 1];
  if (!from) return curve[0]?.value ?? 1;
  const to = next < 0 ? undefined : curve[next];
  return to ? from.value + (to.value - from.value) * lineMix(from.line, (ms - from.atMs) / (to.atMs - from.atMs)) : from.value;
}

/** Points to draw a curve with, between two times. */
export function drawCurve(curve: Automation, fromMs: number, toMs: number): { ms: number; value: number }[] {
  const times = [fromMs, toMs];
  curve.forEach((point, i) => {
    const next = curve[i + 1];
    times.push(point.atMs);
    if (!next || point.line.type === "linear") return;
    if (point.line.type === "hold") return void times.push(next.atMs - 0.001);
    for (let part = 1; part < 16; part++) times.push(point.atMs + ((next.atMs - point.atMs) * part) / 16);
  });
  return times.filter((ms) => ms >= fromMs && ms <= toMs).sort((a, b) => a - b).map((ms) => ({ ms, value: valueAt(curve, ms) }));
}

export type CurveName = "level" | "speed";

/** The curve of a clip that is being edited. Sound has a volume and no speed. */
export function curveOf(content: ClipContent, name: CurveName): Automation | null {
  if (content.type === "audio") return name === "level" ? content.volume : null;
  return name === "level" ? content.opacity : content.speed;
}

export function withCurve(clip: Clip, name: CurveName, curve: Automation): Clip {
  const points = [...curve].sort((a, b) => a.atMs - b.atMs);
  const { content } = clip;
  if (content.type === "audio") return { ...clip, content: { ...content, volume: points } };
  return { ...clip, content: { ...content, [name === "level" ? "opacity" : "speed"]: points } };
}

/** Fades the clip in or out over `ms`, in place of what its curve did there. */
export function fadeClip(clip: Clip, side: "in" | "out", ms: number): Clip {
  const curve = curveOf(clip.content, "level")!;
  const length = Math.min(ms, clip.lengthMs / 2);
  const [from, to] = side === "in"
    ? [clip.offsetMs, clip.offsetMs + length]
    : [clip.offsetMs + clip.lengthMs - length, clip.offsetMs + clip.lengthMs];
  const line: Line = { type: "linear" };
  const kept = curve.filter((point) => point.atMs < from || point.atMs > to);
  const points = side === "in"
    ? [{ atMs: from, value: 0, line }, { atMs: to, value: valueAt(curve, to), line }]
    : [{ atMs: from, value: valueAt(curve, from), line }, { atMs: to, value: 0, line }];
  return withCurve(clip, "level", [...kept, ...points]);
}

/** Between 0 at the bottom and 1 at the top. Normal speed is about a third up, so slower and faster both have room. */
export const heightOf = (name: CurveName, value: number) => (name === "level" ? value : Math.sqrt(value / MAX_SPEED));
export const valueFrom = (name: CurveName, height: number) => {
  const inside = Math.min(1, Math.max(0, height));
  return name === "level" ? Math.round(inside * 100) / 100 : Math.round(inside * inside * MAX_SPEED * 20) / 20;
};

/** The fewest slices that still fill every pixel. */
export const detailFor = (pxPerMs: number): WaveformDetail => (pxPerMs * 1000 > 40 ? 200 : pxPerMs * 1000 > 5 ? 40 : 5);
