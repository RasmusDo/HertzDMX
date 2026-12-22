import { Pencil, Play, Repeat, SkipForward, Square } from "lucide-react";
import { type CSSProperties, type DragEvent, useLayoutEffect, useMemo, useState } from "react";
import { contentsOf, list, sceneLights } from "./contents";
import { openContextMenu } from "./ContextMenu";
import { folderHues } from "./folderHues";
import { MappedTo, openMapMenu } from "./MapControl";
import { NewScene } from "./NewScene";
import { ScenePicture } from "./ScenePicture";
import { type Drop, dropAt, dropClass, SceneArranger } from "./SceneArranger";
import { sceneMenu } from "./sceneMenu";
import { arrange, moveScene, sceneFolders } from "./sceneOrder";
import { changeStep, send, useApp } from "./store";
import { SCENE_DRAG } from "./timeline";
import type { Scene } from "./types";
import { showPanel } from "./workspace";

/** The height of a button and the gap below it, as in styles.css. */
const ROW = { small: 66, large: 92 };
const GAP = 6;
/** What a folder needs above its buttons and for a scroll bar below them. */
const AROUND = 44;
/** Without a name above them, only the scroll bar needs room. */
const BAR = 14;

/** How many buttons fit above each other. CSS can count them too, but then makes every folder as wide as with a single row. */
function useRows(height: number, around: number) {
  const [area, setArea] = useState<HTMLElement | null>(null);
  const [rows, setRows] = useState(4);
  useLayoutEffect(() => {
    if (!area) return;
    const watch = new ResizeObserver(([entry]) => setRows(Math.max(1, Math.floor((entry!.contentRect.height - around + GAP) / height))));
    watch.observe(area);
    return () => watch.disconnect();
  }, [area, height, around]);
  return { setArea, rows };
}

/** Scenes as buttons, in columns for each folder. On the Touch page they are larger and cannot be edited by accident. */
export function SceneBoard({ large = false, editing = false }: { large?: boolean; editing?: boolean }) {
  const show = useApp((s) => s.show);
  const [folder, setFolder] = useState<string | null>(null);
  const [drop, setDrop] = useState<Drop | null>(null);
  const named = editing || new Set(show?.project.scenes.map((s) => s.folder)).size > 1;
  const { setArea, rows } = useRows(large ? ROW.large : ROW.small, named ? AROUND : BAR);
  if (!show) return null;
  const { scenes } = show.project;
  if (editing && scenes.length) return <div className="board large"><SceneArranger rows={rows} setArea={setArea} /></div>;
  const folders = sceneFolders(scenes);
  const hues = folderHues(scenes);
  const hue = (name: string) => ({ "--hue": hues.get(name) }) as CSSProperties;
  // A folder disappears with its last scene.
  const open = folders.some(([name]) => name === folder) ? folder : null;
  const over = (event: DragEvent) => {
    if (large || !event.dataTransfer.types.includes(SCENE_DRAG)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    setDrop(dropAt(event.clientX, event.clientY, folders));
  };
  const dropped = (event: DragEvent) => {
    const id = Number(event.dataTransfer.getData(SCENE_DRAG)), to = dropAt(event.clientX, event.clientY, folders);
    setDrop(null);
    if (large || !id || !to) return;
    event.preventDefault();
    const command = arrange(folders, moveScene(folders, id, to.folder, to.before));
    if (command) send(command);
  };
  return (
    <div className={large ? "board large" : "board"}>
      {(folders.length > 1 || !large) && (
        <div className="board-tabs">
          {folders.length > 1 && <button aria-pressed={open === null} onClick={() => setFolder(null)}>All</button>}
          {folders.length > 1 && folders.map(([name]) => (
            <button key={name} style={name ? hue(name) : undefined} aria-pressed={open === name} onClick={() => setFolder(name)}>{name || "Scenes"}</button>
          ))}
          <span className="space" />
          {!large && <NewScene />}
        </div>
      )}
      {!scenes.length && <p className="hint">{large ? "Scenes you make under Control appear here as buttons." : "Set some lights, then press Scene to store them."}</p>}
      <div className="board-folders" ref={setArea} style={{ "--rows": rows } as CSSProperties} onDragOver={over} onDrop={dropped}
        onDragLeave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDrop(null); }}>
        {folders.filter(([name]) => open === null || open === name).map(([name, inside]) => (
          <section key={name} data-folder={name} style={hue(name)} aria-label={name || "Scenes"}>
            {folders.length > 1 && <h3>{name || "Scenes"}</h3>}
            <div>{inside.map((scene) => <Card key={scene.id} scene={scene} large={large} mark={dropClass(drop, name, inside, scene.id)} />)}</div>
          </section>
        ))}
      </div>
    </div>
  );
}

