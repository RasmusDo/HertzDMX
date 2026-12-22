import { Circle, Infinity as Eight, Minus, PenTool, Square } from "lucide-react";
import { type KeyboardEvent, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { openContextMenu } from "../ContextMenu";
import { NumberField } from "../fields";
import { newGesture } from "../store";
import type { Effect, EffectKind, Path } from "../types";
import { Choice, Markers, trace, useSize } from "./parts";
import { pathAt, place, pointsOf, round, unplace } from "./shapes";

type Position = Extract<EffectKind, { type: "position" }>;
type Shape = "circle" | "eight" | "square" | "line" | "points";

const SHAPES: [Shape, ReactNode, string][] = [
  ["circle", <Circle key="i" size={16} />, "Circle"], ["eight", <Eight key="i" size={16} />, "Eight"], ["square", <Square key="i" size={16} />, "Square"],
  ["line", <Minus key="i" size={16} />, "Line"], ["points", <PenTool key="i" size={16} />, "Your own path, point by point"],
];
const LINE: Path["shape"] = { type: "points", points: [[-0.5, 0], [0.5, 0]] };
const NUDGE = 0.01;
const TURN_SNAP = 15;
/** Parts of the pan and tilt range that the drawing can show, for a path that has no place of its own. */
const VIEWS = [0.25, 0.5, 1];
/** Room around the path for its corners and handles. */
const ROOM = 1.4;
/** How far the handle that turns the path sits outside it, in pixels. */
const TURN_GAP = 22;

type Drag = { kind: "center" | "size" | "turn"; gesture: number } | { kind: "point"; index: number; gesture: number };

const limit = (value: number, low = 0, high = 1) => Math.min(high, Math.max(low, value));

export function PathEditor({ effect, kind, lights, onChange }: {
  effect: Effect; kind: Position; lights: number; onChange: (part: Partial<Position>, gesture?: number) => void;
}) {
  const { element, width } = useSize<SVGSVGElement>();
  const [picked, setPicked] = useState<number | null>(null);
  const drag = useRef<Drag | null>(null);
  // Stays the same while dragging, so that the path does not shrink away from the pointer.
  const [held, setHeld] = useState<number | null>(null);
  const { path, relative } = kind;
  const center = relative ? [0.5, 0.5] as const : path.center;
  const points = path.shape.type === "points" ? path.shape.points : null;
  const save = (part: Partial<Path>, gesture?: number) => onChange({ path: { ...path, ...part } }, gesture);
  const setPoints = (next: [number, number][], gesture?: number) => save({ shape: { type: "points", points: next } }, gesture);
  const needed = relative ? Math.max(...path.size) * ROOM : 1;
  const view = held ?? VIEWS.find((part) => part >= needed) ?? 1;
  const middle: [number, number] = [((center[0] - 0.5) / view + 0.5) * width, ((center[1] - 0.5) / view + 0.5) * width];
  const screen = ([x, y]: readonly [number, number]): [number, number] => [middle[0] + (x / view) * width, middle[1] + (y / view) * width];

  /** Distance from the middle of the path, as a part of the whole range. */
  const locate = (event: { clientX: number; clientY: number }): [number, number] => {
    const box = element.current!.getBoundingClientRect();
    return [((event.clientX - box.left - middle[0]) / box.width) * view, ((event.clientY - box.top - middle[1]) / box.height) * view];
  };
  const grab = (event: PointerEvent, next: Drag) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    // Keys then go to the drawing, wherever the browser would put the focus.
    event.preventDefault();
    element.current!.focus();
    element.current!.setPointerCapture(event.pointerId);
    drag.current = next;
    setHeld(view);
    setPicked(next.kind === "point" ? next.index : null);
  };
  const move = (event: PointerEvent) => {
    const now = drag.current;
    if (!now) return;
    const [x, y] = locate(event);
    if (now.kind === "center") save({ center: [round(limit(center[0] + x)), round(limit(center[1] + y))] }, now.gesture);
    if (now.kind === "point" && points) setPoints(points.map((p, i) => (i === now.index ? unplace(path, [x, y]) : p)), now.gesture);
    if (now.kind === "turn") {
      const angle = (Math.atan2(y, x) * 180) / Math.PI + 90;
      const degrees = event.shiftKey ? angle : Math.round(angle / TURN_SNAP) * TURN_SNAP;
      save({ rotation: Math.round((degrees + 360) % 360) }, now.gesture);
    }
    if (now.kind === "size") {
      const [across, down] = place({ ...path, size: [1, 1], rotation: -path.rotation }, [x, y]);
      const [w, h] = [limit(Math.abs(across) * 2, 0.01), limit(Math.abs(down) * 2, 0.01)].map((v) => Math.round(v * 100) / 100) as [number, number];
      save({ size: event.shiftKey ? [Math.max(w, h), Math.max(w, h)] : [w, h] }, now.gesture);
    }
  };
  const release = () => { drag.current = null; setHeld(null); };

  const add = (event: { clientX: number; clientY: number }) => {
    if (!points) return;
    const at = unplace(path, locate(event));
    // Between the two neighbors where the detour is shortest.
    const far = (a: [number, number], b: [number, number]) => Math.hypot(a[0] - b[0], a[1] - b[1]);
    const detours = points.map((p, i) => far(p, at) + far(at, points[(i + 1) % points.length]!) - far(p, points[(i + 1) % points.length]!));
    const where = detours.indexOf(Math.min(...detours)) + 1;
    setPoints(points.toSpliced(where, 0, at));
    setPicked(where);
  };
  const remove = (index: number) => {
    if (!points || points.length < 3) return;
    setPoints(points.toSpliced(index, 1));
    setPicked(null);
  };
  const onKey = (event: KeyboardEvent, index: number | null) => {
    const by = NUDGE * (event.shiftKey ? 10 : 1);
    const steps: Record<string, [number, number]> = { ArrowLeft: [-by, 0], ArrowRight: [by, 0], ArrowUp: [0, -by], ArrowDown: [0, by] };
    const step = steps[event.key];
    if (step && index === null) save({ center: [round(limit(center[0] + step[0])), round(limit(center[1] + step[1]))] });
    else if (step && points) setPoints(points.map((p, i) => (i === index ? [round(limit(p[0] + step[0], -0.5, 0.5)), round(limit(p[1] + step[1], -0.5, 0.5))] : p)));
    else if (index !== null && (event.key === "Delete" || event.key === "Backspace")) remove(index);
    else return;
    event.preventDefault();
  };
  const choose = (shape: Shape) => {
    setPicked(null);
    if (shape === "line") save({ shape: LINE });
    else if (shape === "points") setPoints(pointsOf(path.shape));
    else save({ shape: { type: shape } });
  };

  const isLine = points?.length === 2;
  const corners = ([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]] as [number, number][]).map((c) => screen(place(path, c)));
  const [top, corner] = [screen(place(path, [0, -0.5])), corners[2]!];
  const up = ((path.rotation - 90) * Math.PI) / 180;
  const turn = [top[0] + Math.cos(up) * TURN_GAP, top[1] + Math.sin(up) * TURN_GAP] as const;

  return (
    <div className="path-editor">
      <div className="bar"><Choice label="Shape" value={isLine ? "line" : path.shape.type} options={SHAPES} onChange={choose} />{points && <span className="hint">Double-click adds a point.</span>}</div>
      <svg ref={element} className="graph" onPointerMove={move} onPointerUp={release} onPointerCancel={release}
        tabIndex={-1} onKeyDown={(e) => { if (picked !== null) onKey(e, picked); }}
        onPointerDown={(e) => { if (e.button === 0) setPicked(null); }} onDoubleClick={add}
        onContextMenu={(e) => openContextMenu(e, points ? [{ label: "Add a point here", run: () => add(e) }] : [{ label: "Edit point by point", run: () => choose("points") }])}>
        {[0.25, 0.5, 0.75].map((part) => <path key={part} className={part === 0.5 ? "grid middle" : "grid"} d={`M${part * width} 0V${width}M0 ${part * width}H${width}`} />)}
        <text className="scale" x={width / 2} y={width - 6} textAnchor="middle">Pan{view < 1 && `, ${view * 100}% of its range`}</text>
        <text className="scale" x={10} y={width / 2} dominantBaseline="middle">Tilt</text>
        {width > 0 && (
          <>
            <path className="frame" d={`M${corners.map((c) => c.join(" ")).join("L")}Z`} />
            <path className="line" d={trace((x) => screen(pathAt(path, x)), 240)} />
            <Markers effect={effect} lights={lights} at={(x) => screen(pathAt(path, x))} />
            <g className="handle">
              <path d={`M${top.join(" ")}L${turn.join(" ")}`} />
              <circle cx={turn[0]} cy={turn[1]} r={6} onPointerDown={(e) => grab(e, { kind: "turn", gesture: newGesture() })}><title>Drag to turn the path. Shift turns it freely.</title></circle>
              <rect x={corner[0] - 6} y={corner[1] - 6} width={12} height={12} rx={2} onPointerDown={(e) => grab(e, { kind: "size", gesture: newGesture() })}><title>Drag to resize the path. Shift keeps it as wide as it is high.</title></rect>
            </g>
            {!relative && (
              <g className="center" tabIndex={0} role="button" aria-label={`Middle of the path, pan ${Math.round(center[0] * 100)}%, tilt ${Math.round(center[1] * 100)}%`}
                onFocus={() => setPicked(null)} onKeyDown={(e) => onKey(e, null)} onPointerDown={(e) => grab(e, { kind: "center", gesture: newGesture() })}>
                <title>Drag to move the path</title><circle cx={middle[0]} cy={middle[1]} r={9} /><path d={`M${middle[0] - 5} ${middle[1]}h10M${middle[0]} ${middle[1] - 5}v10`} />
              </g>
            )}
            {points?.map((p, i) => {
              const [x, y] = screen(place(path, p));
              return (
                <rect key={i} className={picked === i ? "point picked" : "point"} x={x - 5} y={y - 5} width={10} height={10} rx={2} tabIndex={0} role="button" aria-label={`Point ${i + 1} of ${points.length}`}
                  onPointerDown={(e) => grab(e, { kind: "point", index: i, gesture: newGesture() })} onFocus={() => setPicked(i)} onDoubleClick={(e) => e.stopPropagation()}
                  onContextMenu={(e) => openContextMenu(e, [{ label: "Delete", shortcut: "Del", danger: true, disabled: points.length < 3, run: () => remove(i) }])} />
              );
            })}
          </>
        )}
      </svg>
      <div className="path-settings">
        <div className="fields">
          <span>Width</span><NumberField label="Width in percent" value={path.size[0] * 100} min={1} max={100} onChange={(v) => save({ size: [v / 100, path.size[1]] })} /><span className="hint">%</span>
          <span>Height</span><NumberField label="Height in percent" value={path.size[1] * 100} min={1} max={100} onChange={(v) => save({ size: [path.size[0], v / 100] })} /><span className="hint">%</span>
          <span>Turn</span><NumberField label="Turn in degrees" value={path.rotation} min={-360} max={360} onChange={(rotation) => save({ rotation })} /><span className="hint">°</span>
        </div>
        <label className="check" title="Each light moves around the position it already has">
          <input type="checkbox" checked={relative} onChange={(e) => onChange({ relative: e.target.checked })} />Around where each light points
        </label>
        {!relative && (
          <div className="fields">
            <span>Pan</span><NumberField label="Pan of the middle in percent" value={path.center[0] * 100} min={0} max={100} onChange={(v) => save({ center: [v / 100, path.center[1]] })} /><span className="hint">%</span>
            <span>Tilt</span><NumberField label="Tilt of the middle in percent" value={path.center[1] * 100} min={0} max={100} onChange={(v) => save({ center: [path.center[0], v / 100] })} /><span className="hint">%</span>
          </div>
        )}
      </div>
    </div>
  );
}
