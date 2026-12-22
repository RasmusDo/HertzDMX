import { Play, Plus, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { byFolder, FolderButton, useClosed } from "./fields";
import { isProgrammerEmpty, send, useApp } from "./store";
import { SCENE_DRAG } from "./timeline";
import { showPanel } from "./workspace";

export function SceneList() {
  const show = useApp((s) => s.show);
  const open = useApp((s) => s.scene);
  // As text, so the list redraws when a scene starts or stops and not on every frame.
  const running = useApp((s) => s.live?.scenes.filter((r) => r.phase !== "fadeOut").map((r) => r.scene).join() ?? "").split(",");
  const [search, setSearch] = useState("");
  const { isClosed, toggle } = useClosed();
  if (!show) return null;
  const { scenes } = show.project;
  const empty = isProgrammerEmpty(show);
  const found = scenes.filter((s) => s.name.toLowerCase().includes(search.trim().toLowerCase()));
  return (
    <div className="panel">
      <div className="bar">
        <input type="search" aria-label="Search scenes" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
        <button className="primary" disabled={empty} title={empty ? "Set some lights first, then store them as a scene" : "Stores the programmer as a new scene"}
          onClick={() => send({ type: "createScene", name: `Scene ${scenes.length + 1}` })}><Plus size={13} /></button>
      </div>
      {!scenes.length && <p className="hint">Set some lights, then press + to store them as a scene.</p>}
      {byFolder(found, (s) => s.folder).map(([folder, inside]) => (
        <section key={folder}>
          {folder && <FolderButton name={folder} count={inside.length} closed={isClosed(folder)} onClick={() => toggle(folder)} />}
          {!isClosed(folder) && <ul className="scene-list">
            {inside.map((s) => {
              const on = running.includes(String(s.id));
              return (
                <li key={s.id} className={open === s.id ? "selected" : ""} draggable title="Drag it onto a timeline to use it there"
                  onDragStart={(e) => { e.dataTransfer.setData(SCENE_DRAG, String(s.id)); e.dataTransfer.effectAllowed = "copy"; }} onContextMenu={(e) => openContextMenu(e, [
                  on ? { label: "Stop", run: () => send({ type: "stop", scene: s.id }) } : { label: "Start", run: () => send({ type: "go", scene: s.id }) },
                  { label: "Open and rename", run: () => { useApp.setState({ scene: s.id }); showPanel("scene"); } },
                  { label: "Add the programmer as a step", disabled: empty, run: () => send({ type: "addStep", scene: s.id }) },
                  null,
                  { label: "Delete", danger: true, run: () => send({ type: "deleteScene", scene: s.id }) },
                ])}>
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
