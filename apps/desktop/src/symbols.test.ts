import { expect, test } from "vitest";
import { aim, extent, symbolOf, zoneAt, zoneBoxes } from "./symbols";
import type { Attribute, Fixture, FixtureProfile } from "./types";

const kind = (attributes: Attribute[], categories: string[] = [], pixels?: { x: number; y: number }[], name = "Light") => {
  const profile: FixtureProfile = {
    id: "a/b", manufacturer: "A", name, categories,
    modes: [{ name: "Mode", channels: attributes.map((attribute) => ({ attribute, fine: 0, default: 0 })), pixels: pixels?.map((p) => ({ label: "", ...p })) }],
  };
  return symbolOf([profile], { id: 1, profileId: "a/b", mode: 0 } as Fixture);
};
const RGB: Attribute[] = ["red", "green", "blue"];

test("knows a light by what it can do", () => {
  expect(kind(["pan", "tilt", "dimmer"]).kind).toBe("head");
  expect(kind(RGB).kind).toBe("par");
  expect(kind(["dimmer"]).kind).toBe("lamp");
  expect(kind(["fog"]).kind).toBe("smoke");
});

test("uses the category for the rest", () => {
  expect(kind(RGB, ["Pixel Bar", "Color Changer"])).toEqual({ kind: "cells", columns: 8, rows: 1 });
  expect(kind(["dimmer"], ["Strobe", "Blinder"]).kind).toBe("blinder");
  expect(kind(["dimmer", ...RGB], ["Dimmer", "Color Changer", "Strobe"]).kind).toBe("par");
  expect(kind(["pan", "tilt", ...RGB], ["Laser", "Color Changer"]).kind).toBe("laser");
  expect(kind(RGB, [], undefined, "LED Bar 240").kind).toBe("cells");
});

test("draws zones where they are, and finds the one under the pointer", () => {
  const bar = kind(RGB, [], [0, 1, 2, 3].map((x) => ({ x, y: 0 })));
  expect(bar.kind).toBe("zones");
  expect(zoneBoxes(bar)).toHaveLength(4);
  expect([[-9, 0], [-0.05, 0.1], [0.05, 0], [0.4, -1]].map(([x, y]) => zoneAt(bar, x!, y!))).toEqual([0, 1, 2, 3]);
  expect(extent(bar)[0]).toBeGreaterThan(extent(bar)[1]);
  expect(zoneBoxes(kind(RGB))).toEqual([]);
  // A moving head shows them in its lens.
  const ring = kind(["pan", "tilt", ...RGB], [], [{ x: 0, y: 0 }, { x: 1, y: 1 }, { x: 0, y: 2 }]);
  expect(ring.kind).toBe("head");
  for (const { x, y, width, height } of zoneBoxes(ring)) expect(Math.hypot(Math.abs(x) + width, Math.abs(y) + height)).toBeLessThan(0.16);
  expect(extent({ kind: "cells", columns: 1, rows: 6 })[0]).toBeLessThan(extent({ kind: "cells", columns: 1, rows: 6 })[1]);
});

test("aims from the middle and never further than the edge", () => {
  expect(aim({ pan: 0.5, tilt: 0.5 })).toEqual([0, 0]);
  expect(aim({ pan: 1, tilt: 0.5 })).toEqual([1, 0]);
  expect(Math.hypot(...aim({ pan: 1, tilt: 1 }))).toBeCloseTo(1);
  expect(aim({ pan: null, tilt: null })).toEqual([0, 0]);
});
