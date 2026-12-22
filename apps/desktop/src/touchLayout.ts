import type { TouchItem } from "./types";

/** Every page has this many cells, as in hertz-model. */
export const COLUMNS = 16;
export const ROWS = 9;

type Box = Pick<TouchItem, "x" | "y" | "width" | "height">;

const between = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** Moves by whole cells and stops at the edge of the page. */
export const moved = <T extends Box>(item: T, dx: number, dy: number): T => ({
  ...item, x: between(item.x + dx, 0, COLUMNS - item.width), y: between(item.y + dy, 0, ROWS - item.height),
});

export const resized = <T extends Box>(item: T, dx: number, dy: number): T => ({
  ...item, width: between(item.width + dx, 1, COLUMNS - item.x), height: between(item.height + dy, 1, ROWS - item.y),
});

const overlaps = (a: Box, b: Box) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

/** The first place where something fits without covering anything, row by row, or null. */
export function freePlace(items: Box[], width: number, height: number): Box | null {
  for (let y = 0; y + height <= ROWS; y++) {
    for (let x = 0; x + width <= COLUMNS; x++) {
      const place = { x, y, width, height };
      if (!items.some((item) => overlaps(item, place))) return place;
    }
  }
  return null;
}

/** Gives an item another size where it is, or in a free place when it would cover something there. */
export function reshaped(item: Box, others: Box[], width: number, height: number): Box {
  const here = { x: between(item.x, 0, COLUMNS - width), y: between(item.y, 0, ROWS - height), width, height };
  return others.some((other) => overlaps(other, here)) ? freePlace(others, width, height) ?? here : here;
}
