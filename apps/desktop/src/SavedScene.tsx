import { Check } from "lucide-react";
import { contentsOf, list, nameLights } from "./contents";
import { TextField } from "./fields";
import { settingsOf } from "./SceneSteps";
import { send, useApp } from "./store";
import { openTab } from "./workspace";

/** Tells what a new scene controls and where it is, right after it was saved. */
export function SavedScene() {
  const show = useApp((s) => s.show);
  const scene = useApp((s) => s.show?.project.scenes.find((x) => x.id === s.savedScene));
  if (!show || !scene) return null;
  const { lights, categories } = contentsOf(show.project, scene.steps.map((s) => s.look));
  const close = () => useApp.setState({ savedScene: null });
  return (
    <div className="saved-scene" role="status">
      <Check size={16} /><strong>Scene saved</strong>
      <label>Name <TextField label="Name of the saved scene" value={scene.name} onChange={(name) => send({ type: "setSceneSettings", scene: scene.id, settings: { ...settingsOf(scene), name } })} /></label>
      <span>{nameLights(show.project, lights)}{categories.length > 0 && `: ${list(categories)}`}</span>
      <span className="space" />
      <button onClick={() => { close(); openTab("touch"); }}>Show on Touch</button>
      <button onClick={close}>OK</button>
    </div>
  );
}
