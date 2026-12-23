import { expect, test } from "vitest";
import { zoneId } from "../zones";
import { isStill, made, presetFor, PRESETS, presetOf, withColours } from "./looks";
import { playerOf, strengthAt } from "./play";
import { colourRound } from "./shapes";
import { withLength, beats } from "./tracks";

const lights = [0, 1, 2, 3].map((x) => ({ id: x + 1, x, y: 0 }));
const on = (look: string, count = 4) => { const units = lights.slice(0, count); return { units, player: playerOf({ ...made(presetOf(look)!, { fixtures: [], groups: [] }, false), id: 1 }, units, 1, 120) }; };
const lit = (look: string, beat: number) => { const { units, player } = on(look); return units.map((_, i) => Math.round(player.value(i, beat) * 100) / 100); };

test("every preset is known again after its speed, height or colors change", () => {
  for (const preset of PRESETS) {
    const effect = made(preset, { fixtures: [1], groups: [] }, false, preset.section === "value" ? "zoom" : undefined);
    expect(presetFor(effect)?.name, preset.id).toBe(preset.name);
    if (!isStill(effect.kind)) expect(presetFor({ ...effect, kind: withLength(effect.kind, beats(3), 120) })?.name, preset.id).toBe(preset.name);
  }
  const wave = made(presetOf("wave")!, { fixtures: [1], groups: [] }, false);
  if (wave.kind.type !== "curve") throw new Error("not a curve");
  expect(presetFor({ ...wave, kind: { ...wave.kind, curves: [{ attribute: "dimmer", points: [{ x: 0, y: 0.2, line: { type: "linear" } }, { x: 0.7, y: 1, line: { type: "linear" } }] }] } })).toBeNull();
});

test("pictures play what the engine plays", () => {
  expect(lit("chase", 0)).toEqual([1, 0, 0, 0]);
  expect(lit("chase", 0.6)).toEqual([0, 1, 0, 0]);
  // Lights fill up one after the other, and all go dark together.
  expect([lit("fill", 0.5), lit("fill", 2.5), lit("fill", 3.9), lit("fill", 4.5)]).toEqual([[1, 0, 0, 0], [1, 1, 1, 0], [1, 1, 1, 1], [1, 0, 0, 0]]);
  // The second round comes back from the last light.
  expect([lit("bounce", 0), lit("bounce", 2)]).toEqual([[1, 0, 0, 0], [0, 0, 0, 1]]);
  expect(lit("full", 7)).toEqual([1, 1, 1, 1]);
  const { player } = on("still");
  expect([0, 1, 2, 3].map((i) => player.colour(i, 5))).toEqual([[1, 0, 0.8], [1, 0, 0.8], [0, 1, 1], [0, 1, 1]]);
  // Random lights take turns, one at a time.
  expect(lit("sparkle", 0.01).filter((v) => v > 0.9)).toHaveLength(1);
});

test("in each light, all lights do the same with their own zones", () => {
  const units = [1, 2].flatMap((light) => [0, 1, 2, 3].map((i) => ({ id: zoneId(light, i + 1), x: light * 3 + i * 0.2, y: 0 })));
  const player = playerOf(made(presetOf("chase")!, { fixtures: [1, 2], groups: [] }, true), units, 0.2, 120);
  expect(units.map((_, i) => player.value(i, 1.1))).toEqual([0, 0, 1, 0, 0, 0, 1, 0]);
});

test("a block fades and changes its strength", () => {
  const during = { start: 4, length: 8, every: 16, fadeIn: 2, fadeOut: 0, from: 1, to: 0.5 };
  expect([-1, 0, 1, 4, 8].map((at) => strengthAt({ during }, at))).toEqual([null, 0, 0.46875, 0.75, null]);
});

test("other colors keep the length of a round", () => {
  const { kind } = presetOf("flow")!;
  if (kind.type !== "colour") throw new Error("not a color");
  expect(colourRound(withColours(kind, [[1, 0, 0], [0, 0, 1]]), 120).value).toBeCloseTo(8);
});
