import { expect, test } from "vitest";
import type { Rgb } from "./effects/shapes";
import { stripes, swapped } from "./palettes";

const swaps: [Rgb, Rgb][] = [[[1, 0, 0], [0, 0, 1]], [[1, 0.5, 0], [0, 1, 0]]];

test("a color becomes the one of the palette and stays as bright", () => {
  expect(swapped([0.5, 0, 0], swaps)).toEqual([0, 0, 0.5]);
  expect(swapped([1, 0.45, 0], swaps)).toEqual([0, 1, 0]);
});

test("white, black and colors that the scene does not have stay", () => {
  for (const colour of [[1, 1, 1], [0, 0, 0], [0, 1, 1]] as Rgb[]) expect(swapped(colour, swaps)).toEqual(colour);
  expect(swapped([1, 0, 0], undefined)).toEqual([1, 0, 0]);
});

test("stripes have the same width", () => expect(stripes([[1, 0, 0], [0, 0, 1]])).toBe("linear-gradient(to right, #ff0000 0% 50%, #0000ff 50% 100%)"));
