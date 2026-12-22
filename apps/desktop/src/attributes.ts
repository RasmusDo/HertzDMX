import type { Attribute, Channel, Mode, Range } from "./types";

export type Category = "Dimmer" | "Color" | "Position" | "Beam" | "Other";

/** Something about a light that can be set with one card. */
export interface Control {
  attribute: Attribute;
  label: string;
  category: Category;
  /** From 0 to 1. */
  default: number;
  /** Named parts of the channel to choose from, such as gobos. */
  choices: Range[];
  /** Angle at 0 and at 1, for pan, tilt and zoom. */
  degrees?: [number, number];
  /** What the rest of the same channel sets, for a movement that takes over from a position. */
  sharesWith?: Attribute;
}

/** In the order of the cards. */
const KNOWN: Partial<Record<Attribute, [Category, string]>> = {
  dimmer: ["Dimmer", "Dimmer"], shutter: ["Dimmer", "Shutter"],
  red: ["Color", "Red"], green: ["Color", "Green"], blue: ["Color", "Blue"], white: ["Color", "White"],
  warmWhite: ["Color", "Warm white"], coldWhite: ["Color", "Cold white"], amber: ["Color", "Amber"], uv: ["Color", "UV"],
  lime: ["Color", "Lime"], indigo: ["Color", "Indigo"],
  addCyan: ["Color", "Cyan"], addMagenta: ["Color", "Magenta"], addYellow: ["Color", "Yellow"],
  cyan: ["Color", "Cyan filter"], magenta: ["Color", "Magenta filter"], yellow: ["Color", "Yellow filter"],
  colourTemperature: ["Color", "Color temperature"], colourWheel: ["Color", "Color wheel"], colourWheel2: ["Color", "Color wheel 2"],
  colourPreset: ["Color", "Color presets"],
  pan: ["Position", "Pan"], tilt: ["Position", "Tilt"], pan2: ["Position", "Pan 2"], tilt2: ["Position", "Tilt 2"], panRotation: ["Position", "Pan rotation"],
  tiltRotation: ["Position", "Tilt rotation"], panTiltSpeed: ["Position", "Pan/tilt speed"],
  strobe: ["Beam", "Strobe"], zoom: ["Beam", "Zoom"], zoom2: ["Beam", "Zoom 2"], focus: ["Beam", "Focus"], iris: ["Beam", "Iris"], frost: ["Beam", "Frost"],
  gobo: ["Beam", "Gobo"], goboRotation: ["Beam", "Gobo rotation"], gobo2: ["Beam", "Gobo 2"], goboRotation2: ["Beam", "Gobo 2 rotation"],
  prism: ["Beam", "Prism"], prismRotation: ["Beam", "Prism rotation"],
  effect: ["Other", "Programs"], effectSpeed: ["Other", "Program speed"], soundSensitivity: ["Other", "Sound sensitivity"],
  fog: ["Other", "Fog"], control: ["Other", "Light settings"],
};
const ORDER = Object.keys(KNOWN) as Attribute[];
export const categoryOf = (attribute: Attribute): Category => KNOWN[attribute]?.[0] ?? "Other";
const place = (attribute: Attribute) => (attribute in KNOWN ? ORDER.indexOf(attribute) : ORDER.length);

/** True for the part of a channel that turns a laser off. */
export const isOff = ({ label }: Range) => /laser off|beam off|light off|blackout/i.test(label ?? "");

/** Parts of a channel that have no attribute of their own, by where they are on that part. At 0 the rest of the channel is in charge. */
function named(ranges: Range[], attribute: Attribute): Range[] {
  if (!attribute.startsWith("other")) return [];
  const found = ranges.flatMap(({ level, ...range }) => {
    if (level?.attribute !== attribute || !range.label) return [];
    const [from, to] = [level.start, level.end].map((v) => Math.round(v * 255)).sort((a, b) => a - b) as [number, number];
    return [{ ...range, from, to }];
  });
  return found.length && found.every((r) => r.from > 0) ? [{ from: 0, to: 0, label: "Off" }, ...found] : found;
}

const cache = new WeakMap<Mode, Control[]>();

/** Everything that can be set on a light in this mode. */
export function controlsOf(mode: Mode): Control[] {
  const known = cache.get(mode);
  if (known) return known;
  const found = new Map<Attribute, Control>();
  const add = (attribute: Attribute, value: number, channel: Channel, choices: Range[]) => {
    if (attribute === "unused") return;
    const old = found.get(attribute);
    // The same thing can sit on several channels, such as the red of every pixel.
    if (old) {
      if (!old.choices.length) old.choices = choices;
      return;
    }
    const [category, label] = KNOWN[attribute] ?? ["Other", channel.label || attribute];
    // What turns a laser on belongs with the dimmers of other lights.
    found.set(attribute, { attribute, label, category: category === "Other" && choices.some(isOff) ? "Dimmer" : category, default: value, choices, degrees: channel.attribute === attribute ? channel.degrees : undefined, sharesWith: attribute.startsWith("other") && channel.attribute !== attribute ? channel.attribute : undefined });
  };
  const visit = (channel: Channel) => {
    if (channel.fine) return;
    const ranges = channel.ranges ?? [];
    add(channel.attribute, channel.default, channel, ranges.filter((r) => !r.level && r.label));
    // A part of the channel can control something else, such as strobe above the dimmer.
    for (const { level } of ranges) if (level) add(level.attribute, 0, channel, level.attribute === channel.attribute ? [] : named(ranges, level.attribute));
    for (const alternative of channel.alternatives ?? []) visit(alternative.channel);
  };
  mode.channels.forEach(visit);
  const controls = [...found.values()].sort((a, b) => place(a.attribute) - place(b.attribute));
  cache.set(mode, controls);
  return controls;
}

/** The middle of a range, which is the safest place to be in it. */
export const middle = (range: Range) => (range.from + range.to) / 2 / 255;

/** Which choice a value is in, or -1. */
export function choiceAt(choices: Range[], value: number): number {
  const byte = Math.round(value * 255);
  return choices.findIndex((r) => byte >= r.from && byte <= r.to);
}
