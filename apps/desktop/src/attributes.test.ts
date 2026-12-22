import { expect, test } from "vitest";
import { choiceAt, controlsOf, middle } from "./attributes";
import type { Channel, Mode } from "./types";

const channel = (attribute: Channel["attribute"], more: Partial<Channel> = {}): Channel => ({ attribute, fine: 0, default: 0, ...more });

test("a light shows one card for everything it can do, in a fixed order", () => {
  const mode: Mode = {
    name: "Test",
    channels: [
      channel("pan", { default: 0.5 }), channel("pan", { fine: 1 }),
      channel("gobo", { ranges: [{ from: 0, to: 9, label: "Open" }, { from: 10, to: 19, label: "Stars" }] }),
      channel("red", { pixel: 0 }), channel("red", { pixel: 1 }),
      channel("dimmer", { ranges: [
        { from: 0, to: 134, level: { attribute: "dimmer", start: 0, end: 1 } },
        { from: 135, to: 239, level: { attribute: "strobe", start: 0, end: 1 } },
      ] }),
      channel("unused"), channel("other1", { label: "Fan" }),
    ],
  };
  const controls = controlsOf(mode);
  expect(controls.map((c) => c.attribute)).toEqual(["dimmer", "red", "pan", "strobe", "gobo", "other1"]);
  expect(controls.at(-1)?.label).toBe("Fan");
  expect(controls.find((c) => c.attribute === "pan")?.default).toBe(0.5);
  const { choices } = controls.find((c) => c.attribute === "gobo")!;
  expect(choices.map((c) => c.label)).toEqual(["Open", "Stars"]);
  expect(choiceAt(choices, middle(choices[1]!))).toBe(1);
  expect(choiceAt(choices, 1)).toBe(-1);
});
