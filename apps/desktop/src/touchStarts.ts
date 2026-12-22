import { folderHues } from "./folderHues";
import { sceneFolders } from "./sceneOrder";
import { isFader } from "./touchActions";
import { COLUMNS, freePlace, ROWS } from "./touchLayout";
import type { Action, Project, Scene, TouchItem } from "./types";

export type TouchContent = TouchItem["content"];
/** Something to put on a page, before it has a place. */
export interface Piece { content: TouchContent; hue: number | null; label?: string }

type Shown = Pick<Project, "scenes" | "presets" | "masters" | "palettes">;
type Area = { x: number; y: number; width: number; height: number };

export const control = (action: Action): TouchContent => ({ type: "control", action, button: "toggle" });
const plain = (action: Action): Piece => ({ content: control(action), hue: null });

/** Buttons for scenes, in the order and the colors of their folders. */
export function scenePieces(scenes: Pick<Scene, "id" | "folder">[], folder?: string): Piece[] {
  const hues = folderHues(scenes);
  return sceneFolders(scenes).filter(([name]) => folder === undefined || name === folder)
    .flatMap(([name, inside]) => inside.map(({ id }) => ({ content: control({ type: "scene", scene: id }), hue: name ? hues.get(name)! : null })));
}

/** Pages to begin with, because an empty one does not show what is possible. */
export const STARTS = [
  ["all", "Stage, scenes and faders", "A bit of everything"],
  ["stage", "Large stage view", "Pick lights on the stage, with faders beside it"],
  ["scenes", "Scenes and faders", "As many scene buttons as fit"],
] as const;
export type Start = (typeof STARTS)[number][0];

export function startItems(start: Start, { scenes, presets, masters, palettes }: Shown): TouchItem[] {
  const items: TouchItem[] = [];
  const put = ({ content, hue, label = "" }: Piece, place: Area) => items.push({ id: items.length + 1, ...place, label, hue, content });
  /** As many as fit, row by row. */
  const fill = (area: Area, width: number, height: number, pieces: Piece[]) => {
    const across = Math.floor(area.width / width), most = across * Math.floor(area.height / height);
    pieces.slice(0, most).forEach((piece, i) => put(piece, { x: area.x + (i % across) * width, y: area.y + Math.floor(i / across) * height, width, height }));
  };
  if (start === "all") {
    put({ content: { type: "stage" }, hue: null }, { x: 0, y: 0, width: 8, height: 5 });
    const colours = palettes.length ? [0, ...palettes.map((p) => p.id)].slice(0, 6) : [], below = Math.ceil(colours.length / 2);
    fill({ x: 8, y: 0, width: 4, height: below }, 2, 1, colours.map((palette) => plain({ type: "palette", palette })));
    fill({ x: 8, y: below, width: 4, height: 5 - below }, 2, 1, [...presets].sort((a, b) => a.page - b.page || a.slot - b.slot).map((p) => plain({ type: "preset", preset: p.id, fixtures: [], groups: [] })));
    fill({ x: 0, y: 5, width: 12, height: 4 }, 2, 1, scenePieces(scenes));
  } else if (start === "stage") put({ content: { type: "stage" }, hue: null }, { x: 0, y: 0, width: 12, height: ROWS });
  else fill({ x: 0, y: 0, width: 12, height: ROWS }, 2, 1, scenePieces(scenes));

  const groups = masters.filter((m) => m.kind.type === "group").slice(0, 2);
  fill({ x: 12, y: 0, width: COLUMNS - 12, height: 7 }, 1, 7, [
    plain({ type: "grandMaster" }), ...groups.map((m) => plain({ type: "groupMaster", master: m.id })), plain({ type: "speed", master: 0 }),
  ]);
  fill({ x: 12, y: 7, width: 4, height: 2 }, 2, 1, [
    plain({ type: "tapTempo", master: 0 }), plain({ type: "clearProgrammer" }), plain({ type: "blackout" }), plain({ type: "stopAll" }),
  ]);
  return items;
}

/** Large enough for a finger, on a screen of any size. */
export const sizeOf = (content: TouchContent): [number, number] =>
  content.type === "stage" ? [6, 5] : content.type === "text" ? [3, 1] : isFader(content.action) ? [1, 4] : [2, 1];

/** Puts pieces in the first free places. Says how many did not fit. */
export function addPieces(items: TouchItem[], pieces: Piece[], sizeOf: (content: TouchContent) => [number, number]): { items: TouchItem[]; left: number } {
  const next = [...items];
  let left = 0;
  for (const { content, hue, label = "" } of pieces) {
    const [width, height] = sizeOf(content);
    // A stage view that is squeezed into one cell would look like a mistake.
    const place = freePlace(next, width, height) ?? (content.type === "stage" ? freePlace(next, 4, 3) : freePlace(next, 1, 1));
    if (place) next.push({ id: Math.max(0, ...next.map((i) => i.id)) + 1, ...place, label, hue, content });
    else left++;
  }
  return { items: next, left };
}
