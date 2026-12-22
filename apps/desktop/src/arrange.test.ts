import { expect, test } from "vitest";
import { arrange, pick } from "./arrange";
import type { Fixture } from "./types";

const at = (id: number, x: number, y: number) => ({ id, x, y }) as Fixture;

test("lights line up in the order they were picked", () => {
  const lights = [at(3, 5, 2), at(1, 2, 4), at(2, 9, 9)];
  expect(arrange(lights, "row")).toEqual([[3, 2, 2], [1, 3, 2], [2, 4, 2]]);
  expect(arrange(lights, "grid")).toEqual([[3, 2, 2], [1, 3, 2], [2, 2, 3]]);
  expect(arrange(lights, "mirror")).toEqual([[3, 6, 2], [1, 9, 4], [2, 2, 9]]);
  expect(arrange(lights, "turn")).toEqual([[3, 9, 5], [1, 7, 2], [2, 2, 9]]);
  expect(arrange([at(1, 0, 0), at(2, 1, 0)], "circle")).toEqual([[1, 1, 0], [2, 1, 2]]);
});

test("part of a selection can be picked", () => {
  expect(pick([4, 2, 9], [], "odd")).toEqual([4, 9]);
  expect(pick([4, 2, 9], [], "even")).toEqual([2]);
  expect(pick([2], [1, 2, 3], "invert")).toEqual([1, 3]);
  expect(pick([1, 2, 3], [], "shuffle", () => 0)).toEqual([2, 3, 1]);
});
