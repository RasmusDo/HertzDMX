import { expect, test } from "vitest";
import { contentsOf, nameLights } from "./contents";
import type { Effect, Fixture, Group, Look, Preset } from "./types";

const group = (id: number, name: string, fixtures: number[]): Group => ({ id, name, fixtures, folder: "" });
const project = {
  fixtures: [1, 2, 3, 4].map((id) => ({ id }) as Fixture),
  groups: [group(1, "Left head", [1]), group(2, "Heads", [1, 2]), group(3, "PARs", [3])],
  profiles: [],
  presets: [{ id: 1, name: "", page: 0, slot: 0, fade: null, kind: { type: "values", values: { zoom: 1 }, own: { 3: { red: 1 } } } }] satisfies Preset[],
};
const look = (part: Partial<Look>): Look => ({ values: {}, presets: [], effects: [], ...part });
const effect = (part: Pick<Effect, "fixtures" | "groups" | "kind">): Effect => ({ id: 1, zones: false, phase: { start: 0, spread: 0 }, pattern: { direction: "picked", mirror: false, together: 1, repeat: 0 }, beatMaster: null, speedMaster: null, ...part });

test("a look controls the lights of its values, effects, groups and presets", () => {
  const time = { unit: "beats", value: 1 } as const;
  const rainbow = effect({ fixtures: [], groups: [2], kind: { type: "colour", colours: [], delay: time, fade: time } });
  expect(contentsOf(project, [look({ values: { 4: { dimmer: 1 }, 1: {}, 9: { dimmer: 1 } } })])).toEqual({ lights: [4], categories: ["Dimmer"] });
  expect(contentsOf(project, [look({ effects: [rainbow] }), look({ presets: [{ preset: 1, fixtures: [3] }] })])).toEqual({ lights: [1, 2, 3], categories: ["Color", "Beam"] });
});

test("lights are named by the groups that they fill", () => {
  expect(nameLights(project, [1, 2, 3])).toBe("Heads and PARs, 3 lights");
  expect(nameLights(project, [1])).toBe("Left head, 1 light");
  expect(nameLights(project, [2, 3])).toBe("2 lights");
});
