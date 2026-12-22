import { X } from "lucide-react";
import { type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode, useRef } from "react";
import type { Effect, EffectKind } from "../types";
import { Choice } from "./parts";
import { gradient, holdPart, pathAt, sample, toHex, wrap } from "./shapes";
import { beats, beatText, between, boxesText, boxSize, inBeats, lengthOf, withLength } from "./tracks";

const LENGTHS = [0.5, 1, 2, 4, 8, 16];
const SOON = [0.25, 0.5, 1, 2, 4];
/** The size of the drawing, which stretches to the width of the panel. */
const WIDE = 1000;
const HIGH = 46;
const EDGE = 4;
/** Fine enough for a jump to look like one. */
const PARTS = 500;
/** More pulses than this only make the drawing slow. */
const MOST = 128;

const draw = (at: (beat: number) => number, from: number, to: number, span: number) => {
  const count = Math.max(8, Math.ceil(((to - from) / span) * PARTS));
  return Array.from({ length: count + 1 }, (_, i) => {
    const beat = from + ((to - from) * i) / count;
    const height = HIGH - EDGE - at(beat) * (HIGH - 2 * EDGE);
    return `${i ? "L" : "M"}${((beat / span) * WIDE).toFixed(1)} ${height.toFixed(1)}`;
  }).join("");
};

/** The height of a curve or path over the whole timeline. */
function Drawing({ kind, length, span, bpm }: { kind: Exclude<EffectKind, { type: "colour" }>; length: number; span: number; bpm: number }) {
  const lines: { d: string; className: string }[] = [];
  if (kind.type === "position") {
    const reach = Math.max(...kind.path.size, 0.01);
    const [pan, tilt] = [0, 1].map((axis) => draw((b) => 0.5 + (pathAt(kind.path, wrap(b / length))[axis] ?? 0) / reach, 0, span, span));
    lines.push({ d: tilt!, className: "other" }, { d: pan!, className: "line" });
  } else {
    kind.curves.toReversed().forEach(({ points }, i, all) => {
      const className = i === all.length - 1 ? "line" : "other";
      if (!kind.random) return lines.push({ d: draw((b) => sample(points, kind.loop ? wrap(b / length) : Math.min(1, b / length)), 0, span, span), className });
      // One curve for every time that lights are picked.
      const lasts = inBeats(kind.duration, bpm) || length;
      const d = Array.from({ length: Math.min(MOST, Math.ceil(span / length)) }, (_, n) => draw((b) => sample(points, Math.min(1, (b - n * length) / lasts)), n * length, Math.min(span, n * length + lasts), span));
      return lines.push({ d: d.join(""), className });
    });
  }
  return (
    <svg viewBox={`0 0 ${WIDE} ${HIGH}`} preserveAspectRatio="none" aria-hidden>
      {lines.map(({ d, className }, i) => <path key={i} className={className} d={d} />)}
    </svg>
  );
}

type Colour = Extract<EffectKind, { type: "colour" }>;

