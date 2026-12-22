import { type Category, type Control, controlsOf, isOff } from "./attributes";
import type { Attribute, Fixture, LaserLimits, Mode, Orientation } from "./types";

export type Area = Pick<LaserLimits, "pan" | "tilt">;
export type Span = [number, number];

export const within = ([low, high]: Span, value: number) => Math.min(high, Math.max(low, value));

const turn = ([low, high]: Span, inverted: boolean): Span => (inverted ? [1 - high, 1 - low] : [low, high]);

/** The area as it looks on the position pad, before the orientation of the laser. */
export function seenArea({ pan, tilt }: Area, { invertPan, invertTilt, swap }: Orientation): Area {
  const [across, up] = [turn(pan, invertPan), turn(tilt, invertTilt)];
  return swap ? { pan: up, tilt: across } : { pan: across, tilt: up };
}

/** The other way around: what is sent to the laser for an area on the position pad. */
export function sentArea({ pan, tilt }: Area, { invertPan, invertTilt, swap }: Orientation): Area {
  const [across, up] = swap ? [tilt, pan] : [pan, tilt];
  return { pan: turn(across, invertPan), tilt: turn(up, invertTilt) };
}

/** Whether the laser has a channel that makes it less bright. Many only turn on and off. */
export const canDim = (mode: Mode) => controlsOf(mode).some((c) => c.attribute === "dimmer" || c.attribute === "red");

/** Whether Hertz knows a value that turns the laser off. */
export const canTurnOff = (mode: Mode) => canDim(mode) || controlsOf(mode).some((c) =>
  c.attribute === "shutter" || c.choices.some(isOff));

export const hasLasers = (fixtures: Fixture[]) => fixtures.some((f) => f.limits);

/** The sizes that the limits allow. Without a direction, the limit holds from both ends. */
export function allowedSize({ size, sizeDirection }: Pick<LaserLimits, "size" | "sizeDirection">): Span {
  if (sizeDirection === "higherIsLarger") return [0, size];
  if (sizeDirection === "higherIsSmaller") return [1 - size, 1];
  return size > 0.5 ? [1 - size, size] : [0.5, 0.5];
}

/** Where a control of these lasers can go, as wide as the widest of them. Hertz holds back the others. */
export function allowedSpan(attribute: Attribute, lasers: Fixture[]): Span {
  const spans = lasers.flatMap(({ limits, orientation }): Span[] => {
    if (!limits) return [];
    if (attribute === "zoom" || attribute === "zoom2") return [allowedSize(limits)];
    if (attribute === "pan" || attribute === "pan2") return [seenArea(limits, orientation).pan];
    if (attribute === "tilt" || attribute === "tilt2") return [seenArea(limits, orientation).tilt];
    return [];
  });
  return spans.length ? [Math.min(...spans.map(([low]) => low)), Math.max(...spans.map(([, high]) => high))] : [0, 1];
}

const NAMES: Partial<Record<Attribute, string>> = {
  pan: "Horizontal", tilt: "Vertical", zoom: "Size", pan2: "Horizontal", tilt2: "Vertical", zoom2: "Size",
};

/** Some lasers draw two patterns at once, with the same controls for each. */
export type PatternId = "A" | "B";

/** Which pattern a control belongs to. Empty means the whole laser. */
export function patternOf({ attribute, label }: Control): PatternId | undefined {
  if (/^(pan|tilt|zoom)2$/.test(attribute)) return "B";
  if (/^(pan|tilt|zoom)$/.test(attribute)) return "A";
  return / ([AB])$/.exec(label)?.[1] as PatternId | undefined;
}

export const laserLabel = ({ attribute, label }: Control) => NAMES[attribute] ?? label.replace(/ [AB]$/, "");

/** Lasers have many functions that no other light has, so their names decide where they go. */
export function laserCategory({ attribute, category, label }: Control): Category {
  if (category !== "Other" || !attribute.startsWith("other")) return category;
  return /colou?r/i.test(label) ? "Color" : "Beam";
}
