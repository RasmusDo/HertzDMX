import { expect, test } from "vitest";
import { lightsOf, nameOf, type Now, valueOf } from "./touchActions";
import type { Action } from "./types";

const project = {
  fixtures: [], profiles: [], timelines: [], masters: [{ id: 3, name: "Movers", kind: { type: "speed" } }], controls: { layers: [] },
  groups: [{ id: 1, name: "Heads", fixtures: [4, 5] }], scenes: [{ id: 1, name: "Sunset" }],
  presets: [{ id: 1, name: "Red", kind: { type: "values", values: {}, own: {} } }, { id: 2, name: "All", kind: { type: "selection", fixtures: [4], groups: [] } }],
};
const now = (part: object = {}, scenes: object[] = [], selection: number[] = []) => ({
  show: { project, programmerPresets: [], groupMasters: {}, speeds: {}, grandMaster: 0.5, blackout: false, ...part },
  live: { scenes, timelines: [] }, controls: null, selection,
}) as unknown as Now;
const red: Action = { type: "preset", preset: 1, fixtures: [], groups: [] };

test("a preset is for its own lights, or else for the selected ones", () => {
  expect(lightsOf(red, now({}, [], [7]))).toEqual([7]);
  expect(lightsOf({ ...red, fixtures: [4, 9], groups: [1] }, now({}, [], [7]))).toEqual([4, 9, 5]);
  expect(valueOf(red, now())).toBeNull();
  const used = { programmerPresets: [{ preset: 1, fixtures: [4, 5] }] };
  expect(valueOf(red, now(used, [], [4]))).toBe(1);
  expect(valueOf(red, now(used, [], [4, 7]))).toBe(0);
});

test("picking lights needs no selection", () => expect(valueOf({ ...red, preset: 2 }, now())).toBe(0));

test("a scene that fades out counts as stopped", () => {
  const scene: Action = { type: "scene", scene: 1 }, level: Action = { type: "sceneLevel", scene: 1 };
  expect(valueOf(scene, now({}, [{ scene: 1, phase: "hold", level: 0.4 }]))).toBe(1);
  expect(valueOf(level, now({}, [{ scene: 1, phase: "hold", level: 0.4 }]))).toBe(0.4);
  expect(valueOf(scene, now({}, [{ scene: 1, phase: "fadeOut", level: 0.4 }]))).toBe(0);
  expect(valueOf(level, now())).toBeNull();
});

test("things without a label are called after what they control", () => {
  expect(nameOf({ type: "nextStep", scene: 1 }, now().show!.project)).toBe("Sunset: next");
  expect(nameOf({ type: "tapTempo", master: 3 }, now().show!.project)).toBe("Tap Movers");
  expect(nameOf({ type: "speed", master: 0 }, now().show!.project)).toBe("Speed");
});
