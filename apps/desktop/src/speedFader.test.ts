import { expect, test } from "vitest";
import { placeOf, speedAt } from "./speedFader";

test("the speed fader has normal speed in the middle", () => {
  expect([0, 0.25, 0.5, 1].map(speedAt)).toEqual([0, 0.5, 1, 10]);
  for (const speed of [0, 0.3, 1, 1.7, 10]) expect(speedAt(placeOf(speed))).toBeCloseTo(speed);
});
