import { controlsOf, isOff } from "./attributes";
import type { Fixture, LaserLimits, Mode, Orientation } from "./types";

export type Area = Pick<LaserLimits, "pan" | "tilt">;
type Span = [number, number];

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
