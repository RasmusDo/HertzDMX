import { expect, test } from "vitest";
import { arrange, guess, makeFine, owners, repeat, setFunction, setZone, setZoneCount } from "./adjust";
import type { Attribute, Channel, Mode } from "./types";

const channel = (attribute: Attribute, extra: Partial<Channel> = {}): Channel => ({ attribute, fine: 0, default: 0, ...extra });
const mode = (...channels: (Attribute | Channel)[]): Mode => ({ name: "A", channels: channels.map((c) => (typeof c === "string" ? channel(c) : c)) });
const functions = ({ channels }: Mode) => channels.map((c) => `${c.attribute}${c.fine ? "'" : ""}${c.pixel === undefined ? "" : `@${c.pixel}`}`).join(" ");

test("a new function starts plain, and the old one comes back with its ranges", () => {
  const before = mode(channel("shutter", { label: "Shutter", ranges: [{ from: 0, to: 9, label: "Closed" }] }), channel("pan"), channel("pan", { fine: 1 }));
  const changed = setFunction(setZone(setZoneCount(before, 2), 0, 2), 0, "red", before);
  expect(changed.channels[0]).toEqual({ attribute: "red", fine: 0, default: 0, label: "Shutter", pixel: 1 });
  expect(setFunction(changed, 0, "shutter", before).channels[0]).toEqual({ ...before.channels[0], pixel: 1 });
  expect(functions(setFunction(before, 1, "tilt", before))).toBe("shutter tilt tilt'");
  expect(functions(before)).toBe("shutter pan pan'");
});

test("fine bytes stay with their channel", () => {
  const light = mode("dimmer", channel("dimmer", { fine: 1 }), "dimmer", channel("dimmer", { fine: 1 }));
  expect(owners(light)).toEqual([0, 0, 2, 2]);
  expect(functions(setZone(setZoneCount(light, 2), 2, 2))).toBe("dimmer dimmer' dimmer@1 dimmer'@1");
  expect(functions(makeFine(mode("dimmer", "unused"), 1))).toBe("dimmer dimmer'");
  expect(functions(makeFine(mode("dimmer"), 0))).toBe("dimmer");
});

test("one described zone is enough for a light with many", () => {
  const light = mode("dimmer", "red", "green", "blue", ...Array<Attribute>(6).fill("unused"), "effect");
  const full = repeat(light, 1, 3, 3);
  expect(functions(full)).toBe("dimmer red@0 green@0 blue@0 red@1 green@1 blue@1 red@2 green@2 blue@2 effect");
  expect(full.pixels?.map((p) => [p.label, p.x, p.y])).toEqual([["1", 0, 0], ["2", 1, 0], ["3", 2, 0]]);
  // Again from the first zone, which keeps its number.
  expect(repeat(full, 1, 3, 3)).toEqual(full);
  // It stops at the last channel.
  expect(functions(repeat(mode("red", "red", "red"), 0, 2, 2))).toBe("red@0 red@0 red@1");
});

test("zones are added and removed at the end", () => {
  const light = arrange(repeat(mode("red", "red", "red", "red"), 0, 1, 4), "grid", 2);
  expect(light.pixels?.map((p) => [p.x, p.y])).toEqual([[0, 0], [1, 0], [0, 1], [1, 1]]);
  const fewer = setZoneCount(light, 2);
  expect(functions(fewer)).toBe("red@0 red@1 red red");
  expect(fewer.pixels).toEqual(light.pixels?.slice(0, 2));
  expect(setZoneCount(fewer, 3).pixels?.[2]).toEqual({ label: "3", x: 2, y: 0 });
  expect(setZoneCount(light, 0).pixels).toEqual([]);
});

test("what repeats makes zones", () => {
  const strobe = guess(mode("dimmer", "strobe", "red", "green", "blue", "red", "green", "blue", "white"));
  expect(strobe && functions(strobe)).toBe("dimmer strobe red@0 green@0 blue@0 red@1 green@1 blue@1 white");
  const apart = guess(mode("red", "red", "red", "white", "white"));
  expect(apart && functions(apart)).toBe("red@0 red@1 red@2 white white");
  expect(guess(mode("dimmer", "red", "green", "blue"))).toBeNull();
});

test("a ring starts at the top and goes clockwise", () => {
  const ring = arrange(setZoneCount(mode("dimmer"), 4), "ring");
  expect(ring.pixels?.map((p) => [Math.sign(p.x), Math.sign(p.y)])).toEqual([[0, -1], [1, 0], [0, 1], [-1, 0]]);
});
