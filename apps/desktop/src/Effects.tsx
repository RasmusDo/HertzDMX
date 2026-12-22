import { ChevronDown, ChevronRight, Copy, Play, Plus, RotateCcw, Trash2, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { type ContextItem, openContextMenu } from "./ContextMenu";
import { ColourEditor } from "./effects/ColourEditor";
import { CurveEditor } from "./effects/CurveEditor";
import { useDraft } from "./effects/draft";
import { Gallery } from "./effects/Gallery";
import { Lights } from "./effects/Lights";
import { functionsOf, Preview, titleOf } from "./effects/parts";
import { PathEditor } from "./effects/PathEditor";
import { Settings } from "./effects/Settings";
import { members } from "./effects/shapes";
import "./effects/effects.css";
import { isProgrammerEmpty, select, send, stepAt, useApp } from "./store";
import type { Effect, EffectKind, Snapshot, StepPlace } from "./types";
import { showPanel } from "./workspace";

const NONE: Effect[] = [];
const remove = (effect: Effect, step?: StepPlace) => send({ type: "deleteEffect", effect: effect.id, step });
const duplicate = (effect: Effect, step?: StepPlace) => send({ type: "saveEffect", effect: { ...effect, id: 0 }, step });
const restart = (effect: Effect) => send({ type: "restartEffect", effect: effect.id });

/** Which effect is open. A new one opens by itself, and null shows the gallery. */
function useOpen(effects: Effect[]) {
  const editing = useApp((s) => s.editing);
  const [open, setOpen] = useState<number | null>(editing ? editing.effect : effects[0]?.id ?? null);
  // Another effect of the same step was chosen in the scene.
  useEffect(() => { if (editing) setOpen(editing.effect); }, [editing]);
  const known = useRef(effects.map((e) => e.id));
  useEffect(() => {
    const ids = effects.map((e) => e.id);
    const added = ids.filter((id) => !known.current.includes(id));
    // Several at once come from a scene step or from undo.
    if (added.length) setOpen(added.length === 1 ? added[0]! : ids[0]!);
    else setOpen((old) => (old === null || ids.includes(old) ? old : ids.at(-1) ?? null));
    known.current = ids;
  }, [effects]);
  return [effects.find((e) => e.id === open) ?? null, setOpen] as const;
}

function Editor({ effect: saved, project, step }: { effect: Effect; project: Snapshot["project"]; step?: StepPlace }) {
  const [effect, change] = useDraft(saved, step);
  const [choosing, setChoosing] = useState(false);
  const { kind } = effect;
  const lights = members(effect, project.groups).filter((id) => project.fixtures.some((f) => f.id === id));
  const edit = (part: Partial<EffectKind>, gesture?: number) => change({ kind: { ...kind, ...part } as EffectKind }, gesture);
  const shared = { effect, lights: lights.length, onChange: edit };
  return (
    <div className={`editor ${kind.type}`}>
      <div className="bar">
        <button aria-expanded={choosing} className={lights.length ? undefined : "empty"} title="Choose the lights and their order" onClick={() => setChoosing(!choosing)}>
          {choosing ? <ChevronDown size={14} /> : <ChevronRight size={14} />}{lights.length ? `${lights.length} ${lights.length === 1 ? "light" : "lights"}` : "No lights"}
        </button>
        <span className="space" />
        {!step && <button title="Plays the effect from its start" onClick={() => restart(effect)}><RotateCcw size={14} /> Restart</button>}
        <button title="Adds a copy of this effect" onClick={() => duplicate(effect, step)}><Copy size={14} /> Duplicate</button>
        <button title="Deletes this effect" onClick={() => remove(effect, step)}><Trash2 size={14} /> Delete</button>
      </div>
      {choosing && <Lights effect={effect} lights={lights} onChange={change} />}
      <div className="columns">
        {kind.type === "colour" && <ColourEditor kind={kind} {...shared} />}
        {kind.type === "curve" && <CurveEditor kind={kind} functions={functionsOf(project, lights)} {...shared} />}
        {kind.type === "position" && <PathEditor kind={kind} {...shared} />}
        <Settings effect={effect} lights={lights.length} onChange={change} />
      </div>
    </div>
  );
}

export function Effects() {
  const place = useApp((s) => s.editing?.place);
  return <Panel key={place ? `${place.scene}/${place.step}` : "programmer"} step={place} />;
}

/** Says that the effects belong to a step, and leads back to the scene. */
function StepBar({ project, step }: { project: Snapshot["project"]; step: StepPlace }) {
  const covered = useApp((s) => !!s.show && !isProgrammerEmpty(s.show));
  const scene = project.scenes.find((s) => s.id === step.scene);
  if (!scene) return null;
  const at = scene.steps.findIndex((s) => s.id === step.step);
  return (
    <div className="step-bar">
      <b>{scene.name}, {scene.steps[at]?.name || `step ${at + 1}`}</b>
      <span className="hint">{covered ? "The programmer covers the scene. Press Clear to see the step." : "Changes are kept in the step at once."}</span>
      <span className="space" />
      <button title="Starts the scene from this step" onClick={() => send({ type: "go", ...step })}><Play size={12} /> Play</button>
      <button className="primary" title="Back to the programmer and the scene" onClick={() => { useApp.setState({ editing: null, scene: scene.id }); showPanel("scene"); }}>Done</button>
    </div>
  );
}

function Panel({ step }: { step?: StepPlace }) {
  const project = useApp((s) => s.show?.project);
  const look = useApp((s) => (s.show && step ? stepAt(s.show, step)?.look : undefined));
  const programmer = useApp((s) => s.show?.programmerEffects ?? NONE);
  const effects = step ? look?.effects ?? NONE : programmer;
  const [open, setOpen] = useOpen(effects);
  if (!project) return null;
  const menu = (effect: Effect): ContextItem[] => [
    ...(step ? [] : [{ label: "Restart", run: () => restart(effect) }]),
    { label: "Duplicate", run: () => duplicate(effect, step) },
    { label: "Select its lights", run: () => select(members(effect, project.groups)) },
    null,
    { label: "Delete", shortcut: "Del", danger: true, run: () => remove(effect, step) },
  ];
  // Without this, Delete would also delete the lights that are selected on the stage. The tabIndex keeps
  // the focus in this panel after a click between its controls.
  const onKeyDown = (event: KeyboardEvent) => { if (event.key === "Delete") event.stopPropagation(); };
  return (
    <div className="effects" tabIndex={-1} onKeyDown={onKeyDown}>
      {step && <StepBar project={project} step={step} />}
      {effects.length > 0 && (
        <div className="effect-tabs" role="group" aria-label={step ? "Effects in the step" : "Effects in the programmer"}>
          {effects.map((effect, i) => (
            <div key={effect.id} className={`${effect.kind.type} ${open === effect ? "open" : ""}`} tabIndex={-1} onKeyDown={(e) => { if (e.key === "Delete") remove(effect, step); }}
              onContextMenu={(e) => openContextMenu(e, menu(effect))}>
              <button aria-pressed={open === effect} onClick={() => setOpen(effect.id)}>
                <Preview kind={effect.kind} /><span>{i + 1}. {titleOf(effect.kind, functionsOf(project, effect.fixtures))}</span>
              </button>
              <button className="close" aria-label={`Delete effect ${i + 1}`} title="Delete" onClick={() => remove(effect, step)}><X size={13} /></button>
            </div>
          ))}
          <button className="add-effect" aria-pressed={!open} onClick={() => setOpen(null)}><Plus size={14} /> Add</button>
        </div>
      )}
      {open ? <Editor key={open.id} effect={open} project={project} step={step} /> : <Gallery look={look} step={step} />}
    </div>
  );
}