/** The colors as boxes to highlight, by a click or by dragging over several. */
function Boxes({ kind, span, bpm, picked, onPick }: { kind: Colour; span: number; bpm: number; picked: number[]; onPick: (boxes: number[]) => void }) {
  const area = useRef<HTMLDivElement>(null);
  const from = useRef<number | null>(null);
  const { colours } = kind;
  const count = colours.length;
  const size = boxSize(kind, bpm) || span;
  const shown = Math.min(512, Math.ceil(span / size - 0.001));
  const rounds = span / (size * count);
  const at = (event: PointerEvent) => {
    const box = area.current!.getBoundingClientRect();
    return Math.min(shown - 1, Math.max(0, Math.floor(((event.clientX - box.left) / box.width) * (span / size))));
  };
  const down = (event: PointerEvent) => {
    if (event.button !== 0) return;
    const box = at(event);
    area.current!.setPointerCapture(event.pointerId);
    if (event.ctrlKey || event.metaKey) return onPick(picked.includes(box % count) ? picked.filter((i) => i !== box % count) : [...picked, box % count].sort((a, b) => a - b));
    from.current = event.shiftKey && picked.length ? picked[0]! : box;
    onPick(between(from.current, box, count));
  };
  const move = (event: PointerEvent) => { if (from.current !== null) onPick(between(from.current, at(event), count)); };
  const key = (event: KeyboardEvent) => {
    const by = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!by) return;
    event.preventDefault();
    const last = Number((event.target as HTMLElement).dataset.box) + by;
    if (last < 0 || last >= count) return;
    onPick(event.shiftKey ? between(picked[0] ?? last, last, count) : [last]);
    area.current!.querySelector<HTMLElement>(`[data-box="${last}"]`)?.focus();
  };
  return (
    <div className="boxes" ref={area} role="group" aria-label="Colors by beat" onPointerDown={down} onPointerMove={move} onPointerUp={() => { from.current = null; }} onPointerCancel={() => { from.current = null; }}
      onKeyDown={key} style={{ backgroundImage: gradient(colours, holdPart(kind, bpm)), backgroundSize: `${100 / rounds}% 100%` }}>
      {Array.from({ length: shown }, (_, i) => {
        const box = i % count;
        const first = i < count;
        return (
          <button key={i} data-box={first ? box : undefined} tabIndex={first && box === (picked[0] ?? 0) ? 0 : -1} aria-hidden={!first} aria-pressed={picked.includes(box)}
            aria-label={`${boxesText([box], size)}, ${toHex(colours[box]!)}`} title={boxesText([box], size)} style={{ left: `${(i * size * 100) / span}%`, width: `${(size * 100) / span}%` }}
            onClick={(e) => { if (!e.detail) onPick([box]); }} />
        );
      })}
    </div>
  );
}

/** One effect on the timeline. The numbers above it are the same for all tracks. */
export function Track({ name, effect, note, span, bpm, open, picked, onPick, onOpen, onKind, onSave, onDelete, onMenu }: {
  name: string; effect: Effect; /** Which lights it moves, when they are others than the selected ones. */ note: ReactNode; span: number; bpm: number; open: boolean;
  picked: number[]; onPick: (boxes: number[]) => void; onOpen: () => void; onKind: (kind: EffectKind) => void;
  onSave?: () => void; onDelete: () => void; onMenu: (event: MouseEvent) => void;
}) {
  const { kind } = effect;
  const length = lengthOf(kind, bpm) || 1;
  const random = kind.type === "curve" && !!kind.random;
  const once = kind.type === "curve" && !random && !kind.loop;
  const choices = random ? SOON : LENGTHS;
  const known = choices.find((n) => Math.abs(n - length) < 0.001);
  return (
    <div className={`beat-track ${kind.type}${open ? " open" : ""}`} onContextMenu={onMenu} onPointerDownCapture={onOpen} tabIndex={-1} onKeyDown={(e) => { if (e.key === "Delete") onDelete(); }}>
      <div className="bar">
        <button className="name" aria-pressed={open} onClick={onOpen}>{name}</button>
        <span className="hint">{random ? "new lights every" : once ? "plays once over" : "repeats every"}</span>
        <Choice label={`Beats for ${name}`} value={known ? String(known) : null} options={choices.map((n) => [String(n), beatText(n), `${beatText(n)} ${n > 1 ? "beats" : "beat"}`])}
          onChange={(n) => onKind(withLength(kind, beats(Number(n)), bpm))} />
        <span className="hint">{known ? "beats" : `beats, now ${beatText(length)}`}</span>
        {note}
        <span className="space" />
        {onSave && <button className="plain" title={`Makes a scene of the ${name.toLowerCase()} alone`} onClick={onSave}>Save only this</button>}
        <button className="plain" aria-label={`Delete ${name}`} title="Delete" onClick={onDelete}><X size={14} /></button>
      </div>
      <div className="beat-lane">
        {kind.type === "colour" ? <Boxes kind={kind} span={span} bpm={bpm} picked={open ? picked : []} onPick={onPick} /> : <Drawing kind={kind} length={length} span={span} bpm={bpm} />}
        {!random && Array.from({ length: Math.min(MOST, Math.ceil(span / length) - 1) }, (_, i) => <i key={i} className="again" style={{ left: `${((i + 1) * length * 100) / span}%` }} />)}
      </div>
    </div>
  );
}
