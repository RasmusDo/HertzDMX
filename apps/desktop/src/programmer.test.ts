import { expect, test } from "vitest";
import { programmed } from "./programmer";
import type { Preset } from "./types";

const preset = (id: number, kind: Preset["kind"]): Preset => ({ id, name: "", page: 0, slot: id, fade: null, kind });

test("faders show what presets set, and values set by hand on top", () => {
  const presets = [
    preset(1, { type: "values", values: { red: 1, green: 0 }, own: { 2: { green: 0.5 } } }),
    preset(2, { type: "look", look: { values: { 1: { pan: 0.2 } }, presets: [{ preset: 1, fixtures: [1] }], effects: [] } }),
  ];
  const programmerPresets = [{ preset: 1, fixtures: [2] }, { preset: 2, fixtures: [] }];
  const show = { project: { presets }, programmerPresets, programmer: { 2: { red: 0.3 } } };
  expect(programmed(show, 1)).toEqual({ red: 1, green: 0, pan: 0.2 });
  expect(programmed(show, 2)).toEqual({ red: 0.3, green: 0.5 });
  expect(programmed(show, 3)).toEqual({});
});
