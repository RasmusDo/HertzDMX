import { ChevronDown, ChevronUp } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
import { NumberField, TimeField } from "../fields";
import { MasterChoice } from "../Masters";
import { newGesture } from "../store";
import type { Attribute, Effect, EffectKind, Path } from "../types";
import { CurveEditor } from "./CurveEditor";
import { Lights } from "./Lights";
import { Choice } from "./parts";
import { PathEditor } from "./PathEditor";
import { between, colourRound, textOf } from "./shapes";
import { type Change, CURVES, withLength } from "./tracks";

type CurveKind = Extract<EffectKind, { type: "curve" }>;
type PositionKind = Extract<EffectKind, { type: "position" }>;

const SHAPES: [keyof typeof CURVES, string, string][] = [
  ["wave", "Wave", "Up and down softly"], ["pulse", "Pulse", "On at once, then dies away"], ["onOff", "On and off", "Jumps on and off"], ["rise", "Rise", "Rises, then jumps back"], ["fall", "Fall", "Falls, then jumps back"], ["full", "Full on", "Stays at one height"],
];
const LINE = (from: [number, number], to: [number, number]): Path["shape"] => ({ type: "points", points: [from, to] });
const PATHS: [string, string, Path["shape"]][] = [
  ["circle", "Circle", { type: "circle" }], ["side", "Side to side", LINE([-0.5, 0], [0.5, 0])], ["up", "Up and down", LINE([0, -0.5], [0, 0.5])], ["eight", "Eight", { type: "eight" }],
  ["square", "Square", { type: "square" }],
];
const same = (a: unknown, b: unknown) => textOf(a) === textOf(b);

/** Shows more only when asked, and remembers it while the app runs. */
const shown = new Set<string>();
export function More({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  const [open, setOpen] = useState(shown.has(id));
  const flip = () => {
    if (open) shown.delete(id);
    else shown.add(id);
    setOpen(!open);
  };
  return (
    <div className="more">
      <button aria-expanded={open} onClick={flip}>{label}{open ? <ChevronUp /> : <ChevronDown />}</button>
      {open && children}
    </div>
  );
}

/** The curve of a dimmer or another function: ready-made shapes, its heights, and the drawing. */
export function CurveSettings({ effect, kind, lights, functions, onChange }: {
  effect: Effect; kind: CurveKind; lights: number; functions: Map<Attribute, string>; onChange: (part: Partial<CurveKind>, gesture?: number) => void;
}) {
  const heights = kind.curves.flatMap((c) => c.points.map((p) => p.y));
  const [low, high] = [Math.min(...heights), Math.max(...heights)];
  const fit = (from: number, to: number) => onChange({ curves: kind.curves.map((c) => ({ ...c, points: between(c.points, from / 100, to / 100) })) });
  const flat = low === high;
  /** A curve that stays at one height starts from dark when it gets another shape. */
  const floor = flat ? 0 : low;
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  const shape = SHAPES.find(([id]) => kind.curves.every((c) => same(c.points, between(CURVES[id], low, high))))?.[0] ?? null;
  const { random } = kind;
  return (
    <div className="track-settings curve">
      <div className="bar wide">
        <Choice label="Shape" value={shape} options={SHAPES} onChange={(id) => onChange({ curves: kind.curves.map((c) => ({ ...c, points: between(CURVES[id], floor, high) })) })} />
        {flat ? <label className="pair">Level <input type="range" aria-label="Level" min={0} max={100} value={high * 100} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => { const y = e.target.valueAsNumber / 100; onChange({ curves: kind.curves.map((c) => ({ ...c, points: between(c.points, y, y) })) }, gesture.current); }} /> {Math.round(high * 100)}%</label> : <span className="pair">From <NumberField label="Lowest, in percent" value={low * 100} min={0} max={Math.max(0, high * 100 - 1)} onChange={(value) => fit(value, high * 100)} /> to
          <NumberField label="Highest, in percent" value={high * 100} min={Math.min(100, low * 100 + 1)} max={100} onChange={(value) => fit(low * 100, value)} /> %</span>}
      </div>
      {random && (
        <div className="bar wide">
          <span className="pair" title="How many lights start together">Lights at once
            <NumberField label="Lights at once" value={random.lights} min={1} max={Math.max(1, lights)} onChange={(count) => onChange({ random: { ...random, lights: Math.round(count) } })} /> of {lights}</span>
        </div>
      )}
      <More id="curve" label="Draw the curve yourself">
        <CurveEditor effect={effect} kind={kind} lights={lights} functions={functions} onChange={onChange} />
      </More>
    </div>
  );
}

