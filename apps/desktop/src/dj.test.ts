import { expect, test } from "vitest";
import { duration } from "./dj";

test("a position in a track is shown in minutes and seconds", () => {
  expect([0, 999, 36_244, 187_000, 3_725_000].map(duration)).toEqual(["0:00", "0:00", "0:36", "3:07", "62:05"]);
});
