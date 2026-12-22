import { expect, test } from "vitest";
import { mayPress } from "./keys";
import { actionFrom, actionValue, addLayer, addMapping, brief, changeMapping, clashes, controlsFor, describe, removeLayer, words } from "./mappings";
import type { Action, Control, ControlMap } from "./types";

const fader: Control = { type: "midi", device: "Pad", address: { type: "cc", channel: 1, controller: 7 }, kind: { type: "fader" } };

test("new mappings get a free ID and an action that suits the control", () => {
  let map = addMapping({ layers: [], mappings: [] }, fader);
  map = addMapping(map, { type: "key", code: "KeyB" });
  expect(map.mappings.map((m) => [m.id, m.action.type])).toEqual([[1, "grandMaster"], [2, "blackout"]]);
});

test("removing a layer leaves no mapping that points to it", () => {
  let map = addLayer({ layers: [], mappings: [] });
  for (let i = 0; i < 3; i++) map = addMapping(map, fader);
  map = changeMapping(map, 1, { layer: 1 });
  map = changeMapping(map, 2, { action: { type: "layer", layer: 1 } });
  expect(removeLayer(map, 1)).toMatchObject({ layers: [], mappings: [{ id: 3 }] });
});

test("controls and functions read as plain words", () => {
  expect(describe({ type: "key", code: "KeyQ" })).toBe("Key Q");
  expect(describe(fader)).toBe("Pad, fader, controller 7, channel 1");
  expect(words("colourWheel2")).toBe("Colour wheel 2");
});

test("keys with another job never reach the mappings", () => {
  const key = { code: "KeyB", repeat: false, ctrlKey: false, metaKey: false, altKey: false };
  expect(mayPress(key, false, false)).toBe(true);
  expect(mayPress(key, true, false)).toBe(false);
  expect(mayPress(key, false, true)).toBe(false);
  expect(mayPress({ ...key, code: "Escape" }, false, false)).toBe(false);
  expect(mayPress({ ...key, ctrlKey: true }, false, false)).toBe(false);
  expect(mayPress({ ...key, repeat: true }, false, false)).toBe(false);
});

test("every action survives the trip through the action list", () => {
  for (const value of ["blackout", "layer 2", "scene 3", "sceneLevel 3", "timeline 1", "pauseTimeline", "tapTempo 0"]) {
    expect(actionValue(actionFrom(value, [], "dimmer"))).toBe(value);
  }
  expect(actionFrom("scene 3", [], "dimmer")).toEqual({ type: "scene", scene: 3 });
  expect(actionFrom("tapTempo 0", [], "dimmer")).toEqual({ type: "tapTempo", master: 0 });
});

test("a button on the screen finds its own keys and MIDI controls", () => {
  const strobe: Action = { type: "scene", scene: 1 }, q: Control = { type: "key", code: "KeyQ" };
  const map = addMapping(addMapping({ layers: [], mappings: [] }, q, strobe, "hold"), fader, { type: "level", fixtures: [1], groups: [], attribute: "dimmer" });
  expect(controlsFor(map, strobe)).toMatchObject([{ id: 1, control: q, button: "hold" }]);
  // The engine writes the parts in another order.
  expect(controlsFor(map, { attribute: "dimmer", groups: [], fixtures: [1], type: "level" })).toHaveLength(1);
  expect(controlsFor(map, { type: "pauseScene", scene: 1 })).toEqual([]);
});

test("a preset for the selected lights finds the mappings that name their lights", () => {
  const preset = (fixtures: number[]): Action => ({ type: "preset", preset: 4, fixtures, groups: [] });
  const map = addMapping({ layers: [], mappings: [] }, fader, preset([1, 2]));
  expect(controlsFor(map, preset([]))).toHaveLength(1);
  expect(controlsFor(map, preset([3]))).toEqual([]);
});

test("a control that already does something else is noticed", () => {
  const strobe: Action = { type: "scene", scene: 1 }, button: Control = { ...fader, kind: { type: "button" } };
  const map: ControlMap = addMapping({ layers: [{ id: 1, name: "Second" }], mappings: [] }, fader, { type: "blackout" });
  // The same place on the controller counts, even if it was learned as another kind.
  expect(clashes(map, button, strobe)).toHaveLength(1);
  expect(clashes(map, button, { type: "blackout" })).toEqual([]);
  expect(clashes(map, { type: "key", code: "KeyQ" }, strobe)).toEqual([]);
  expect(clashes(changeMapping(map, 1, { layer: 1 }), button, strobe)).toEqual([]);
});

test("the corner of a button shows a short name", () => {
  expect([brief(fader), brief({ type: "key", code: "KeyQ" }), brief({ type: "key", code: "ArrowUp" }), brief({ type: "key", code: "F5" })]).toEqual(["CC 7", "Q", "Arrow Up", "F5"]);
});
