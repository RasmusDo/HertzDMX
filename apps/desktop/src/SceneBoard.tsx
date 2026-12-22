import { Pencil, Play, Plus, Repeat, SkipForward, Square } from "lucide-react";
import { type CSSProperties, useLayoutEffect, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { byFolder } from "./fields";
import { folderHues } from "./folderHues";
import { sceneMenu } from "./sceneMenu";
import { isProgrammerEmpty, send, useApp } from "./store";
import { SCENE_DRAG } from "./timeline";
import type { Scene } from "./types";
import { showPanel } from "./workspace";

/** The height of a button and the gap below it, as in styles.css. */
const ROW = { small: 64, large: 90 };
/** What a folder needs above its buttons and for a scroll bar below them. */
const AROUND = 44;

/** How many buttons fit above each other. CSS can count them too, but then makes every folder as wide as with a single row. */
function useRows(height: number) {
  const [area, setArea] = useState<HTMLElement | null>(null);
  const [rows, setRows] = useState(4);
  useLayoutEffect(() => {
    if (!area) return;
    const watch = new ResizeObserver(([entry]) => setRows(Math.max(1, Math.floor((entry!.contentRect.height - AROUND) / height))));
    watch.observe(area);
    return () => watch.disconnect();
  }, [area, height]);
  return { setArea, rows };
}

/** Scenes as buttons, in columns for each folder. On the Touch page they are larger and cannot be edited by accident. */
export function SceneBoard({ large = false }: { large?: boolean }) {
  const show = useApp((s) => s.show);
  const [folder, setFolder] = useState<string | null>(null);
  const { setArea, rows } = useRows(large ? ROW.large : ROW.small);
  if (!show) return null;
  const { scenes } = show.project;
  const empty = isProgrammerEmpty(show);
  const folders = byFolder(scenes, (s) => s.folder);
  const hues = folderHues(scenes);
  const hue = (name: string) => ({ "--hue": hues.get(name) }) as CSSProperties;
  // A folder disappears with its last scene.
  const open = folders.some(([name]) => name === folder) ? folder : null;
  return (
    <div className={large ? "board large" : "board"}>
      {(folders.length > 1 || !large) && (
        <div className="board-tabs">
          {folders.length > 1 && <button aria-pressed={open === null} onClick={() => setFolder(null)}>All</button>}
          {folders.length > 1 && folders.map(([name]) => (
            <button key={name} style={hue(name)} aria-pressed={open === name} onClick={() => setFolder(name)}>{name || "Scenes"}</button>
          ))}
          <span className="space" />
          {!large && (
            <button disabled={empty} title={empty ? "Set some lights first, then store them as a scene" : "Stores the programmer as a new scene"}
              onClick={() => { send({ type: "createScene", name: `Scene ${scenes.length + 1}` }); showPanel("scene"); }}><Plus size={13} /> Scene</button>
          )}
        </div>
      )}
      {!scenes.length && <p className="hint">{large ? "Scenes you make under Control appear here as buttons." : "Set some lights, then press Scene to store them."}</p>}
      <div className="board-folders" ref={setArea} style={{ "--rows": rows } as CSSProperties}>
        {folders.filter(([name]) => open === null || open === name).map(([name, inside]) => (
          <section key={name} style={hue(name)} aria-label={name || "Scenes"}>
            {folders.length > 1 && <h3>{name || "Scenes"}</h3>}
            <div>{inside.map((scene) => <Card key={scene.id} scene={scene} large={large} />)}</div>
          </section>
        ))}
      </div>
    </div>
  );
}

function Card({ scene, large }: { scene: Scene; large: boolean }) {
  const { id, name, steps, loop } = scene;
  const run = useApp((s) => s.live?.scenes.find((r) => r.scene === id && r.phase !== "fadeOut"));
  const picked = useApp((s) => !large && s.scene === id);
  const at = steps.findIndex((step) => step.id === run?.step) + 1;
  const many = steps.length > 1;
  const waiting = run?.phase === "waitForUser";
  const text = run && many ? `Step ${at} of ${steps.length}` : many ? `${steps.length} steps` : "1 step";
  const Icon = run ? Square : Play;
  return (
    <div className={`scene-card${run ? " on" : ""}${picked ? " picked" : ""}`}
      onContextMenu={(e) => (large ? e.preventDefault() : openContextMenu(e, sceneMenu(scene, !!run)))}>
      <button className="play" aria-pressed={!!run} aria-label={run ? `Stop ${name}` : `Start ${name}`} title={large ? undefined : name} draggable={!large}
        onDragStart={(e) => { e.dataTransfer.setData(SCENE_DRAG, String(id)); e.dataTransfer.effectAllowed = "copy"; }}
        onClick={() => send(run ? { type: "stop", scene: id } : { type: "go", scene: id })}>
        <strong>{name}</strong>
        <small><Icon size={large ? 13 : 10} />{text}{loop && many && <Repeat size={large ? 13 : 10} />}</small>
        {run && <i style={{ width: `${run.progress * 100}%` }} />}
      </button>
      {large ? many && (
        <button className={waiting ? "side wait" : "side"} disabled={!run} aria-label={`Next step of ${name}`} onClick={() => send({ type: "next", scene: id })}><SkipForward size={20} /></button>
      ) : (
        <button className="side" aria-label={`Edit ${name}`} title="Shows its steps" onClick={() => { useApp.setState({ scene: id }); showPanel("scene"); }}><Pencil size={12} /></button>
      )}
    </div>
  );
}
