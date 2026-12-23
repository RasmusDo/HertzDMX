import { expect, test } from "vitest";
import type { During, Effect } from "../types";
import { zoneId } from "../zones";
import { gapIn, insert, lay, loopOf, placed, placeOn, split, stretched, tracksFrom } from "./blocks";
import { made, presetOf } from "./looks";

const BPM = 120;
const block = (id: number, look: string, start: number, length: number, fixtures = [1, 2], part: Partial<During> = {}): Effect =>
  ({ ...placed(made(presetOf(look)!, { fixtures, groups: [] }, false), { start, length, ...part }, 16), id });
const parts = (effects: Effect[]) => effects.map((e) => [e.id, e.during!.start, e.during!.length]);

test("lights with the same effects share a track, with a row for each function", () => {
  const bar = zoneId(1, 1);
  const effects = [block(1, "flow", 0, 16), block(2, "wave", 0, 8), block(3, "chase", 8, 8), block(4, "wave", 0, 16, [2, 1]), block(5, "strobe", 12, 4, [bar])];
  const [lights, zones, ...rest] = tracksFrom(effects, [], 16);
  expect(rest).toEqual([]);
  expect(lights!.rows.map((r) => [r.id, r.lanes.map((l) => l.map((e) => e.id))])).toEqual([["dimmer", [[2, 3], [4]]], ["colour", [[1]]]]);
  expect([lights!.sub, zones!.sub, zones!.lights]).toEqual([false, true, [bar]]);
  // A group stays one, also when it gets other lights.
  const grouped = { ...block(6, "wave", 0, 4, []), groups: [7] };
  expect(tracksFrom([grouped], [{ id: 7, name: "Heads", folder: "", fixtures: [3, 4] }], 16)[0]).toMatchObject({ groups: [7], lights: [3, 4] });
});

test("an effect without a part plays in the whole loop", () => {
  const always: Effect = { ...block(1, "wave", 0, 8), during: undefined };
  expect(placeOn(always, 16)).toEqual({ start: 0, length: 16 });
  expect([loopOf([always]), loopOf([always, block(2, "wave", 0, 4)])]).toEqual([null, 16]);
});

test("a block makes room for itself, and what is left goes on without a jump", () => {
  const wave = block(1, "wave", 0, 16, [1, 2], { from: 0, to: 1, fadeIn: 2, fadeOut: 2 });
  const next = lay([wave], block(2, "chase", 6, 4), 16, BPM);
  expect(parts(next)).toEqual([[1, 0, 6], [3, 10, 6], [2, 6, 4]]);
  // Its round takes 4 beats, and 10 of them have passed.
  expect(next[1]!.phase.start).toBe(-180);
  expect(next[0]!.during).toMatchObject({ fadeIn: 2, fadeOut: 0, from: 0, to: 0.375 });
  expect(next[1]!.during).toMatchObject({ fadeIn: 0, fadeOut: 2, from: 0.625, to: 1 });
  // Other lights, other functions and blocks that played together before stay as they are.
  const others = [block(1, "wave", 0, 8), block(2, "flow", 0, 8), block(3, "wave", 0, 8, [3])];
  expect(lay(others, block(4, "chase", 0, 8), 16, BPM, [1])).toEqual([...others.slice(0, 2), block(4, "chase", 0, 8), others[2]]);
  // A block that is covered goes away.
  expect(parts(lay([block(1, "wave", 4, 2)], block(2, "chase", 0, 8), 16, BPM))).toEqual([[2, 0, 8]]);
});

test("whole lights go below their zones", () => {
  const zones = block(1, "spin", 0, 16, [zoneId(1, 1)]);
  expect(insert([zones], [block(2, "full", 0, 16, [1])]).map((e) => e.id)).toEqual([2, 1]);
  expect(insert([zones], [block(2, "full", 0, 16, [3])]).map((e) => e.id)).toEqual([1, 2]);
});

test("blocks can be split, and the loop made longer or shorter", () => {
  expect(parts(split([block(1, "wave", 2, 8)], 1, 5, 16, BPM))).toEqual([[1, 2, 3], [2, 5, 5]]);
  expect(split([block(1, "wave", 2, 8)], 1, 12, 16, BPM)).toHaveLength(1);
  const effects = [block(1, "wave", 0, 16), block(2, "chase", 12, 4)];
  const long = stretched(effects, 16, 32, BPM);
  expect(parts(long)).toEqual([[1, 0, 16], [3, 16, 16], [2, 12, 4], [4, 28, 4]]);
  expect(new Set(long.map((e) => e.during!.every))).toEqual(new Set([32]));
  expect(parts(stretched(effects, 16, 8, BPM))).toEqual([[1, 0, 8]]);
});

test("a new block takes the first free beats", () => {
  expect(gapIn([], 16, 1)).toEqual({ start: 0, length: 16 });
  expect(gapIn([block(1, "wave", 0, 4), block(2, "wave", 10, 6)], 16, 1)).toEqual({ start: 4, length: 6 });
  expect(gapIn([block(1, "wave", 0, 16)], 16, 1)).toBeNull();
});
