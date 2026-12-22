import { ChevronLeft, ChevronRight, FolderPlus, Trash2 } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type PointerEvent, useLayoutEffect, useRef, useState } from "react";
import { FolderField, TextField } from "./fields";
import { folderHues } from "./folderHues";
import { lightsText, sceneLights } from "./sceneLights";
import { arrange, type Folder, moveFolder, moveScene, newFolderName, renameFolder, sceneFolders } from "./sceneOrder";
import { send, useApp } from "./store";
import type { Scene } from "./types";

/** Where a scene would land: in front of another scene, or last in the folder when `before` is null. */
export interface Drop { folder: string; before: number | null }

/** Finds the place under the pointer in anything marked with `data-folder` and `data-scene`. */
export function dropAt(x: number, y: number, folders: Folder[], moving?: number): Drop | null {
  // The card that is being moved is always under the pointer.
  const isMoving = (card: Element | null) => card instanceof HTMLElement && Number(card.dataset.scene) === moving;
  const under = document.elementsFromPoint(x, y).filter((e) => !isMoving(e.closest("[data-scene]")));
  const section = under.map((e) => e.closest<HTMLElement>("[data-folder]")).find(Boolean);
  if (!section) return null;
  const folder = section.dataset.folder!;
  // Only the column under the pointer counts, together with the gaps between its cards.
  const column = [...section.querySelectorAll<HTMLElement>("[data-scene]")].filter((card) => {
    const { left, right } = card.getBoundingClientRect();
    return !isMoving(card) && left - 3 <= x && x <= right + 3;
  });
  const idOf = (card?: HTMLElement) => (card ? Number(card.dataset.scene) : null);
  const below = column.find((card) => { const { top, height } = card.getBoundingClientRect(); return y < top + height / 2; });
  if (below) return { folder, before: idOf(below) };
  const inside = folders.find(([name]) => name === folder)?.[1].filter((s) => s.id !== moving) ?? [];
  const last = inside.findIndex((s) => s.id === idOf(column.at(-1)));
  return { folder, before: last < 0 ? null : inside[last + 1]?.id ?? null };
}

/** Marks the card that the line of a drop is drawn at. */
export function dropClass(drop: Drop | null | undefined, folder: string, inside: Scene[], id: number): string {
  if (drop?.folder !== folder) return "";
  return drop.before === id ? " drop-before" : drop.before === null && inside.at(-1)?.id === id ? " drop-after" : "";
}

type Drag = { id: number; startX: number; startY: number; x: number; y: number; drop: Drop | null };

