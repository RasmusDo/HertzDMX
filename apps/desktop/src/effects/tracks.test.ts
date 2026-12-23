import { expect, test } from "vitest";
import type { Effect } from "../types";
import { made, presetOf } from "./looks";
import { beats, beatText, randomly, travel, withLength, lengthOf } from "./tracks";

const wave = presetOf("wave")!;
const curve = wave.kind as Extract<Effect["kind"], { type: "curve" }>;

test("beats are named the way people count them", () => {
  expect([0.5, 1.25, 3, 2.667].map(beatText)).toEqual(["½", "1¼", "3", "2.67"]);
  expect(lengthOf(withLength(presetOf("flow")!.kind, beats(16), 120), 120)).toBe(16);
});

test("a wave that turns random starts as many lights as before, and goes back", () => {
  expect(randomly(curve, 8, 120)).toEqual({ every: beats(0.5), lights: 1 });
  expect(randomly(curve, 64, 120)).toEqual({ every: beats(0.25), lights: 4 });
  const effect = made(wave, { fixtures: [1, 2], groups: [] }, false);
  const random = { ...effect, ...travel(effect, { direction: "random" }, 2, 120) };
  expect(random.kind).toMatchObject({ random: { every: beats(2), lights: 1 } });
  expect(travel(random, { direction: "left" }, 2, 120)).toMatchObject({ pattern: { direction: "left" }, kind: { random: null } });
  // Colors keep one mixed order.
  expect(travel({ ...effect, kind: presetOf("flow")!.kind, phase: { start: 0, spread: 0 } }, { direction: "random" }, 2, 120)).toMatchObject({ pattern: { direction: "random" }, phase: { spread: 360 } });
});
