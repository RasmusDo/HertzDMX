import { gives } from "./attributes";
import type { Attribute, Channel, Mode, Pixel } from "./types";

// Changes to what the channels of a light do. Every function returns a new mode. A zone keeps its number
// in all of them, because scenes and effects remember zones by it.

const isLight = (attribute: Attribute) => gives(attribute) || attribute === "dimmer";

/** The slot that each slot belongs to: itself, or the one it is a fine byte of. The same as in crates/hertz-model/src/find_zones.rs. */
export function owners({ channels }: Mode): number[] {
  const same = (attribute: Attribute, fine: number) => channels.flatMap((c, i) => (c.attribute === attribute && c.fine === fine ? [i] : []));
  return channels.map(({ attribute, fine }, slot) => {
    if (!fine) return slot;
    const mains = same(attribute, 0);
    const parts = same(attribute, fine);
    return (parts.length === mains.length ? mains[parts.indexOf(slot)] : mains.findLast((main) => main < slot)) ?? slot;
  });
}

function resting(attribute: Attribute): number {
  if (attribute === "shutter") return 1;
  return ["pan", "tilt", "pan2", "tilt2"].includes(attribute) ? 0.5 : 0;
}

const edit = (mode: Mode, change: (channel: Channel, slot: number) => Channel): Mode => ({ ...mode, channels: mode.channels.map(change) });

function inZone(channel: Channel, pixel: number | undefined): Channel {
  const { pixel: _, ...rest } = channel;
  const alternatives = rest.alternatives?.map((a) => ({ ...a, channel: inZone(a.channel, pixel) }));
  return { ...rest, ...(pixel === undefined ? {} : { pixel }), ...(alternatives ? { alternatives } : {}) };
}

/** A number for a function that Hertz has no name for, which no other channel uses. */
export function freeOther({ channels }: Mode): Attribute {
  const used = new Set(channels.flatMap((c) => [c.attribute, ...(c.ranges ?? []).flatMap((r) => r.level?.attribute ?? []), ...(c.alternatives ?? []).map((a) => a.channel.attribute)]));
  let number = 1;
  while (used.has(`other${number}`)) number += 1;
  return `other${number}`;
}

/** Gives a channel another function. `before` is the mode as it was, whose ranges come back with the old function. */
export function setFunction(mode: Mode, slot: number, attribute: Attribute, before: Mode): Mode {
  const belongs = owners(mode);
  const old = before.channels[slot];
  return edit(mode, (channel, i) => {
    if (belongs[i] !== slot) return channel;
    if (i !== slot) return { ...channel, attribute };
    if (old && !old.fine && old.attribute === attribute) return inZone(old, channel.pixel);
    const { pixel, label } = channel;
    return { attribute, fine: 0, default: resting(attribute), ...(label ? { label } : {}), ...(pixel === undefined ? {} : { pixel }) };
  });
}

/** Makes a channel the fine part of the one before it, for 16-bit values. */
export function makeFine(mode: Mode, slot: number): Mode {
  const main = mode.channels.findLastIndex((c, i) => i < slot && !c.fine);
  const of = mode.channels[main];
  if (!of || of.attribute === "unused") return mode;
  const byte = Math.min(2, slot - main);
  return edit(mode, (channel, i) => (i === slot ? inZone({ attribute: of.attribute, fine: byte, default: of.default }, of.pixel) : channel));
}

/** Puts a channel with its fine bytes in a zone, counted from 1. 0 is the whole light. */
export function setZone(mode: Mode, slot: number, zone: number): Mode {
  const belongs = owners(mode);
  return edit(mode, (channel, i) => (belongs[i] === slot ? inZone(channel, zone ? zone - 1 : undefined) : channel));
}

/** Changes how many zones there are, at the end, so that the others keep their numbers. */
export function setZoneCount(mode: Mode, count: number): Mode {
  const pixels = (mode.pixels ?? []).slice(0, count);
  const kept = pixels.length;
  const end = Math.max(-1, ...pixels.map((p) => p.x + ((p.width ?? 1) - 1) / 2));
  const y = pixels.at(-1)?.y ?? 0;
  for (let i = kept; i < count; i++) pixels.push({ label: String(i + 1), x: end + 1 + i - kept, y });
  return { ...edit(mode, (channel) => ((channel.pixel ?? -1) >= count ? inZone(channel, undefined) : channel)), pixels };
}

/** Uses `length` channels from `from` on as the first of several zones, and gives the channels after them the same functions. */
export function repeat(mode: Mode, from: number, length: number, times: number): Mode {
  const block = mode.channels.slice(from, from + length);
  const first = block[0]?.pixel ?? mode.pixels?.length ?? 0;
  const wide = setZoneCount(mode, Math.max(mode.pixels?.length ?? 0, first + times));
  return edit(wide, (channel, slot) => {
    const at = slot - from;
    if (at < 0 || at >= length * times) return channel;
    const copy = block[at % length];
    if (!copy) return channel;
    const { label: _, ...plain } = copy;
    return inZone(at < length || copy.attribute.startsWith("other") ? copy : plain, first + Math.floor(at / length));
  });
}

/** Zones by what repeats: the second red goes with the second green. Nothing when no light repeats. */
export function guess(mode: Mode): Mode | null {
  const slots = new Map<Attribute, number[]>();
  mode.channels.forEach((c, i) => { if (!c.fine && isLight(c.attribute)) slots.set(c.attribute, [...(slots.get(c.attribute) ?? []), i]); });
  const counts = [...slots.values()].map((s) => s.length).filter((n) => n > 1);
  if (!counts.length) return null;
  // What most of the colors agree on, or else the larger number.
  const often = (n: number) => counts.filter((c) => c === n).length;
  const zones = counts.reduce((best, n) => (often(n) > often(best) || (often(n) === often(best) && n > best) ? n : best));
  const belongs = owners(mode);
  const zone = new Map([...slots.values()].filter((s) => s.length === zones).flatMap((s) => s.map((slot, i) => [slot, i] as const)));
  return edit(setZoneCount({ ...mode, pixels: [] }, zones), (channel, slot) => inZone(channel, zone.get(belongs[slot]!)));
}

export type Shape = "row" | "column" | "grid" | "ring";

/** Lays the zones out anew, in the order of their numbers. */
export function arrange(mode: Mode, shape: Shape, columns = 2): Mode {
  const zones = mode.pixels ?? [];
  // Adding 0 makes a plain 0 of -0.
  const round = (value: number) => Math.round(value * 100) / 100 + 0;
  const radius = Math.max(0.75, zones.length / 6);
  const place = (i: number): [number, number] => {
    if (shape === "row") return [i, 0];
    if (shape === "column") return [0, i];
    if (shape === "grid") return [i % columns, Math.floor(i / columns)];
    const angle = (i / zones.length) * 2 * Math.PI;
    return [round(Math.sin(angle) * radius), round(-Math.cos(angle) * radius)];
  };
  return { ...mode, pixels: zones.map(({ label, apart }, i) => { const [x, y] = place(i); return { label, x, y, ...(apart ? { apart } : {}) }; }) };
}

export const editPixel = (mode: Mode, index: number, change: Partial<Pixel>): Mode => ({ ...mode, pixels: mode.pixels?.map((p, i) => (i === index ? { ...p, ...change } : p)) });
