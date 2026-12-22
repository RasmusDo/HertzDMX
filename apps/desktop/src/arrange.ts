import type { Fixture } from "./types";

type Placed = [id: number, x: number, y: number];

export type Arrangement = "row" | "column" | "grid" | "circle" | "mirror" | "turn";
export const ARRANGEMENTS: [Arrangement, string][] = [
  ["row", "In a row"], ["column", "In a column"], ["grid", "In a grid"], ["circle", "In a circle"], ["mirror", "Mirror left and right"],
  ["turn", "Turn a quarter clockwise"],
];

const round = (value: number) => Math.round(value * 100) / 100;

/** New places on the stage, in the order the lights were picked. The top left corner stays where it is. */
export function arrange(fixtures: Fixture[], how: Arrangement): Placed[] {
  const left = Math.min(...fixtures.map((f) => f.x));
  const right = Math.max(...fixtures.map((f) => f.x));
  const top = Math.min(...fixtures.map((f) => f.y));
  const bottom = Math.max(...fixtures.map((f) => f.y));
  const columns = Math.ceil(Math.sqrt(fixtures.length));
  // One grid unit between neighbours.
  const radius = Math.max(1, fixtures.length / (2 * Math.PI));
  return fixtures.map((f, i): Placed => {
    if (how === "row") return [f.id, left + i, top];
    if (how === "column") return [f.id, left, top + i];
    if (how === "grid") return [f.id, left + (i % columns), top + Math.floor(i / columns)];
    if (how === "mirror") return [f.id, round(left + right - f.x), f.y];
    if (how === "turn") return [f.id, round(left + bottom - f.y), round(top + f.x - left)];
    // The first light is at the top, and the rest follow clockwise.
    const angle = (i / fixtures.length) * 2 * Math.PI - Math.PI / 2;
    return [f.id, round(left + radius * (1 + Math.cos(angle))), round(top + radius * (1 + Math.sin(angle)))];
  });
}

export type Pick = "odd" | "even" | "third" | "invert" | "reverse" | "shuffle";
export const PICKS: [Pick, string][] = [
  ["odd", "Every other, from the first"], ["even", "Every other, from the second"], ["invert", "Invert selection"],
  ["reverse", "Reverse order"], ["shuffle", "Shuffle order"],
];

export function pick(selection: number[], all: number[], how: Pick, random = Math.random): number[] {
  if (how === "invert") return all.filter((id) => !selection.includes(id));
  if (how === "reverse") return selection.toReversed();
  if (how === "odd") return selection.filter((_, i) => i % 2 === 0);
  if (how === "third") return selection.filter((_, i) => i % 3 === 0);
  if (how === "even") return selection.filter((_, i) => i % 2 === 1);
  const mixed = [...selection];
  for (let i = mixed.length - 1; i > 0; i--) {
    const other = Math.floor(random() * (i + 1));
    [mixed[i], mixed[other]] = [mixed[other]!, mixed[i]!];
  }
  return mixed;
}

/** The lights on the left of the middle of these. Lights right in the middle belong to neither side. */
export function leftHalf(fixtures: { id: number; x: number }[]): number[] {
  const middle = (Math.min(...fixtures.map((f) => f.x)) + Math.max(...fixtures.map((f) => f.x))) / 2;
  return fixtures.filter((f) => f.x < middle).map((f) => f.id);
}