/** The path of the lights: ready-made shapes, its size, and the drawing. */
export function PathSettings({ effect, kind, lights, onChange }: { effect: Effect; kind: PositionKind; lights: number; onChange: (part: Partial<PositionKind>, gesture?: number) => void }) {
  const gesture = useRef(0);
  const { path } = kind;
  const begin = () => { gesture.current = newGesture(); };
  const size = Math.round(Math.max(...path.size) * 100);
  const resize = (next: number) => {
    const factor = next / 100 / Math.max(...path.size, 0.01);
    onChange({ path: { ...path, size: path.size.map((v) => Math.min(1, Math.max(0.01, v * factor))) as [number, number] } }, gesture.current);
  };
  return (
    <div className="track-settings position">
      <div className="bar wide">
        <Choice label="Path" value={PATHS.find(([, , shape]) => same(shape, path.shape))?.[0] ?? null} options={PATHS.map(([id, label]) => [id, label, label])} onChange={(id) => onChange({ path: { ...path, shape: PATHS.find(([other]) => other === id)![2] } })} />
        <label className="pair" title="How far the lights move, as a part of what they can">Size
          <input type="range" aria-label="Size of the path" min={1} max={100} value={size} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => resize(e.target.valueAsNumber)} /> {size}%</label>
        <label className="check" title="The outer lights move the furthest, away from each other"><input type="checkbox" checked={!!kind.fan} onChange={(e) => onChange({ fan: e.target.checked || undefined })} />Fan out</label>
      </div>
      <More id="path" label="Draw the path yourself"><PathEditor effect={effect} kind={kind} lights={lights} onChange={onChange} /></More>
    </div>
  );
}

const BLENDS: [CurveKind["blend"], string, string][] = [
  ["replace", "Replace", "The curve decides the value alone"],
  ["highest", "Highest", "The higher of the curve and the value below wins"],
  ["relative", "Around", "Swings around the value below. 50% on the curve leaves it unchanged."],
];

/** What few effects need: an exact length, its own tempo, how it mixes and exactly which lights. */
export function MoreSettings({ effect, lights, bpm, onChange }: { effect: Effect; lights: number[]; bpm: number; onChange: Change }) {
  const { kind, phase } = effect;
  const random = kind.type === "curve" ? kind.random : null;
  const change = (part: Partial<CurveKind>) => onChange({ kind: { ...kind, ...part } as EffectKind });
  return (
    <More id="more" label="More settings">
      <div className="fields">
        <span>{random ? "New lights every" : "Repeats every"}</span>
        <TimeField label="Exact length" value={random ? random.every : kind.type === "colour" ? colourRound(kind, bpm) : kind.duration} onChange={(length) => onChange({ kind: withLength(kind, length, bpm) })} />
        {random && kind.type === "curve" && <><span>Each light lasts</span><TimeField label="Length for each light" value={kind.duration} onChange={(duration) => change({ duration })} /></>}
        {!random && <><span title="Lets this effect run behind another one">Starts later by</span><span className="pair"><NumberField label="Start later, in percent of a round" value={(phase.start / 360) * 100} min={-100} max={100} onChange={(start) => onChange({ phase: { ...phase, start: (start * 360) / 100 } })} />% of a round</span></>}
        {kind.type === "curve" && !random && <><span>Repeat</span><label className="check" title="Without this, the curve plays once in each loop"><input type="checkbox" checked={kind.loop} onChange={(e) => change({ loop: e.target.checked })} />Over and over</label></>}
        {kind.type === "curve" && <><span>Mixes with what is below</span><Choice label="How the curve mixes with the value below" value={kind.blend} options={BLENDS} onChange={(blend) => change({ blend })} /></>}
      </div>
      <MasterChoice type="beat" value={effect.beatMaster} onChange={(beatMaster) => onChange({ beatMaster })} />
      <MasterChoice type="speed" value={effect.speedMaster} onChange={(speedMaster) => onChange({ speedMaster })} />
      <Lights effect={effect} lights={lights} onChange={onChange} />
    </More>
  );
}
