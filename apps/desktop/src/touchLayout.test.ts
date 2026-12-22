import { expect, test } from "vitest";
import { freePlace, moved, reshaped, resized } from "./touchLayout";

const box = { x: 14, y: 0, width: 2, height: 1 };

test("nothing leaves the page", () => {
  expect(moved(box, 5, -3)).toEqual(box);
  expect(moved(box, -20, 20)).toEqual({ ...box, x: 0, y: 8 });
  expect(resized(box, 5, 20)).toEqual({ ...box, height: 9 });
  expect(resized(box, -9, -9)).toEqual({ ...box, width: 1 });
});

test("a new item goes to the first free place", () => {
  expect(freePlace([], 2, 1)).toEqual({ x: 0, y: 0, width: 2, height: 1 });
  expect(freePlace([{ x: 0, y: 0, width: 15, height: 1 }], 2, 1)).toEqual({ x: 0, y: 1, width: 2, height: 1 });
  expect(freePlace([{ x: 0, y: 0, width: 16, height: 9 }], 1, 1)).toBeNull();
});

test("a button that turns into a fader does not cover anything while there is room", () => {
  expect(reshaped(box, [], 1, 4)).toEqual({ x: 14, y: 0, width: 1, height: 4 });
  expect(reshaped({ ...box, y: 8 }, [], 1, 4)).toEqual({ x: 14, y: 5, width: 1, height: 4 });
  expect(reshaped(box, [{ x: 13, y: 2, width: 3, height: 1 }], 1, 4)).toEqual({ x: 0, y: 0, width: 1, height: 4 });
});
