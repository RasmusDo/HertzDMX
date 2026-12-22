import { expect, test } from "vitest";
import { barAndBeat, clock, drawCurve, fadeClip, moveClips, sceneLength, snap, stepStarts, ticks, trimClip, valueAt } from "./timeline";
import type { Clip, Scene } from "./types";

const clip = (part: Partial<Clip> = {}): Clip => ({
  id: 1, lane: 1, startMs: 1000, lengthMs: 2000, offsetMs: 500, content: { type: "audio", media: "a", volume: [] }, ...part,
});
const scene = (loop: boolean): Scene => ({
  id: 1, name: "S", loop, fadeOut: { unit: "ms", value: 0 }, beatMaster: 0, speedMaster: 0, restartEffects: false, folder: "",
  steps: [1, 2].map((id) => ({ id, name: "", fade: { unit: "ms", value: 100 }, wait: { unit: "beats", value: 1 }, look: { values: {}, presets: [], effects: [] } })),
}) as unknown as Scene;

test("shows places as time and as bars", () => {
  expect(clock(65_250)).toBe("1:05.250");
  expect(clock(59_999.9)).toBe("1:00.000");
  expect(barAndBeat(0, 120, 0)).toBe("1.1");
  expect(barAndBeat(2500, 120, 0)).toBe("2.2");
  expect(barAndBeat(0, 120, 500)).toBe("0.4");
});

test("the grid gets coarser instead of crowded", () => {
  const near = ticks(0, 2000, 0.1, 120, 0);
  expect(near.map((t) => t.ms)).toEqual([0, 500, 1000, 1500, 2000]);
  expect(near.map((t) => t.label)).toEqual(["1", null, null, null, "2"]);
  const far = ticks(0, 600_000, 0.001, 120, 0);
  expect(far.length).toBeLessThan(70);
  expect(far.every((t) => t.bar)).toBe(true);
});

test("snaps to the grid and to edges that are close", () => {
  expect(snap(740, 1, [], 50, 120, 0)).toBe(500);
  expect(snap(740, 1, [760], 50, 120, 0)).toBe(760);
  expect(snap(740, null, [900], 50, 120, 0)).toBe(740);
  expect(snap(10, 4, [], 5, 120, -300)).toBe(0);
});

test("clips keep their distance and stay on the timeline", () => {
  const moved = moveClips([clip(), clip({ id: 2, lane: 2, startMs: 3000 })], -5000, 5, [1, 2, 3]);
  expect(moved.map((c) => [c.startMs, c.lane])).toEqual([[0, 2], [2000, 3]]);
});

test("trimming the start keeps the sound in place", () => {
  expect(trimClip(clip(), "start", 1200)).toMatchObject({ startMs: 1200, lengthMs: 1800, offsetMs: 700 });
  // There is nothing before the start of the sound.
  expect(trimClip(clip(), "start", 0)).toMatchObject({ startMs: 500, lengthMs: 2500, offsetMs: 0 });
  expect(trimClip(clip(), "end", 0).lengthMs).toBe(50);
});

test("finds the steps of a scene inside a clip", () => {
  const content: Clip["content"] = { type: "scene", scene: 1, timing: [], opacity: [], speed: [] };
  const starts = (loop: boolean) => stepStarts(clip({ content, offsetMs: 300, lengthMs: 1500 }), scene(loop), 120).map((s) => [s.ms, s.index]);
  expect(starts(false)).toEqual([[300, 1]]);
  expect(starts(true)).toEqual([[300, 1], [900, 0]]);
  expect(sceneLength(scene(true), 120)).toBe(2000);
});

test("curves hold their ends, and a fade replaces what was there", () => {
  const curve = [{ atMs: 100, value: 0, line: { type: "linear" as const } }, { atMs: 200, value: 1, line: { type: "hold" as const } }];
  expect([0, 150, 900].map((ms) => valueAt(curve, ms))).toEqual([0, 0.5, 1]);
  expect(valueAt([], 5)).toBe(1);
  expect(drawCurve(curve, 0, 300).map((p) => p.value)).toEqual([0, 0, 1, 1]);
  const faded = fadeClip(fadeClip(clip(), "in", 400), "in", 200);
  expect(faded.content).toMatchObject({ volume: [{ atMs: 500, value: 0 }, { atMs: 700, value: 0.5 }, { atMs: 900, value: 1 }] });
});
