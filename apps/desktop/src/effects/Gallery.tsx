import { Wand2 } from "lucide-react";
import { useState } from "react";
import { useApp } from "../store";
import type { EffectKind, EffectTemplate, Line } from "../types";
import { usePalettes } from "./Palettes";
import { canShow, KINDS, Preview } from "./parts";
import { colourTimes } from "./shapes";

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

/** Every ready-made effect, with a moving picture. */
export function Gallery({ lights, onAdd }: { lights: number[]; onAdd: (kind: EffectKind) => void }) {
  const project = useApp((s) => s.show?.project);
  const templates = useApp((s) => s.templates);
  const palettes = usePalettes();
  if (!project) return null;
  const reasonFor = (type: EffectKind["type"]) => {
    if (!lights.length) return "Select lights first";
    return canShow(project, lights, type) ? null : `The selected lights have no ${type === "colour" ? "color mixing" : "pan and tilt"}`;
  };
  return (
    <div className="gallery">
      <p className="hint">{lights.length ? "Press an effect to start it. You can change everything about it afterwards." : "Select lights on the stage first, then choose an effect for them."}</p>
      <section>
        <h3><Wand2 size={15} />Make your own<span className="hint">Starts simple, for you to build on</span></h3>
        <div className="tiles">
          {SCRATCH.map((t) => <div key={t.name} className={t.kind.type}><Tile template={t} reason={reasonFor(t.kind.type)} onAdd={() => onAdd(t.kind)} /></div>)}
        </div>
      </section>
      {(Object.keys(KINDS) as EffectKind["type"][]).map((type) => {
        const { title, icon: Icon, about } = KINDS[type];
        const reason = reasonFor(type);
        return (
          <section key={type} className={type}>
            <h3><Icon size={15} />{title}<span className="hint">{lights.length && reason ? reason : about}</span></h3>
            <div className="tiles">
              {templates.filter((t) => t.kind.type === type).map((t) => <Tile key={t.name} template={{ ...t, name: t.name.replace("Colour", "Color") }} reason={reason} onAdd={() => onAdd(t.kind)} />)}
              {type === "colour" && palettes.map(({ id, name, colours }) => {
                const kind: EffectKind = { type, colours, ...colourTimes({ unit: "beats", value: 8 }, colours.length, 0) };
                return <Tile key={id} template={{ name, kind }} reason={reason} onAdd={() => onAdd(kind)} />;
              })}
            </div>
          </section>
        );
      })}
    </div>
  );
}
