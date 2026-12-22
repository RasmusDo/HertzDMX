import { expect, test } from "vitest";
import type { Fixture } from "../types";
import type { Plan } from "./types";
import { leftOut, summary } from "./words";

const plan: Plan = {
  scenes: [{ scene: 1, name: "Ocean wave", folder: "Ocean", energy: "groove" }], groups: 3, presets: 0, palettes: 1,
  leftOut: [{ fixture: 1, reason: "fog" }, { fixture: 2, reason: "laser" }, { fixture: 3, reason: "laser" }],
};

test("the summary leaves out what is not added", () => {
  expect(summary(plan)).toBe("1 scene, 3 groups and 1 palette");
});

test("lights that are left out are named with the reason", () => {
  const fixtures = ["Haze", "Laser 1", "Laser 2"].map((name, i) => ({ id: i + 1, name }) as Fixture);
  expect(leftOut(plan, fixtures)).toBe("Left out: Haze (smoke and haze) and Laser 1 and Laser 2 (lasers).");
  expect(leftOut({ ...plan, leftOut: [] }, fixtures)).toBe("");
});
