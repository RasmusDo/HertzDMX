import { expect, test } from "vitest";
import { COLUMNS, ROWS } from "./touchLayout";
import { addPieces, control, scenePieces, startItems, STARTS } from "./touchStarts";
import type { Project } from "./types";

const project = {
  scenes: Array.from({ length: 80 }, (_, i) => ({ id: i + 1, name: `${i}`, folder: i % 2 ? "Colors" : "" })),
  presets: Array.from({ length: 30 }, (_, i) => ({ id: i + 1, page: 0, slot: i })),
  palettes: [{ id: 1 }, { id: 2 }],
  masters: [1, 2, 3, 4].map((id) => ({ id, kind: { type: id === 1 ? "speed" : "group" } })),
} as unknown as Project;

test("ready-made pages stay inside the page, and nothing in them overlaps", () => {
  for (const [start] of STARTS) for (const from of [project, { scenes: [], presets: [], masters: [], palettes: [] }]) {
    const cells = startItems(start, from).flatMap((i) => Array.from({ length: i.width * i.height }, (_, n) => [i.x + (n % i.width), i.y + Math.floor(n / i.width)] as const));
    expect(new Set(cells.map(String)).size).toBe(cells.length);
    for (const [x, y] of cells) expect(x < COLUMNS && y < ROWS).toBe(true);
  }
});

test("scenes come by folder and in its color", () => {
  const pieces = scenePieces(project.scenes, "Colors");
  expect(pieces).toHaveLength(40);
  expect(pieces[0]!.hue).not.toBeNull();
  expect(scenePieces(project.scenes)[0]!.hue).toBeNull();
});

test("says how many pieces did not fit", () => {
  const button = { content: control({ type: "blackout" }), hue: null };
  const full = addPieces([], Array.from({ length: 80 }, () => button), () => [2, 1]);
  expect(full).toMatchObject({ left: 8 });
  expect(full.items).toHaveLength(72);
  expect(addPieces(full.items, [{ content: { type: "stage" }, hue: null }], () => [6, 5]).left).toBe(1);
});
