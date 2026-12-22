import { Wand2 } from "lucide-react";
import { useState } from "react";
import { send, useApp } from "../store";
import type { EffectKind, EffectTemplate, Group, Line, Look, StepPlace } from "../types";
import { usePalettes } from "./Palettes";
import { canShow, KINDS, Preview } from "./parts";
import { colourTimes, members } from "./shapes";

const still = matchMedia("(prefers-reduced-motion: reduce)");
const beatNow = () => useApp.getState().live?.beats.find((b) => b.master === 0)?.beat ?? 0;

/** Follows the beat, but only while someone looks at it. */
function Moving({ kind }: { kind: EffectKind }) {
  const [start] = useState(beatNow);
  const beat = useApp((s) => s.live?.beats.find((b) => b.master === 0)?.beat ?? 0);
  return <Preview kind={kind} beat={beat - start} />;
}

function Tile({ template, reason, onAdd }: { template: EffectTemplate; reason: string | null; onAdd: () => void }) {
  const [over, setOver] = useState(false);
  const enter = () => setOver(!still.matches);
  const leave = () => setOver(false);
  return (
    <button className="tile" disabled={reason !== null} title={reason ?? undefined} onClick={onAdd}
      onPointerEnter={enter} onPointerLeave={leave} onFocus={enter} onBlur={leave}>
      {over ? <Moving kind={template.kind} /> : <Preview kind={template.kind} />}
      <span>{template.name}</span>
    </button>
  );
}

const line: Line = { type: "linear" };
/** Simple on purpose, to build on. */
const SCRATCH: EffectTemplate[] = [
  { name: "Own curve", kind: { type: "curve", curves: [{ attribute: "dimmer", points: [{ x: 0, y: 0, line }, { x: 0.5, y: 1, line }, { x: 1, y: 0, line }] }],
    duration: { unit: "beats", value: 4 }, loop: true, blend: "replace", random: null } },
  { name: "Own random", kind: { type: "curve", curves: [{ attribute: "dimmer", points: [{ x: 0, y: 1, line }, { x: 1, y: 0, line }] }],
    duration: { unit: "beats", value: 1 }, loop: true, blend: "replace", random: { every: { unit: "beats", value: 1 }, lights: 1 } } },
  { name: "Own colors", kind: { type: "colour", colours: [[1, 0, 0], [1, 1, 1]], delay: { unit: "beats", value: 1 }, fade: { unit: "beats", value: 1 } } },
  { name: "Own path", kind: { type: "position", path: { shape: { type: "points", points: [[-0.5, -0.5], [0.5, 0], [-0.5, 0.5]] }, size: [0.25, 0.25], center: [0.5, 0.5], rotation: 0 },
    duration: { unit: "beats", value: 8 }, relative: true } },
];

/** The lights to use while none are selected. */
const lightsOf = ({ values, effects }: Look, groups: Group[]) => [...new Set([...effects.flatMap((e) => members(e, groups)), ...Object.keys(values).map(Number)])];

/** Every ready-made effect. Pressing one adds it to the step, or to the programmer without a step. */
export function Gallery({ look, step }: { look?: Look; step?: StepPlace }) {
  const project = useApp((s) => s.show?.project);
  const templates = useApp((s) => s.templates);
  const selected = useApp((s) => s.selection);
  const palettes = usePalettes();
  if (!project) return null;
  const selection = selected.length || !look ? selected : lightsOf(look, project.groups);
  const add = (kind: EffectKind) => send({
    type: "saveEffect",
    step,
    effect: { id: 0, fixtures: selection, groups: [], phase: { start: 0, spread: selection.length > 1 ? 360 : 0 }, beatMaster: null, speedMaster: null, kind },
  });
  const reasonFor = (type: EffectKind["type"]) => {
    if (!selection.length) return "Select lights first";
    return canShow(project, selection, type) ? null : `The selected lights have no ${type === "colour" ? "color mixing" : "pan and tilt"}`;
  };
  const kindOf = selected.length ? "selected " : "";
  const count = selection.length === 1 ? `the ${kindOf}light` : `the ${selection.length} ${kindOf}lights`;
  return (
    <div className="gallery">
      <p className="hint">{selection.length ? `Press an effect to start it on ${count}${selected.length ? "" : " of this step"}. You can change everything about it afterwards.` : "Select lights on the stage first, then choose an effect for them."}</p>
      <section>
        <h3><Wand2 size={15} />Make your own<span className="hint">Starts simple, for you to build on</span></h3>
        <div className="tiles">
          {SCRATCH.map((t) => <div key={t.name} className={t.kind.type}><Tile template={t} reason={reasonFor(t.kind.type)} onAdd={() => add(t.kind)} /></div>)}
        </div>
      </section>
      {(Object.keys(KINDS) as EffectKind["type"][]).map((type) => {
        const { title, icon: Icon, about } = KINDS[type];
        const reason = reasonFor(type);
        return (
          <section key={type} className={type}>
            <h3><Icon size={15} />{title}<span className="hint">{selection.length && reason ? reason : about}</span></h3>
            <div className="tiles">
              {templates.filter((t) => t.kind.type === type).map((t) => <Tile key={t.name} template={{ ...t, name: t.name.replace("Colour", "Color") }} reason={reason} onAdd={() => add(t.kind)} />)}
              {type === "colour" && palettes.map(({ id, name, colours }) => {
                const kind: EffectKind = { type, colours, ...colourTimes({ unit: "beats", value: 8 }, colours.length, 0) };
                return <Tile key={id} template={{ name, kind }} reason={reason} onAdd={() => add(kind)} />;
              })}
            </div>
          </section>
        );
      })}
    </div>
  );
}
