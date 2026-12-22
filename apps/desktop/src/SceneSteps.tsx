import { ArrowDown, ArrowUp, Copy, Pause, Play, Plus, SkipForward, Square, Trash2 } from "lucide-react";
import { Fragment } from "react";
import { openContextMenu } from "./ContextMenu";
import { functionsOf, Preview, titleOf } from "./effects/parts";
import { members } from "./effects/shapes";
import { FolderField, TextField, TimeField } from "./fields";
import { MasterChoice } from "./Masters";
import { NewScene } from "./NewScene";
import { isProgrammerEmpty, send, useApp } from "./store";
import type { Look, Scene, SceneSettings, StepPlace, StepTiming } from "./types";
import { showPanel } from "./workspace";

export const settingsOf = ({ name, loop, fadeOut, beatMaster, speedMaster, restartEffects, folder, colours }: Scene): SceneSettings =>
  ({ name, loop, fadeOut, beatMaster, speedMaster, restartEffects, folder, colours });

/** Whether a palette leaves the scene alone. */
export const keepsColours = ({ colours }: Scene) => colours?.length === 0;

/** The effects that play during a step. Pressing one opens it in the Effects panel. */
function StepEffects({ place, look, active }: { place: StepPlace; look: Look; active: boolean }) {
  const project = useApp((s) => s.show?.project);
  if (!project) return null;
  const open = (effect: number | null) => { useApp.setState({ editing: { place, effect } }); showPanel("effects"); };
  return (
    <tr className={active ? "step-effects now" : "step-effects"}>
      <td />
      <td colSpan={4}>
        <div>
          {look.effects.map((effect) => {
            const remove = () => send({ type: "deleteEffect", effect: effect.id, step: place });
            return (
              <button key={effect.id} className={effect.kind.type} onClick={() => open(effect.id)} onKeyDown={(e) => { if (e.key === "Delete") remove(); }}
                onContextMenu={(e) => openContextMenu(e, [
                  { label: "Edit", run: () => open(effect.id) },
                  { label: "Duplicate", run: () => send({ type: "saveEffect", effect: { ...effect, id: 0 }, step: place }) },
                  null,
                  { label: "Delete", shortcut: "Del", danger: true, run: remove },
                ])}>
                <Preview kind={effect.kind} /><span>{titleOf(effect.kind, functionsOf(project, members(effect, project.groups)))}</span>
              </button>
            );
          })}
          <button title="Adds an effect to this step" onClick={() => open(null)}><Plus size={12} /> <span>Effect</span></button>
        </div>
      </td>
    </tr>
  );
}

