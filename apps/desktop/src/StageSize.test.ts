import { expect, test } from "vitest";
import { sizeAt } from "./StageSize";

test("the size slider reaches normal, half and four times the size exactly", () => {
  expect([-1, 0, 1, 2].map(sizeAt)).toEqual([0.5, 1, 2, 4]);
});
