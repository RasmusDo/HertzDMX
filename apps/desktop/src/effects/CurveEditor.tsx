import { Magnet, Plus, Trash2 } from "lucide-react";
import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { type ContextItem, openContextMenu } from "../ContextMenu";
import { NumberField } from "../fields";
import { Menu } from "../Menu";
import { newGesture, useApp } from "../store";
import type { Attribute, Curve, Effect, EffectKind, Line } from "../types";
import { Choice, Markers, trace, useSize } from "./parts";
import { addPoint, movePoints, type Point, round, sample } from "./shapes";

type CurveKind = Extract<EffectKind, { type: "curve" }>;

const PAD = { left: 40, right: 14, top: 14, bottom: 22 };
const SNAP = { x: 1 / 16, y: 1 / 20 };
const NUDGE = 0.01;
/** Beats get their own line up to this many. */
const MOST_LINES = 16;
const EASE: Line = { type: "bezier", from: [0.42, 0], to: [0.58, 1] };

const icon = (d: string) => <svg width={22} height={14} viewBox="0 0 22 14" className="line-icon" aria-hidden><path d={d} /></svg>;
const LINES: [Line["type"], ReactNode, string][] = [
  ["linear", icon("M2 12L20 2"), "Straight line"],
  ["smooth", icon("M2 12C11 12 11 2 20 2"), "Smooth line"],
  ["bezier", icon("M2 12C3 3 8 2 20 2"), "Line with handles to bend it"],
  ["hold", icon("M2 12H20V2"), "Hold, then jump to the next point"],
];

type Drag =
  | { kind: "points"; from: Point[]; index: number; picked: number[]; startX: number; startY: number; gesture: number }
  | { kind: "handle"; index: number; end: "from" | "to"; gesture: number };

