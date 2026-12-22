import { expect, test } from "vitest";
import shared from "../../../crates/hertz-model/tests/zones.json";
import { controlsOf } from "./attributes";
import { castOf } from "./effects/cast";
import { levelsAt, programmed } from "./programmer";
import type { Effect, Fixture, FixtureProfile, Mode, Snapshot } from "./types";
import { countLights, fixtureOf, layoutOf, lightOf, nameOfLight, placeOf, swapZones, tidy, touch, without, zoneId, zoneOf } from "./zones";

const mode = { ...shared.mode, channels: shared.mode.channels.map((c) => ({ fine: 0, ...c })) } as Mode;
const plain: Mode = { name: "Plain", channels: [{ attribute: "red", fine: 0, default: 0 }] };
const profiles: FixtureProfile[] = [{ id: "a/b", manufacturer: "A", name: "B", modes: [mode, plain] }];
const fixtures = shared.lights.map(([id, place, size]) => {
  const [x, y] = place as number[];
  return { id, name: `Bar ${id}`, x, y, size, profileId: "a/b", mode: 0 } as Fixture;
});
const project = { fixtures: [...fixtures, { ...fixtures[0]!, id: 3, mode: 1 }], profiles, groups: [], presets: [] } as unknown as Snapshot["project"];
const z = (light: number, ...zones: number[]) => zones.map((zone) => zoneId(light, zone));
const REST = 0xffff;

test("zones are where the engine has them, and can do the same", () => {
  const layout = layoutOf(mode)!;
  const near = (a: number[], b: number[]) => a.forEach((value, i) => expect(value).toBeCloseTo(b[i]!, 5));
  near([layout.width, layout.height], shared.body);
  layout.zones.forEach((zone, i) => {
    const { place, half, resting } = shared.zones[i]!;
    near([zone.x, zone.y, zone.width, zone.height], [...place, ...half]);
    expect(Object.fromEntries(controlsOf(mode, i + 1).map((c) => [c.attribute, c.default]))).toEqual(resting);
  });
  for (const { name, fixtures, zones, moves, closeness, units } of shared.casts) {
    const kind = { type: "curve", curves: [{ attribute: moves, points: [] }] } as unknown as Effect["kind"];
    const cast = castOf(project, { fixtures, groups: [], zones, kind });
    expect(cast.units.map((u) => u.id), name).toEqual(units.map(([id]) => id));
    near([cast.closeness, ...cast.units.flatMap((u) => [u.x, u.y])], [closeness, ...units.flatMap(([, place]) => place as number[])]);
  }
});

test("numbers come apart again", () => {
  expect([lightOf(zoneId(7, REST)), zoneOf(zoneId(7, REST)), zoneOf(7)]).toEqual([7, REST, 0]);
  expect(fixtureOf(project, zoneId(1, 3))?.id).toBe(1);
  // Not there, or not anymore.
  for (const id of [zoneId(1, 4), zoneId(3, 1), zoneId(1, REST), 9]) expect(fixtureOf(project, id)).toBeUndefined();
  expect(placeOf({ ...project, fixtures: [{ ...fixtures[0]!, limits: {} } as Fixture] }, zoneId(1, 1))).toBeUndefined();
});

test("lights turn into their zones and back", () => {
  expect(swapZones(project, [3, 1])).toEqual([3, ...z(1, 1, 2, 3)]);
  expect(swapZones(project, [3, ...z(1, 2, 1)])).toEqual([3, 1]);
  expect(without([...z(1, 1, 2), 2, 1, 2, ...z(3, 1)])).toEqual([2, 1, ...z(3, 1)]);
  expect(tidy(project, [...z(2, 3, 1), ...z(1, 1, 2, 3), 3])).toEqual([1, ...z(2, 1, 3), 3]);
  // What is left of a light when its zones went to another look.
  expect(tidy(project, [zoneId(1, REST), zoneId(2, REST), ...z(2, 1)])).toEqual([1, ...z(2, 1)]);
  expect([touch([1], z(1, 2)), touch(z(1, 2), [1]), touch(z(1, 2), z(1, 1))]).toEqual([true, true, false]);
});

test("zones are named and counted", () => {
  expect([zoneId(1, 1), zoneId(1, 2), 3, zoneId(1, 9)].map((id) => nameOfLight(project, id))).toEqual(["Bar 1, Tube", "Bar 1, zone 2", "Bar 1", "a removed light"]);
  expect([[1], [1, 2], z(1, 2), z(1, 1, 2), [...z(1, 1), ...z(2, 1, 2)], [3, ...z(1, 1)]].map(countLights))
    .toEqual(["1 light", "2 lights", "1 zone", "2 zones", "3 zones of 2 lights", "1 light and 1 zone"]);
});

test("a zone has the values of its light until it gets its own", () => {
  const presets = [{ id: 1, kind: { type: "values", values: { blue: 0.5 }, own: { [zoneId(1, 2)]: { blue: 1 } } } }] as unknown as Snapshot["project"]["presets"];
  const show = { project: { ...project, presets }, programmerPresets: [{ preset: 1, fixtures: [1] }], programmer: { 1: { dimmer: 0.5 }, [zoneId(1, 3)]: { dimmer: 1 } } };
  expect(programmed(show, zoneId(1, 2))).toEqual({ dimmer: 0.5, blue: 1 });
  expect(programmed(show, zoneId(1, 3))).toEqual({ dimmer: 1, blue: 0.5 });
  const level = (id: number, attribute: string) => {
    const found = levelsAt(show, id).find((l) => l.control.attribute === attribute);
    return found && [found.value, found.mixed, found.touched];
  };
  // The first zone tells where a mixed light starts.
  expect([level(1, "dimmer"), level(1, "blue"), level(1, "red")]).toEqual([[0.5, true, true], [1, true, true], [1, false, false]]);
  expect([level(zoneId(1, 1), "dimmer"), level(zoneId(1, 1), "blue")]).toEqual([[0.5, false, true], undefined]);
});
