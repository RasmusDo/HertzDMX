import { Check } from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { type Category, categoryOf, controlsOf } from "./attributes";
import { contentsOf, list, nameLights } from "./contents";
import { addNextStep, isProgrammerEmpty, programmerLook, saveAsScene, saveChanges, send, startNextStep, stepAt, useApp } from "./store";
import type { Attribute, Snapshot } from "./types";
import { openTab, useTab } from "./workspace";

/** Every function of the lights in these categories. */
function attributesIn(project: Snapshot["project"], categories: Category[]): Attribute[] {
  const modes = project.fixtures.flatMap((f) => project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode] ?? []);
  const all = new Set<Attribute>(["dimmer", ...[...new Set(modes)].flatMap((mode) => controlsOf(mode).map((c) => c.attribute))]);
  return [...all].filter((a) => categories.includes(categoryOf(a)));
}

/** Always says what is not saved yet, and turns it into a scene. */
export function SaveBar() {
  const show = useApp((s) => s.show);
  const saving = useApp((s) => s.saving);
  const saved = useApp((s) => s.saved);
  const changing = useApp((s) => s.changing);
  const adding = useApp((s) => s.adding);
  const tab = useTab((s) => s.tab);
  const contents = useMemo(() => show && contentsOf(show.project, [programmerLook(show)]), [show]);
  if (!show || !contents) return null;
  const { project } = show;
  const empty = isProgrammerEmpty(show);
  if (saving && !empty) return <SaveForm key={saving.join()} show={show} first={saving} />;
  const scene = saved && project.scenes.find((s) => s.id === saved.scene);
  if (scene) {
    const { lights, categories } = contentsOf(project, scene.steps.map((s) => s.look));
    const close = () => useApp.setState({ saved: null });
    return (
      <div className="save-bar saved" role="status">
        <Check size={18} /><strong>{saved.changed ? `Changes to “${scene.name}” are saved` : `Saved as “${scene.name}”`}</strong>
        <span>{nameLights(project, lights)}{categories.length > 0 && `: ${list(categories)}`}. It is on your Touch page.</span>
        <span className="space" />
        <button disabled={!empty} title={empty ? "Puts the look back in your hands, to change it and add it as the next step" : "Save or clear the rest first"}
          onClick={() => startNextStep(scene)}>Add a step</button>
        {tab !== "touch" && <button onClick={() => { close(); openTab("touch"); }}>Show on Touch</button>}
        <button onClick={close}>OK</button>
      </div>
    );
  }
  if (tab !== "control") return null;
  if (empty) return <div className="save-bar" role="status"><span className="hint">Nothing unsaved. Select lights and give them an effect, or press a scene.</span></div>;
  const edited = changing && stepAt(show, changing) && project.scenes.find((s) => s.id === changing.scene);
  const longer = adding === null ? undefined : project.scenes.find((s) => s.id === adding);
  const start = () => useApp.setState({ saving: contents.categories });
  return (
    <div className="save-bar work" role="status">
      <strong>{edited ? `Editing “${edited.name}”` : longer ? `Step ${longer.steps.length + 1} of “${longer.name}”` : "Not saved yet"}</strong>
      <span>{nameLights(project, contents.lights)}{contents.categories.length > 0 && `: ${list(contents.categories)}`}</span>
      <span className="space" />
      <button title="Lets go of everything that is not saved" onClick={() => send({ type: "clearProgrammer" })}>Clear</button>
      {longer ? <><button onClick={start}>Save as a new scene</button><button className="primary" onClick={() => addNextStep(longer.id)}>Add step {longer.steps.length + 1}</button></> : edited ? <><button onClick={start}>Save as a new scene</button><button className="primary" onClick={saveChanges}>Save changes</button></> : <button className="primary" onClick={start}>4. Save as scene</button>}
    </div>
  );
}

function SaveForm({ show, first }: { show: Snapshot; first: Category[] }) {
  const { project } = show;
  const look = programmerLook(show);
  const all = contentsOf(project, [look]);
  const [name, setName] = useState(`Scene ${project.scenes.length + 1}`);
  const [folder, setFolder] = useState("");
  const [chosen, setChosen] = useState(first);
  const included = all.categories.filter((c) => chosen.includes(c));
  const close = () => useApp.setState({ saving: null });
  const save = (event: FormEvent) => {
    event.preventDefault();
    if (!included.length) return;
    saveAsScene(name.trim() || `Scene ${project.scenes.length + 1}`, folder.trim(), included.length < all.categories.length ? attributesIn(project, included) : []);
  };
  return (
    <form className="save-bar work" onSubmit={save} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); close(); } }}>
      <label>Name <input autoFocus value={name} onFocus={(e) => e.target.select()} onChange={(e) => setName(e.target.value)} /></label>
      <label>Folder <input list="scene-folders" placeholder="No folder" value={folder} onChange={(e) => setFolder(e.target.value)} /></label>
      <datalist id="scene-folders">{[...new Set(project.scenes.map((s) => s.folder).filter(Boolean))].sort().map((f) => <option key={f} value={f} />)}</datalist>
      <span className="include" role="group" aria-label="Include"><span className="hint">Include</span>
        {all.categories.map((c) => <label key={c} className="check"><input type="checkbox" checked={chosen.includes(c)} onChange={(e) => setChosen(e.target.checked ? [...chosen, c] : chosen.filter((o) => o !== c))} />{c}</label>)}
      </span>
      <span>{nameLights(project, contentsOf(project, [look], included).lights)}</span>
      <span className="space" />
      <button type="button" onClick={close}>Cancel</button>
      <button className="primary" disabled={!included.length}>Save</button>
    </form>
  );
}
