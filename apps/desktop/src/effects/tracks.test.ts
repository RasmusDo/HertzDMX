import { expect, test } from "vitest";
import type { Effect } from "../types";
import { holdPart, type Rgb } from "./shapes";
import { beats, beatText, between, boxesText, boxSize, FIRST, fresh, lengthOf, painted, randomly, reboxed, scaled, STARTS, tracksOf, travel, withLength } from "./tracks";

const [R, G, B]: Rgb[] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const colour = FIRST.colour as Extract<Effect["kind"], { type: "colour" }>;
const wave = FIRST.dimmer as Extract<Effect["kind"], { type: "curve" }>;

test("a color can be put on any beat", () => {
  expect(boxSize(colour, 120)).toBe(1);
  expect(painted([R!, R!, R!, R!], [2], [G!])).toEqual([R, R, G, R]);
  expect(painted([R!, R!, R!, R!], [3, 1, 2], [G!, B!])).toEqual([R, G, B, G]);
  // The track shows a round of 4 boxes more than once.
  expect(between(6, 5, 4)).toEqual([1, 2]);
  expect(between(3, 5, 4)).toEqual([0, 1, 3]);
  expect(between(0, 9, 4)).toEqual([0, 1, 2, 3]);
});

test("smaller boxes keep the colors where they are, and the length too", () => {
  const soft = { ...colour, colours: [R!, B!], delay: beats(1), fade: beats(3) };
  const small = reboxed(soft, 1, 120);
  expect(small.colours).toEqual([R, R, R, R, B, B, B, B]);
  expect([lengthOf(small, 120), holdPart(small, 120)]).toEqual([8, 0.25]);
  expect(reboxed(small, 4, 120).colours).toEqual([R, B]);
  expect(lengthOf(withLength(small, beats(16), 120), 120)).toBe(16);
  expect(lengthOf(scaled(small, 0.5), 120)).toBe(4);
});

test("beats are named the way people count them", () => {
  expect([0.5, 1.25, 3, 2.667].map(beatText)).toEqual(["½", "1¼", "3", "2.67"]);
  expect([boxesText([2], 1), boxesText([0, 1], 2), boxesText([1], 0.5), boxesText([0, 2, 4], 1), boxesText([0], 2)])
    .toEqual(["Beat 3", "Beats 1 to 4", "Beat 1½", "Beats 1, 3 and 5", "Beats 1 to 2"]);
});

test("a wave that turns random starts as many lights as before, and goes back", () => {
  expect(randomly(wave, 8, 120)).toEqual({ every: beats(0.5), lights: 1 });
  expect(randomly(wave, 64, 120)).toEqual({ every: beats(0.25), lights: 4 });
  const effect = fresh(wave, [1, 2], { direction: "right" });
  const random = { ...effect, ...travel(effect, { direction: "random" }, 2, 120) };
  expect(random.kind).toMatchObject({ random: { every: beats(2), lights: 1 } });
  expect(travel(random, { direction: "left" }, 2, 120)).toMatchObject({ pattern: { direction: "left" }, kind: { random: null } });
  // Colors keep one mixed order.
  expect(travel({ ...effect, kind: colour, phase: { start: 0, spread: 0 } }, { direction: "random" }, 2, 120)).toMatchObject({ pattern: { direction: "random" }, phase: { spread: 360 } });
});

test("tracks are the effects of the selected lights, with the dimmer first", () => {
  const effects = [{ ...fresh(colour, [1, 2], {}), id: 1 }, { ...fresh(wave, [], {}), groups: [7], id: 2 }, { ...fresh(wave, [3], {}), id: 3 }];
  const groups = [{ id: 7, name: "Heads", folder: "", fixtures: [2] }];
  const ids = (lights: number[]) => tracksOf(effects, groups, lights).map((e) => e.id);
  expect([ids([2]), ids([3]), ids([])]).toEqual([[2, 1], [3], [2, 3, 1]]);
  expect(STARTS.map((s) => s.name)).toContain("Random pulse");
});
