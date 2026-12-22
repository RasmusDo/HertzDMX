import { Wand2 } from "lucide-react";
import { useState } from "react";
import { send, useApp } from "../store";
import type { EffectKind, EffectTemplate, Line } from "../types";
import { usePalettes } from "./Palettes";
import { canShow, KINDS, Preview } from "./parts";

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

/** Every ready-made effect. Pressing one starts it on the selected lights. */
export function Gallery() {
  const project = useApp((s) => s.show?.project);
  const templates = useApp((s) => s.templates);
  const selection = useApp((s) => s.selection);
  const palettes = usePalettes();
  if (!project) return null;
  const add = (kind: EffectKind) => send({
    type: "saveEffect",
    effect: { id: 0, fixtures: selection, groups: [], phase: { start: 0, spread: selection.length > 1 ? 360 : 0 }, beatMaster: null, speedMaster: null, kind },
  });
  const reasonFor = (type: EffectKind["type"]) => {
    if (!selection.length) return "Select lights first";
    return canShow(project, selection, type) ? null : `The selected lights have no ${type === "colour" ? "color mixing" : "pan and tilt"}`;
  };
  const count = selection.length === 1 ? "the selected light" : `the ${selection.length} selected lights`;
  return (
    <div className="gallery">
      <p className="hint">{selection.length ? `Press an effect to start it on ${count}. You can change everything about it afterwards.` : "Select lights on the stage first, then choose an effect for them."}</p>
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
                const kind: EffectKind = { type, colours, delay: { unit: "beats", value: 0 }, fade: { unit: "beats", value: 1 } };
                return <Tile key={id} template={{ name, kind }} reason={reason} onAdd={() => add(kind)} />;
              })}
            </div>
          </section>
        );
      })}
    </div>
  );
}
