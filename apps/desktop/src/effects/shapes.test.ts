import { expect, test } from "vitest";
import type { Path } from "../types";
import { addPoint, between, gradient, holdPart, movePoints, pathAt, type Point, progress, sample, stretch, unplace } from "./shapes";

const point = (x: number, y: number, line: Point["line"] = { type: "linear" }): Point => ({ x, y, line });

test("a curve has the height that the engine plays", () => {
  const points = [point(0.25, 0), point(0.5, 1, { type: "hold" }), point(0.75, 0.5, { type: "smooth" }), point(1, 0)];
  expect([0, 0.375, 0.6, 0.875, 1].map((x) => sample(points, x))).toEqual([0, 0.5, 1, 0.25, 0]);
  // CSS ease-in-out is halfway at half time.
  const eased = [point(0, 0, { type: "bezier", from: [0.42, 0], to: [0.58, 1] }), point(1, 1)];
  expect(sample(eased, 0.5)).toBeCloseTo(0.5, 4);
  expect(sample(eased, 0.25)).toBeCloseTo(0.129, 3);
});

test("a path is sized and turned, and a place on it can be found again", () => {
  const path: Path = { shape: { type: "circle" }, size: [0.4, 0.2], center: [0.5, 0.5], rotation: 90 };
  const [x, y] = pathAt(path, 0);
  expect([x, y].map((v) => Math.round(v * 1000) / 1000)).toEqual([0, 0.2]);
  expect(unplace(path, [x, y])).toEqual([0.5, 0]);
  expect(unplace(path, [0, 9])).toEqual([0.5, 0]);
});

test("lights follow each other by the spread, and a curve that plays once stops at its end", () => {
  const effect = { phase: { start: 0, spread: 360 }, kind: { type: "curve", curves: [], duration: { unit: "beats", value: 2 }, loop: true, blend: "replace", random: null } } as const;
  const at = (loop: boolean) => [0, 1, 2, 3].map((i) => progress({ ...effect, kind: { ...effect.kind, curves: [], loop } }, 1.5, i, 4));
  expect(at(true)).toEqual([0.5, 0.25, 0, 0.75]);
  expect(at(false)).toEqual([1, 1, 1, 0.75]);
});

test("hold and fade can be measured in different units", () => {
  const delay = { unit: "beats", value: 1 } as const;
  expect(holdPart({ delay, fade: { unit: "ms", value: 1500 } }, 120)).toBe(0.25);
  expect(gradient([[1, 0, 0], [0, 0, 1]], 0.5)).toBe("linear-gradient(to right, #ff0000 0% 25%, #0000ff 50%, #0000ff 50% 75%, #ff0000 100%)");
});

test("moved points stay in order and inside the graph", () => {
  const points = [point(0, 0), point(0.5, 0.5), point(0.6, 0.9), point(1, 0)];
  expect(movePoints(points, [1], 0.4, 0.2).map((p) => [p.x, p.y])).toEqual([[0, 0], [0.6, 0.7], [0.6, 0.9], [1, 0]]);
  expect(movePoints(points, [1, 2], 0.2, 0.3).map((p) => [p.x, p.y])).toEqual([[0, 0], [0.7, 0.6], [0.8, 1], [1, 0]]);
  const [added, index] = addPoint(points, 0.55, 2);
  expect([index, added[2]]).toEqual([2, point(0.55, 1)]);
  expect(between(points, 0.5, 0.95).map((p) => p.y)).toEqual([0.5, 0.75, 0.95, 0.5]);
});

test("an effect can take longer or shorter", () => {
  const time = (value: number) => ({ unit: "beats", value }) as const;
  expect(stretch({ type: "colour", colours: [], delay: time(1), fade: time(0) }, 0.5)).toMatchObject({ delay: time(0.5), fade: time(0) });
  const random = { type: "curve", curves: [], duration: time(1), loop: true, blend: "replace", random: { every: time(0.5), lights: 2 } } as const;
  expect(stretch({ ...random, curves: [] }, 2)).toMatchObject({ duration: time(2), random: { every: time(1), lights: 2 } });
});
