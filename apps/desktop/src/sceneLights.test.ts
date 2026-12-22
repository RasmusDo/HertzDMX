import { expect, test } from "vitest";
import { lightsText, sceneLights } from "./sceneLights";
import type { Scene } from "./types";

const project = {
  fixtures: [1, 2, 3, 4, 5, 6].map((id) => ({ id })),
  groups: [{ id: 1, name: "Left heads", fixtures: [1] }, { id: 2, name: "Heads", fixtures: [1, 2] }, { id: 3, name: "PARs", fixtures: [3, 4] }, { id: 4, name: "Bar", fixtures: [5] }],
};
const text = (...lights: number[]) => lightsText(new Set(lights), project);

test("finds lights in values, presets and effects of every step", () => {
  const steps = [
    { look: { values: { 6: {} }, presets: [{ preset: 1, fixtures: [5] }], effects: [] } },
    { look: { values: {}, presets: [], effects: [{ fixtures: [4], groups: [2] }] } },
  ];
  expect([...sceneLights({ steps } as unknown as Scene, project)].sort()).toEqual([1, 2, 4, 5, 6]);
});

test("names groups when they say it all, with the largest ones first", () => {
  expect(text(1, 2)).toBe("Heads");
  expect(text(1, 2, 3, 4)).toBe("Heads, PARs");
  expect(text(1, 2, 6)).toBe("3 lights");
  expect(text(1, 2, 3, 4, 5)).toBe("5 lights");
  expect(text(1, 2, 3, 4, 5, 6)).toBe("All lights");
  expect(text(6)).toBe("1 light");
  expect(text()).toBe("No lights");
});
