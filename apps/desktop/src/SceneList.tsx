import { Play, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { FolderButton, useClosed } from "./fields";
import { NewScene } from "./NewScene";
import { send, useApp } from "./store";
import { sceneFolders } from "./sceneOrder";
import { sceneMenu } from "./sceneMenu";
import { SCENE_DRAG } from "./timeline";

export function SceneList() {
  const show = useApp((s) => s.show);
  const open = useApp((s) => s.scene);
  // As text, so the list redraws when a scene starts or stops and not on every frame.
  const running = useApp((s) => s.live?.scenes.filter((r) => r.phase !== "fadeOut").map((r) => r.scene).join() ?? "").split(",");
  const [search, setSearch] = useState("");
  const { isClosed, toggle } = useClosed();
  if (!show) return null;
  const { scenes } = show.project;
  const found = scenes.filter((s) => s.name.toLowerCase().includes(search.trim().toLowerCase()));
  return (
    <div className="panel">
      <div className="bar">
        <input type="search" aria-label="Search scenes" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
        <NewScene />
      </div>
      {!scenes.length && <p className="hint">Set some lights, then press Scene to store them.</p>}
      {sceneFolders(found).map(([folder, inside]) => (
        <section key={folder}>
          {folder && <FolderButton name={folder} count={inside.length} closed={isClosed(folder)} onClick={() => toggle(folder)} />}
          {!isClosed(folder) && <ul className="scene-list">
            {inside.map((s) => {
              const on = running.includes(String(s.id));
              return (
                <li key={s.id} className={open === s.id ? "selected" : ""} draggable title="Drag it onto a timeline to use it there"
                  onDragStart={(e) => { e.dataTransfer.setData(SCENE_DRAG, String(s.id)); e.dataTransfer.effectAllowed = "copy"; }} onContextMenu={(e) => openContextMenu(e, sceneMenu(s, on))}>
                  <button aria-label={on ? `Stop ${s.name}` : `Start ${s.name}`} className={on ? "running" : ""}
                    onClick={() => send(on ? { type: "stop", scene: s.id } : { type: "go", scene: s.id })}>
                    {on ? <Square size={12} /> : <Play size={12} />}
                  </button>
                  <button className="name" onClick={() => useApp.setState({ scene: s.id })}>{s.name}</button>
                  <span className="hint">{s.steps.length}</span>
                  <button aria-label={`Delete ${s.name}`} title="Delete" onClick={() => send({ type: "deleteScene", scene: s.id })}><Trash2 size={12} /></button>
                </li>
              );
            })}
          </ul>}
        </section>
      ))}
    </div>
  );
}