export function CurveEditor({ effect, kind, lights, functions, onChange }: {
  effect: Effect; kind: CurveKind; lights: number; functions: Map<Attribute, string>; onChange: (part: Partial<CurveKind>, gesture?: number) => void;
}) {
  const [active, setActive] = useState(0);
  const [picked, setPicked] = useState<number[]>([]);
  const [snapping, setSnapping] = useState(false);
  const { element, width, height } = useSize<SVGSVGElement>();
  const templates = useApp((s) => s.templates);
  const drag = useRef<Drag | null>(null);

  const index = Math.min(active, kind.curves.length - 1);
  const curve = kind.curves[index]!;
  const { points } = curve;
  const chosen = picked.filter((i) => i < points.length);
  const only = chosen.length === 1 ? points[chosen[0]!] : undefined;
  const save = (next: Partial<Curve>, gesture?: number) => onChange({ curves: kind.curves.map((c, i) => (i === index ? { ...c, ...next } : c)) }, gesture);

  const inner = { width: Math.max(1, width - PAD.left - PAD.right), height: Math.max(1, height - PAD.top - PAD.bottom) };
  const X = (x: number) => PAD.left + x * inner.width;
  const Y = (y: number) => PAD.top + (1 - y) * inner.height;
  const locate = (event: { clientX: number; clientY: number }) => {
    const box = element.current!.getBoundingClientRect();
    return { x: (event.clientX - box.left - PAD.left) / inner.width, y: 1 - (event.clientY - box.top - PAD.top) / inner.height };
  };
  const snap = (value: number, step: number) => (snapping ? Math.round(value / step) * step : value);

  const add = (event: { clientX: number; clientY: number }) => {
    const at = locate(event);
    const [next, where] = addPoint(points, snap(at.x, SNAP.x), snap(at.y, SNAP.y));
    save({ points: next });
    setPicked([where]);
  };
  const remove = (which: number[]) => {
    if (points.length - which.length < 2) return;
    save({ points: points.filter((_, i) => !which.includes(i)) });
    setPicked([]);
  };
  const bend = (type: Line["type"], which = chosen) => {
    const line = type === "bezier" ? EASE : { type } as Line;
    save({ points: points.map((p, i) => (which.includes(i) && p.line.type !== type ? { ...p, line } : p)) });
  };

  const grab = (event: PointerEvent, i: number) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    // Keys then go to the graph, wherever the browser would put the focus.
    event.preventDefault();
    element.current!.focus();
    element.current!.setPointerCapture(event.pointerId);
    const several = event.shiftKey || event.ctrlKey || event.metaKey;
    if (several && chosen.includes(i)) return setPicked(chosen.filter((other) => other !== i));
    const next = several ? [...chosen, i] : chosen.includes(i) ? chosen : [i];
    setPicked(next);
    const { x, y } = locate(event);
    drag.current = { kind: "points", from: points, index: i, picked: next, startX: x, startY: y, gesture: newGesture() };
  };
  const move = (event: PointerEvent) => {
    const now = drag.current;
    if (!now) return;
    const { x, y } = locate(event);
    if (now.kind === "points") {
      const start = now.from[now.index]!;
      const dx = snap(start.x + x - now.startX, SNAP.x) - start.x;
      const dy = snap(start.y + y - now.startY, SNAP.y) - start.y;
      save({ points: movePoints(now.from, now.picked, dx, dy) }, now.gesture);
      return;
    }
    const [from, to] = [points[now.index]!, points[now.index + 1]];
    if (!to || from.line.type !== "bezier") return;
    const limit = (value: number) => Math.min(1, Math.max(0, value));
    const old = from.line[now.end];
    const place: [number, number] = [
      to.x === from.x ? old[0] : round(limit((x - from.x) / (to.x - from.x))),
      // Between two points at the same height, a handle has no effect on the height.
      to.y === from.y ? old[1] : round((limit(y) - from.y) / (to.y - from.y)),
    ];
    const line = { ...from.line, [now.end]: place };
    save({ points: points.map((p, i) => (i === now.index ? { ...p, line } : p)) }, now.gesture);
  };
  const release = () => { drag.current = null; };

  const onKey = (event: KeyboardEvent) => {
    if (!chosen.length) return;
    const by = NUDGE * (event.shiftKey ? 10 : 1);
    const steps: Record<string, [number, number]> = { ArrowLeft: [-by, 0], ArrowRight: [by, 0], ArrowUp: [0, by], ArrowDown: [0, -by] };
    const step = steps[event.key];
    if (step) save({ points: movePoints(points, chosen, ...step) });
    else if (event.key === "Delete" || event.key === "Backspace") remove(chosen);
    else return;
    event.preventDefault();
  };
  const menuFor = (event: React.MouseEvent, i: number | null): ContextItem[] => {
    if (i === null) return [{ label: "Add a point here", run: () => add(event) }, { label: "Select all points", run: () => setPicked(points.map((_, at) => at)) }];
    const which = chosen.includes(i) ? chosen : [i];
    setPicked(which);
    return [
      ...LINES.map(([type, , label]) => ({ label, run: () => bend(type, which) })),
      null,
      { label: "Delete", shortcut: "Del", danger: true, disabled: points.length - which.length < 2, run: () => remove(which) },
    ];
  };

  const inBeats = kind.duration.unit === "beats";
  const length = inBeats ? kind.duration.value : kind.duration.value / 1000;
  const parts = inBeats && Number.isInteger(length) && length >= 2 && length <= MOST_LINES ? length : 4;
  const free = [...functions].filter(([attribute]) => !kind.curves.some((c) => c.attribute === attribute));
  const outline = (c: Curve) => trace((x) => [X(x), Y(sample(c.points, x))], Math.max(64, Math.round(inner.width / 2)));
  const line = width ? outline(curve) : "";

  return (
    <div className="curve-editor">
      <div className="bar">
        {kind.curves.map((c, i) => (i === index ? (
          <select key={i} className="function" aria-label="Function" title="What this curve moves" value={c.attribute} onChange={(e) => save({ attribute: e.target.value as Attribute })}>
            {[[c.attribute, functions.get(c.attribute) ?? c.attribute] as const, ...free].map(([attribute, label]) => <option key={attribute} value={attribute}>{label}</option>)}
          </select>
        ) : (
          <button key={i} onClick={() => { setActive(i); setPicked([]); }}>{functions.get(c.attribute) ?? c.attribute}</button>
        )))}
        {free[0] && (
          <button aria-label="Add another function" title="Move another function with its own curve" onClick={() => {
            onChange({ curves: [...kind.curves, { attribute: free[0]![0], points }] });
            setActive(kind.curves.length);
            setPicked([]);
          }}><Plus size={14} /></button>
        )}
        {kind.curves.length > 1 && (
          <button aria-label="Delete this function" title="Stop moving this function" onClick={() => onChange({ curves: kind.curves.filter((_, i) => i !== index) })}><Trash2 size={14} /></button>
        )}
        <span className="space" />
        <button aria-pressed={snapping} aria-label="Snap to the grid" title="Points snap to the grid while you drag them" onClick={() => setSnapping(!snapping)}><Magnet size={14} /></button>
        <Menu label="Shape" title="Replaces the curve with a ready-made one" items={templates.flatMap(({ name, kind: shape }) => (shape.type === "curve" ? [{
          label: name, run: () => { save({ points: shape.curves[0]!.points }); setPicked([]); },
        }] : []))} />
      </div>
      <svg ref={element} className="graph" tabIndex={-1} onKeyDown={onKey} onPointerMove={move} onPointerUp={release} onPointerCancel={release}
        onPointerDown={(e) => { if (e.button === 0) setPicked([]); }} onDoubleClick={add} onContextMenu={(e) => openContextMenu(e, menuFor(e, null))}>
        {[0, 0.25, 0.5, 0.75, 1].map((y) => (
          <g key={y}><path className="grid" d={`M${PAD.left} ${Y(y)}H${PAD.left + inner.width}`} />{y % 0.5 === 0 && <text className="scale" x={PAD.left - 6} y={Y(y)} textAnchor="end" dy="0.35em">{y * 100}%</text>}</g>
        ))}
        {Array.from({ length: parts + 1 }, (_, i) => (
          <g key={i}><path className="grid" d={`M${X(i / parts)} ${PAD.top}V${PAD.top + inner.height}`} />
            <text className="scale" x={X(i / parts)} y={height - 6} textAnchor="middle">{Math.round((i / parts) * length * 100) / 100}</text></g>
        ))}
        {width > 0 && kind.curves.map((c, i) => i !== index && <path key={i} className="other" d={outline(c)} />)}
        <path className="fill" d={line && `${line}V${Y(0)}H${X(0)}Z`} />
        <path className="line" d={line} />
        {only?.line.type === "bezier" && points[chosen[0]! + 1] && (["from", "to"] as const).map((end) => {
          const to = points[chosen[0]! + 1]!;
          const [x, y] = (only.line as Extract<Line, { type: "bezier" }>)[end];
          const [hx, hy] = [X(only.x + x * (to.x - only.x)), Y(only.y + y * (to.y - only.y))];
          const anchor = end === "from" ? only : to;
          return (
            <g key={end} className="handle">
              <path d={`M${X(anchor.x)} ${Y(anchor.y)}L${hx} ${hy}`} />
              <circle cx={hx} cy={hy} r={5} onPointerDown={(e) => {
                e.stopPropagation();
                element.current!.setPointerCapture(e.pointerId);
                drag.current = { kind: "handle", index: chosen[0]!, end, gesture: newGesture() };
              }} />
            </g>
          );
        })}
        <g className="lamps">{width > 0 && <Markers effect={effect} lights={lights} at={(x) => [X(x), Y(sample(points, x))]} />}</g>
        {width > 0 && points.map((p, i) => (
          <rect key={i} className={chosen.includes(i) ? "point picked" : "point"} x={X(p.x) - 5} y={Y(p.y) - 5} width={10} height={10} rx={2} tabIndex={0} role="button"
            aria-label={`Point ${i + 1} of ${points.length}, ${Math.round(p.y * 100)}% at ${Math.round(p.x * 100)}% of the round`}
            onFocus={() => { if (!drag.current && !chosen.includes(i)) setPicked([i]); }} onPointerDown={(e) => grab(e, i)}
            onDoubleClick={(e) => e.stopPropagation()} onContextMenu={(e) => openContextMenu(e, menuFor(e, i))} />
        ))}
      </svg>
      <div className="bar">
        {chosen.length ? (
          <>
            <Choice label="Line after this point" value={new Set(chosen.map((i) => points[i]!.line.type)).size === 1 ? points[chosen[0]!]!.line.type : null} options={LINES} onChange={(type) => bend(type)} />
            {only && (
              <>
                <span className="hint">{inBeats ? "Beat" : "Time"}</span>
                <NumberField label={inBeats ? "Beat" : "Seconds"} value={only.x * length} min={0} max={length || 0}
                  onChange={(at) => save({ points: movePoints(points, chosen, (length ? at / length : 0) - only.x, 0) })} />
                <NumberField label="Value in percent" value={only.y * 100} min={0} max={100} onChange={(y) => save({ points: movePoints(points, chosen, 0, y / 100 - only.y) })} />
                <span className="hint">%</span>
              </>
            )}
            <button aria-label="Delete point" title="Delete point" disabled={points.length - chosen.length < 2} onClick={() => remove(chosen)}><Trash2 size={14} /></button>
          </>
        ) : <span className="hint">Double-click adds a point.</span>}
      </div>
    </div>
  );
}