/** The scenes of the overview standing still, so that they can be moved without starting them. */
export function SceneArranger({ rows, setArea }: { rows: number; setArea: (area: HTMLElement | null) => void }) {
  const project = useApp((s) => s.show!.project);
  const [picked, setPicked] = useState<number | null>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  /** Moving an element in the page takes the focus away from it, and may put it out of view. */
  const refocus = useRef(false);
  const folders = sceneFolders(project.scenes);
  const hues = folderHues(project.scenes);
  const scene = project.scenes.find((s) => s.id === picked);
  const fresh = newFolderName(folders);
  useLayoutEffect(() => {
    if (!refocus.current) return;
    refocus.current = false;
    document.querySelector<HTMLElement>(`.arranging [data-scene="${picked}"]`)?.focus();
    document.querySelector(`.arranging [data-scene="${picked}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [project.scenes, picked]);

  const save = (next: Folder[]) => {
    const command = arrange(folders, next);
    if (command) send(command);
  };
  const down = (event: PointerEvent, id: number) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    setPicked(id);
    setDrag({ id, startX: event.clientX, startY: event.clientY, x: 0, y: 0, drop: null });
  };
  const follow = (event: PointerEvent): Drag | null => {
    if (!drag) return null;
    const x = event.clientX - drag.startX, y = event.clientY - drag.startY;
    // A finger is never quite still.
    if (!drag.drop && Math.hypot(x, y) < 8) return drag;
    return { ...drag, x, y, drop: dropAt(event.clientX, event.clientY, folders, drag.id) };
  };
  const up = (event: PointerEvent) => {
    const end = follow(event);
    setDrag(null);
    if (!end?.drop) return;
    refocus.current = true;
    save(moveScene(folders, end.id, end.drop.folder, end.drop.before));
  };
  const key = (event: KeyboardEvent, { id, folder }: Scene) => {
    const at = folders.findIndex(([name]) => name === folder), inside = folders[at]![1], index = inside.findIndex((s) => s.id === id);
    const step = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
    if (event.key === "ArrowUp" && index > 0) save(moveScene(folders, id, folder, inside[index - 1]!.id));
    else if (event.key === "ArrowDown" && index < inside.length - 1) save(moveScene(folders, id, folder, inside[index + 2]?.id ?? null));
    else if (step && folders[at + step]) save(moveScene(folders, id, folders[at + step]![0], null));
    else if (event.key === "Delete") send({ type: "deleteScene", scene: id });
    else return;
    refocus.current = event.key !== "Delete";
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <>
      <div className="bar">
        {scene ? <Settings scene={scene} folders={folders.map(([name]) => name)} /> : (
          <p className="hint">Drag scenes to move them, also to another folder. Press one to rename or delete it. To place buttons anywhere you like, make your own page with + Page.</p>
        )}
      </div>
      <div className="board-folders arranging" ref={setArea} style={{ "--rows": rows } as CSSProperties}>
        {folders.map(([name, inside], i) => (
          <section key={name} data-folder={name} style={{ "--hue": hues.get(name) } as CSSProperties} aria-label={name || "No folder"}>
            <div className="folder-name">
              <TextField empty label="Folder name" placeholder="No folder" value={name} onChange={(to) => save(renameFolder(folders, name, to))} />
              {name && <>
                <button aria-label={`Move ${name} back`} title="Move the folder back" disabled={!folders[i - 1]?.[0]} onClick={() => save(moveFolder(folders, name, -1))}><ChevronLeft size={16} /></button>
                <button aria-label={`Move ${name} forward`} title="Move the folder forward" disabled={i === folders.length - 1} onClick={() => save(moveFolder(folders, name, 1))}><ChevronRight size={16} /></button>
              </>}
            </div>
            <div>
              {inside.map((s) => {
                const moving = drag?.id === s.id && !!drag.drop;
                return (
                  <button key={s.id} data-scene={s.id} aria-pressed={picked === s.id} onKeyDown={(e) => key(e, s)} onClick={() => setPicked(s.id)}
                    className={`scene-card${picked === s.id ? " chosen" : ""}${moving ? " moving" : ""}${dropClass(drag?.drop, name, inside.filter((o) => o.id !== drag?.id), s.id)}`}
                    style={moving ? { transform: `translate(${drag.x}px, ${drag.y}px)` } : undefined}
                    onPointerDown={(e) => down(e, s.id)} onPointerMove={(e) => setDrag(follow(e))} onPointerUp={up} onPointerCancel={() => setDrag(null)}>
                    <strong>{s.name}</strong>
                    <small>{lightsText(sceneLights(s, project), project)}</small>
                  </button>
                );
              })}
            </div>
          </section>
        ))}
        {!!project.scenes.length && (
          <section data-folder={fresh} className={drag?.drop?.folder === fresh ? "new-folder over" : "new-folder"}>
            <p className="hint"><FolderPlus size={22} />Drop a scene here to make a new folder</p>
          </section>
        )}
      </div>
    </>
  );
}

function Settings({ scene, folders }: { scene: Scene; folders: string[] }) {
  const { id, steps: _, ...settings } = scene;
  const change = (part: { name: string } | { folder: string }) => send({ type: "setSceneSettings", scene: id, settings: { ...settings, ...part } });
  return (
    <>
      <TextField key={id} label="Name" value={scene.name} onChange={(name) => change({ name })} />
      <FolderField value={scene.folder} folders={folders} onChange={(folder) => change({ folder })} />
      <button title="Undo brings it back" onClick={() => send({ type: "deleteScene", scene: id })}><Trash2 size={13} /> Delete scene</button>
    </>
  );
}