export function SceneSteps() {
  const show = useApp((s) => s.show);
  const scene = useApp((s) => s.show?.project.scenes.find((o) => o.id === s.scene));
  const run = useApp((s) => s.live?.scenes.find((r) => r.scene === s.scene));
  if (!show) return null;
  if (!scene) {
    return (
      <div className="panel">
        <div className="bar"><NewScene /></div>
        <p className="hint">Set some lights or add an effect, then press Scene to store them as the first step. To see the steps of another scene, choose it under Scene buttons or Scene list.</p>
      </div>
    );
  }

  const id = scene.id;
  const empty = isProgrammerEmpty(show);
  const load = (step: number) => {
    // The Effects panel then shows what was loaded.
    useApp.setState({ editing: null });
    send({ type: "loadStep", scene: id, step });
  };
  const change = (part: Partial<SceneSettings>) => send({ type: "setSceneSettings", scene: id, settings: { ...settingsOf(scene), ...part } });
  return (
    <div className="panel scene">
      <div className="bar">
        <div className="joined">
          <button onClick={() => send({ type: "go", scene: id })}><Play size={12} /> Go</button>
          <button disabled={!run} onClick={() => send({ type: "next", scene: id })}><SkipForward size={12} /> Next</button>
          <button disabled={!run} aria-pressed={run?.paused ?? false} onClick={() => send({ type: "pause", scene: id })}><Pause size={12} /> Pause</button>
          <button disabled={!run} onClick={() => send({ type: "stop", scene: id })}><Square size={12} /> Stop</button>
        </div>
        <button className="primary" disabled={empty} title="Stores the programmer as a new step" onClick={() => send({ type: "addStep", scene: id })}>
          <Plus size={12} /> Add step
        </button>
        <span className="space" />
        <NewScene />
      </div>
      <div className="bar">
        <TextField label="Scene name" value={scene.name} onChange={(name) => change({ name })} />
        <FolderField value={scene.folder} folders={show.project.scenes.map((s) => s.folder)} onChange={(folder) => change({ folder })} />
        <label className="check"><input type="checkbox" checked={scene.loop} onChange={(e) => change({ loop: e.target.checked })} />Loop</label>
        <span className="hint">Fade out</span>
        <TimeField label="Fade out" value={scene.fadeOut} onChange={(fadeOut) => change({ fadeOut })} />
        <MasterChoice type="beat" value={scene.beatMaster} onChange={(beatMaster) => change({ beatMaster })} />
        <MasterChoice type="speed" value={scene.speedMaster} onChange={(speedMaster) => change({ speedMaster })} />
        <label className="check" title="Shows the scene in the colors of the palette that is on. Without it, the scene always keeps its own colors.">
          <input type="checkbox" checked={!keepsColours(scene)} onChange={() => change({ colours: keepsColours(scene) ? null : [] })} />Follows palettes
        </label>
      </div>
      <table>
        <thead><tr><th>#</th><th>Name</th><th>Fade</th><th>Wait</th><th /></tr></thead>
        <tbody>
          {scene.steps.map((step, i) => {
            const timing: StepTiming = { name: step.name, fade: step.fade, wait: step.wait };
            const time = (part: Partial<StepTiming>) => send({ type: "setStepTiming", scene: id, step: step.id, timing: { ...timing, ...part } });
            const active = run?.step === step.id;
            return (
              <Fragment key={step.id}>
                <tr className={active ? "active" : ""} onContextMenu={(e) => openContextMenu(e, [
                  { label: "Start from here", run: () => send({ type: "go", scene: id, step: step.id }) },
                  { label: "Play next", disabled: !run, run: () => send({ type: "setNextStep", scene: id, step: step.id }) },
                  null,
                  { label: "Edit in the programmer", run: () => load(step.id) },
                  { label: "Replace with the programmer", disabled: empty, run: () => send({ type: "storeStep", scene: id, step: step.id, merge: false }) },
                  { label: "Add the programmer to it", disabled: empty, run: () => send({ type: "storeStep", scene: id, step: step.id, merge: true }) },
                  null,
                  { label: "Duplicate", run: () => send({ type: "duplicateStep", scene: id, step: step.id }) },
                  { label: "Move up", disabled: i === 0, run: () => send({ type: "moveStep", scene: id, step: step.id, to: i - 1 }) },
                  { label: "Move down", disabled: i === scene.steps.length - 1, run: () => send({ type: "moveStep", scene: id, step: step.id, to: i + 1 }) },
                  { label: "Delete", danger: true, run: () => send({ type: "deleteStep", scene: id, step: step.id }) },
                ])} style={{ "--level": `${active ? run.progress * 100 : 0}%` } as React.CSSProperties}>
                  <td><button title="Start from this step" onClick={() => send({ type: "go", scene: id, step: step.id })}>{i + 1}</button></td>
                  <td><TextField label="Step name" value={step.name || `Step ${i + 1}`} onChange={(name) => time({ name })} /></td>
                  <td><TimeField label="Fade" value={step.fade} onChange={(fade) => time({ fade })} /></td>
                  <td>
                    {step.wait.unit !== "user" && <TimeField label="Wait" value={step.wait} onChange={(wait) => time({ wait })} />}
                    <label className="check" title="Holds this step until you press Next">
                      <input type="checkbox" checked={step.wait.unit === "user"}
                        onChange={(e) => time({ wait: e.target.checked ? { unit: "user" } : { unit: "ms", value: 1000 } })} />Until Next
                    </label>
                  </td>
                  <td>
                    <div className="joined">
                      <button disabled={!run} aria-pressed={!!run && run.nextStep === step.id} title="Plays this step after the current one"
                        onClick={() => send({ type: "setNextStep", scene: id, step: step.id })}>Next</button>
                      <button title="Loads this step into the programmer to change it" onClick={() => load(step.id)}>Edit</button>
                      <button disabled={empty} title="Replaces this step with the programmer" onClick={() => send({ type: "storeStep", scene: id, step: step.id, merge: false })}>Store</button>
                    </div>
                    <div className="joined">
                      <button aria-label="Move up" disabled={i === 0} onClick={() => send({ type: "moveStep", scene: id, step: step.id, to: i - 1 })}><ArrowUp size={12} /></button>
                      <button aria-label="Move down" disabled={i === scene.steps.length - 1} onClick={() => send({ type: "moveStep", scene: id, step: step.id, to: i + 1 })}><ArrowDown size={12} /></button>
                      <button aria-label="Duplicate step" title="Duplicate" onClick={() => send({ type: "duplicateStep", scene: id, step: step.id })}><Copy size={12} /></button>
                      <button aria-label="Delete step" title="Delete" onClick={() => send({ type: "deleteStep", scene: id, step: step.id })}><Trash2 size={12} /></button>
                    </div>
                  </td>
                </tr>
                <StepEffects place={{ scene: id, step: step.id }} look={step.look} active={active} />
              </Fragment>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
