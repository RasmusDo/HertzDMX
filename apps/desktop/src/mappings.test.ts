import { expect, test } from "vitest";
import { mayPress } from "./keys";
import { addLayer, addMapping, changeMapping, describe, removeLayer, words } from "./mappings";
import type { Control } from "./types";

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
