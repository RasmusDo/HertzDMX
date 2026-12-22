import type { Scene } from "./types";

/** Leaves out red and green, which mean trouble and running. Neighbors are far apart. */
const HUES = [28, 200, 285, 52, 325, 240, 175, 305];

/** A color for each folder, in the order the folders were first used, so that a new folder does not change the others. */
export function folderHues(scenes: Pick<Scene, "id" | "folder">[]): Map<string, number> {
  const hues = new Map([["", 215]]);
  for (const { folder } of [...scenes].sort((a, b) => a.id - b.id)) {
    if (!hues.has(folder)) hues.set(folder, HUES[(hues.size - 1) % HUES.length]!);
  }
  return hues;
}
