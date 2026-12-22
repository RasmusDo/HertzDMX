import type { Command, Scene } from "./types";

type Item = Pick<Scene, "id" | "folder">;
export type Folder<T extends Item = Scene> = [name: string, scenes: T[]];

/** Scenes in the order the user gave them. A folder stands where its first scene does, and what is in no folder comes first. */
export function sceneFolders<T extends Item>(scenes: T[]): Folder<T>[] {
  const folders = new Map<string, T[]>([["", []]]);
  for (const scene of scenes) folders.set(scene.folder, [...(folders.get(scene.folder) ?? []), scene]);
  return [...folders].filter(([, inside]) => inside.length);
}

/** Moves a scene to a folder, in front of another scene there or to the end. */
export function moveScene<T extends Item>(folders: Folder<T>[], id: number, to: string, before: number | null): Folder<T>[] {
  const scene = folders.flatMap(([, inside]) => inside).find((s) => s.id === id);
  if (!scene || before === id) return folders;
  const rest: Folder<T>[] = folders.map(([name, inside]) => [name, inside.filter((s) => s.id !== id)]);
  if (!rest.some(([name]) => name === to)) rest.push([to, []]);
  return rest.map(([name, inside]) => {
    if (name !== to) return [name, inside];
    const at = inside.findIndex((s) => s.id === before);
    return [name, at < 0 ? [...inside, scene] : [...inside.slice(0, at), scene, ...inside.slice(at)]];
  });
}

/** Moves a folder one place back or forward. Scenes in no folder stay first. */
export function moveFolder<T extends Item>(folders: Folder<T>[], name: string, step: -1 | 1): Folder<T>[] {
  const from = folders.findIndex(([n]) => n === name), other = folders[from + step];
  if (!name || !other?.[0]) return folders;
  const next = [...folders];
  next[from + step] = folders[from]!;
  next[from] = other;
  return next;
}

/** A name that another folder already has puts both together. */
export function renameFolder<T extends Item>(folders: Folder<T>[], from: string, to: string): Folder<T>[] {
  const scenes = folders.find(([name]) => name === from)?.[1] ?? [];
  if (from === to) return folders;
  if (!folders.some(([name]) => name === to)) return folders.map(([name, inside]) => [name === from ? to : name, inside]);
  return folders.filter(([name]) => name !== from).map(([name, inside]) => [name, name === to ? [...inside, ...scenes] : inside]);
}

export function newFolderName(folders: Folder<Item>[]): string {
  for (let n = 1; ; n++) {
    const name = n === 1 ? "New folder" : `New folder ${n}`;
    if (!folders.some(([other]) => other === name)) return name;
  }
}

/** null when nothing changed. */
export function arrange(before: Folder<Item>[], after: Folder<Item>[]): Command | null {
  const places = (folders: Folder<Item>[]) => folders.flatMap(([folder, inside]) => inside.map(({ id }) => ({ scene: id, folder })));
  const scenes = places(after);
  return JSON.stringify(scenes) === JSON.stringify(places(before)) ? null : { type: "arrangeScenes", scenes };
}
