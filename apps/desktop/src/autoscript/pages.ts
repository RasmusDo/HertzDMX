import { addPieces, control, type Piece, scenePieces, sizeOf } from "../touchStarts";
import type { Scene, TouchPage } from "../types";
import type { Made } from "./types";

/** Where the buttons for new looks go. */
export type Target = "none" | "new" | number;

/** A heading as wide as a button, so that the rows below it stay in line. */
const small = (content: Piece["content"]): [number, number] => (content.type === "text" ? [2, 1] : sizeOf(content));

/**
 * Pages with a button for every new scene, and first one for each palette and for the scenes' own colors. They go on the chosen page first, and on more new pages when it is full.
 * Scenes for a single function get the name of their lights above them, because "Snap" does not say who snaps.
 */
export function pagesFor(made: Made[], target: Target, pages: TouchPage[], scenes: Pick<Scene, "id" | "folder">[], palettes: number[] = []): TouchPage[] {
  if (target === "none" || !made.length) return [];
  const wanted = new Map(made.map((m) => [m.scene, m]));
  // The new scenes have to be there for the colors of their folders.
  const all = [...scenes.filter((s) => !wanted.has(s.id)), ...made.map(({ scene, folder }) => ({ id: scene, folder }))];
  let page = pages.find((p) => p.id === target);
  const there = new Set(page?.items.flatMap(({ content }) => (content.type === "control" && content.action.type === "palette" ? [content.action.palette] : [])));
  let left: Piece[] = (palettes.length ? [0, ...new Set(palettes)] : []).filter((palette) => !there.has(palette)).map((palette) => ({ content: control({ type: "palette", palette }), hue: null }));
  for (const folder of new Set(made.map((m) => m.folder))) {
    const inside = scenePieces(all, folder).flatMap(({ content, hue }): Piece[] => {
      const action = content.type === "control" ? content.action : null;
      const look = action?.type === "scene" ? wanted.get(action.scene) : undefined;
      // A strobe runs as long as a finger is on it.
      return look && content.type === "control" ? [{ content: { ...content, button: look.function === "strobe" ? "hold" : "toggle" }, hue }] : [];
    });
    if (made.some((m) => m.folder === folder && m.function)) left.push({ content: { type: "text" }, hue: inside[0]?.hue ?? null, label: folder });
    left = left.concat(inside);
  }
  const result: TouchPage[] = [];
  while (left.length) {
    const taken = new Set([...pages, ...result].map((p) => p.name));
    const names = ["Autoscript", ...Array.from({ length: taken.size }, (_, i) => `Autoscript ${i + 2}`)];
    const { id, name, items } = page ?? { id: 0, name: names.find((n) => !taken.has(n))!, items: [] };
    let next = items, used = 0;
    for (const piece of left) {
      const placed = addPieces(next, [piece], small);
      if (placed.left) break;
      next = placed.items;
      used++;
    }
    if (used) result.push({ id, name, items: next });
    // An empty page has room for something, so this ends.
    left = left.slice(used);
    page = undefined;
  }
  return result;
}
