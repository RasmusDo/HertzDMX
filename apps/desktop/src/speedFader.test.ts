import { expect, test } from "vitest";
import { placeOf, speedAt } from "./speedFader";

test("the speed fader has normal speed in the middle", () => {
  expect([0, 0.25, 0.5, 0.75, 1].map(speedAt)).toEqual([0, 0.5, 1, 2, 4]);
  for (const speed of [0, 0.3, 1, 1.7, 4]) expect(speedAt(placeOf(speed))).toBeCloseTo(speed);
  // Speeds above that can be set under Masters.
  expect(placeOf(10)).toBe(1);
});
