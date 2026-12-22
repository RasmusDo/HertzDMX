import { type Rgb, toHex } from "./effects/shapes";
import type { Palette } from "./types";

/** To begin with. The first color is the one most lights get. */
export const READY: Omit<Palette, "id">[] = [
  { name: "Blue", colours: [[0, 0, 1], [0, 0.5, 1]] },
  { name: "Red", colours: [[1, 0, 0], [1, 0.3, 0]] },
  { name: "Green and white", colours: [[0, 1, 0], [1, 1, 1]] },
  { name: "Purple", colours: [[0.7, 0, 1], [1, 0, 0.8]] },
  { name: "Sunset", colours: [[1, 0.3, 0], [1, 0, 0.35], [0.7, 0, 1]] },
  { name: "Neon", colours: [[1, 0, 0.8], [0, 1, 1]] },
];

/** The colors side by side, for a background. */
export function stripes(colours: Rgb[]) {
  const at = (i: number) => `${Math.round((i * 1000) / colours.length) / 10}%`;
  return `linear-gradient(to right, ${colours.map((c, i) => `${toHex(c)} ${at(i)} ${at(i + 1)}`).join(", ")})`;
}

/** The color that a scene shows instead while a palette is on, as `Swaps` in hertz-engine finds it. */
export function swapped(colour: Rgb, swaps: [Rgb, Rgb][] | undefined): Rgb {
  const level = Math.max(...colour);
  if (!swaps?.length || level < 0.02) return colour;
  const far = ([from]: [Rgb, Rgb]) => from.reduce((sum, part, i) => sum + (part - colour[i]! / level) ** 2, 0);
  const closest = swaps.reduce((best, pair) => (far(pair) < far(best) ? pair : best));
  return far(closest) <= 0.12 ? (closest[1].map((part) => part * level) as Rgb) : colour;
}