function Card({ scene, large, mark }: { scene: Scene; large: boolean; mark: string }) {
  const { id, name, steps, loop } = scene;
  const run = useApp((s) => s.live?.scenes.find((r) => r.scene === id && r.phase !== "fadeOut"));
  const project = useApp((s) => s.show!.project);
  const lights = useMemo(() => sceneLights(project, scene), [scene, project]);
  const picked = useApp((s) => !large && s.scene === id);
  const action = useMemo(() => ({ type: "scene", scene: id }) as const, [id]);
  const at = steps.findIndex((step) => step.id === run?.step) + 1;
  const many = steps.length > 1;
  const waiting = run?.phase === "waitForUser";
  const text = run && many ? `Step ${at} of ${steps.length}` : many ? `${steps.length} steps` : lights;
  const functions = useMemo(() => list(contentsOf(project, steps.map((s) => s.look)).categories), [project, steps]);
  const Icon = run ? Square : Play;
  return (
    <div data-scene={id} onPointerEnter={() => useApp.setState({ pointed: id })} onPointerLeave={() => useApp.setState({ pointed: null })} className={`scene-card${run ? " on" : ""}${picked ? " picked" : ""}${mark}`}
      onContextMenu={(e) => (large ? openMapMenu(e, { action, name }) : openContextMenu(e, sceneMenu(scene, !!run)))}>
      <button className="play" aria-pressed={!!run} aria-label={run ? `Stop ${name}` : `Start ${name}`} title={large ? undefined : `${name}\n${lights}\nDrag it to move it, or onto a timeline`} draggable={!large}
        onDragStart={(e) => { e.dataTransfer.setData(SCENE_DRAG, String(id)); e.dataTransfer.effectAllowed = "copyMove"; }}
        onClick={() => send(run ? { type: "stop", scene: id } : { type: "go", scene: id })}>
        <ScenePicture scene={scene} />
        <span className="about">
          <strong>{name}</strong>
          <small><Icon size={large ? 13 : 10} /><span>{text}{many && !large && !run && ` · ${lights}`}</span>{loop && many && <Repeat size={large ? 13 : 10} />}</small>
          {!many && <small><span>{functions}</span></small>}
          {large && many && <small><span>{lights}</span></small>}
        </span>
        {run && <i style={{ width: `${run.progress * 100}%` }} />}
        <MappedTo action={action} />
      </button>
      {large ? many && (
        <button className={waiting ? "side wait" : "side"} disabled={!run} aria-label={`Next step of ${name}`} onClick={() => send({ type: "next", scene: id })}><SkipForward size={20} /></button>
      ) : (
        <button className="side" aria-label={`Edit ${name}`} title={many ? "Shows its steps" : "Puts it back in your hands to change it"} onClick={() => {
          useApp.setState({ scene: id });
          if (many || !steps[0]) showPanel("scene");
          else {
            changeStep({ scene: id, step: steps[0].id });
            showPanel("effects");
          }
        }}><Pencil size={12} /></button>
      )}
    </div>
  );
}
