import { expect, test } from "vitest";
import { type Area, seenArea, sentArea } from "./laser";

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
