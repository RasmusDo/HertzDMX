import { expect, test } from "vitest";
import type { Category, Control } from "./attributes";
import { allowedSpan, type Area, laserCategory, laserLabel, patternOf, seenArea, sentArea } from "./laser";
import type { Attribute, Fixture, LaserLimits, Orientation } from "./types";

test("the area on the pad matches what is sent, however the laser hangs", () => {
  const sent: Area = { pan: [0.1, 0.4], tilt: [0.5, 1] };
  const near = (area: Area) => [...area.pan, ...area.tilt].map((v) => Math.round(v * 100) / 100);
  expect(near(seenArea(sent, { invertPan: true, invertTilt: false, swap: false }))).toEqual([0.6, 0.9, 0.5, 1]);
  expect(near(seenArea(sent, { invertPan: true, invertTilt: false, swap: true }))).toEqual([0.5, 1, 0.6, 0.9]);
  for (const invertPan of [false, true]) for (const invertTilt of [false, true]) for (const swap of [false, true]) {
    const turned = { invertPan, invertTilt, swap };
    expect(near(sentArea(seenArea(sent, turned), turned))).toEqual(near(sent));
  }
});

const laser = (limits: Partial<LaserLimits>, orientation: Partial<Orientation> = {}) => ({
  limits: { size: 0.5, sizeDirection: "unknown", brightness: 0.5, pan: [0.25, 0.75], tilt: [0.25, 0.75], programs: false, ...limits },
  orientation: { invertPan: false, invertTilt: false, swap: false, ...orientation },
}) as Fixture;

test("the size can go where Hertz sends it unchanged", () => {
  const span = (size: number, sizeDirection: LaserLimits["sizeDirection"]) => allowedSpan("zoom", [laser({ size, sizeDirection })]).map((v) => Math.round(v * 100) / 100);
  expect(span(0.5, "unknown")).toEqual([0.5, 0.5]);
  expect(span(0.2, "unknown")).toEqual([0.5, 0.5]);
  expect(span(0.7, "unknown")).toEqual([0.3, 0.7]);
  expect(span(0.7, "higherIsLarger")).toEqual([0, 0.7]);
  expect(span(0.7, "higherIsSmaller")).toEqual([0.3, 1]);
});

test("controls stop where the area ends, as wide as the widest laser", () => {
  expect(allowedSpan("pan2", [laser({ pan: [0, 0.25] }, { invertPan: true })])).toEqual([0.75, 1]);
  expect(allowedSpan("tilt", [laser({ tilt: [0.25, 0.5] }), laser({ tilt: [0.5, 0.75] })])).toEqual([0.25, 0.75]);
  expect(allowedSpan("other3", [laser({})])).toEqual([0, 1]);
});

test("each control of a laser has a pattern and a category", () => {
  const control = (attribute: Attribute, label: string, category: Category = "Other"): Control => ({ attribute, label, category, default: 0, choices: [] });
  expect([control("zoom2", "Zoom 2", "Beam"), control("other3", "Pattern A"), control("other1", "Laser")].map(patternOf)).toEqual(["B", "A", undefined]);
  expect([control("other12", "Color B"), control("other4", "Rotation"), control("pan", "Pan", "Position")].map(laserCategory)).toEqual(["Color", "Beam", "Position"]);
  expect([control("other12", "Color B"), control("zoom2", "Zoom 2")].map(laserLabel)).toEqual(["Color", "Size"]);
});
