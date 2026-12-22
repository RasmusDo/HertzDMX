import { turnsOf } from "./effects/cast";
import { type Rgb, toHex } from "./effects/shapes";
import { swapped } from "./palettes";
import type { Look, Snapshot, Values } from "./types";
import { lightOf } from "./zones";

type Project = Pick<Snapshot["project"], "fixtures" | "groups" | "presets" | "profiles">;

/** For lights that a scene moves or dims without giving them a color. */
const PLAIN: Rgb = [1, 0.96, 0.88];

function mixed(values: Values): Rgb | null {
  const { red, green, blue, white = 0, warmWhite = 0, amber = 0, cyan, magenta, yellow } = values;
  if (cyan !== undefined || magenta !== undefined || yellow !== undefined) return [1 - (cyan ?? 0), 1 - (magenta ?? 0), 1 - (yellow ?? 0)];
  if (red === undefined && green === undefined && blue === undefined) return null;
  const colour = [(red ?? 0) + white + warmWhite + amber, (green ?? 0) + white + 0.85 * warmWhite + 0.6 * amber, (blue ?? 0) + white + 0.6 * warmWhite];
  return colour.map((c) => Math.min(1, c)) as Rgb;
}

/** The color that a look gives each of its lights, as a still picture. With a palette on, in its colors. */
export function pictureOf(project: Project, look: Look, swaps?: [Rgb, Rgb][]): Map<number, string> {
  const picture = new Map<number, string>();
  // The picture has one dot for each light, whatever its zones do.
  const paint = (part: number, colour: Rgb | null) => { const id = lightOf(part); if (colour || !picture.has(id)) picture.set(id, toHex(colour ? swapped(colour, swaps) : PLAIN)); };
  const visit = ({ values, presets, effects }: Look) => {
    for (const { preset, fixtures } of presets) {
      const kind = project.presets.find((p) => p.id === preset)?.kind;
      if (kind?.type === "look") visit(kind.look);
      if (kind?.type === "values") for (const id of fixtures) paint(id, mixed({ ...kind.values, ...kind.own[id] }));
    }
    for (const [id, own] of Object.entries(values)) if (Object.keys(own).length) paint(Number(id), mixed(own));
    for (const effect of effects) {
      const { kind } = effect;
      const { units, at, total } = turnsOf(project, effect);
      units.forEach((f, i) => paint(f.id, kind.type === "colour" ? kind.colours[Math.floor((at[i]! / total) * kind.colours.length)] ?? null : null));
    }
  };
  visit(look);
  return picture;
}
