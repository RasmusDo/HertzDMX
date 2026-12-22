import type { Scene } from "./types";

/** Leaves out red and green, which mean trouble and running. Neighbors are far apart. */
const HUES = [28, 200, 285, 52, 325, 240, 175, 305];

/** A color for each folder. It comes from the name, so that moving scenes and folders around never changes it. */
export function folderHues(scenes: Pick<Scene, "folder">[]): Map<string, number> {
  const hues = new Map([["", 215]]);
  const names = [...new Set(scenes.map((s) => s.folder))].filter(Boolean).sort();
  const used = new Set<number>();
  for (const name of names) {
    // Two folders share a color only when there are more folders than colors.
    if (used.size === HUES.length) used.clear();
    let at = [...name].reduce((sum, letter) => (sum * 31 + letter.codePointAt(0)!) % 9973, 7) % HUES.length;
    while (used.has(at)) at = (at + 1) % HUES.length;
    used.add(at);
    hues.set(name, HUES[at]!);
  }
  return hues;
}
