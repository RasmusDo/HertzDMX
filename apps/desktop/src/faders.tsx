import { ArrowDownToLine, ArrowUpToLine, type LucideIcon } from "lucide-react";
import { type CSSProperties, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { type Area, type Span, within } from "./laser";
import { AreaBox } from "./LaserLimits";
import { newGesture } from "./store";

const TYPING = "0 to 255, 50%, 90° or +10. \"0 to 255\" spreads over the selected lights.";

export function Card({ label, icon: Icon, tint, touched, children }: {
  label: string; icon: LucideIcon; tint: string; touched: boolean; children: ReactNode;
}) {
  return (
    <section className={touched ? "card touched" : "card"}>
      <h3><i style={{ background: tint }}><Icon size={13} /></i>{label}</h3>
      <div>{children}</div>
    </section>
  );
}

export function Fader({ label, value, mixed, allowed = [0, 1], onChange, onType }: {
  label: string; value: number; mixed: boolean; /** Where the limits of a laser stop it. */ allowed?: Span;
  onChange: (value: number, gesture: number) => void; onType: (text: string) => void;
}) {
  // While dragging, the fader follows the hand instead of waiting for the engine to answer.
  const [dragged, setDragged] = useState<number | null>(null);
  const [typed, setTyped] = useState<string | null>(null);
  const cancelled = useRef(false);
  const gesture = useRef(0);
  const shown = Math.round(within(allowed, dragged ?? value) * 255);
  const limited = allowed[0] > 0 || allowed[1] < 1;
  const commit = () => {
    if (!cancelled.current && typed?.trim() && typed !== String(shown)) onType(typed);
    cancelled.current = false;
    setTyped(null);
  };
  return (
    <div className="fader">
      <div className={limited ? "track limited" : "track"} style={{ "--low": allowed[0], "--high": allowed[1] } as CSSProperties} title={limited ? "The green part is what the laser limits allow" : undefined}>
        <input type="range" style={{ "--level": `${shown / 2.55}%` } as CSSProperties} aria-label={label} min={0} max={255} value={shown}
          onPointerDown={() => { gesture.current = newGesture(); }}
          onKeyDown={(e) => { if (!e.repeat) gesture.current = newGesture(); }}
          onChange={(e) => {
            const next = within(allowed, e.target.valueAsNumber / 255);
            setDragged(next);
            onChange(next, gesture.current);
          }}
          onPointerUp={() => setDragged(null)} onKeyUp={() => setDragged(null)} onBlur={() => setDragged(null)} />
      </div>
      <div className="ends">
        <button aria-label={`${label} full`} title="Full" onClick={() => onChange(allowed[1], newGesture())}><ArrowUpToLine size={14} /></button>
        <button aria-label={`${label} zero`} title="Zero" onClick={() => onChange(allowed[0], newGesture())}><ArrowDownToLine size={14} /></button>
      </div>
      <input className="value" title={TYPING} aria-label={`${label} value`} value={typed ?? (mixed ? "mixed" : shown)}
        onFocus={(e) => { setTyped(mixed ? "" : String(shown)); requestAnimationFrame(() => e.target.select()); }}
        onChange={(e) => setTyped(e.target.value)} onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Escape") cancelled.current = true;
          if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
        }} />
    </div>
  );
}

export function PositionPad({ pan, tilt, area, onChange }: { pan: number; tilt: number; area?: Area; onChange: (values: { pan: number; tilt: number }, gesture: number) => void }) {
  const [dragged, setDragged] = useState<{ pan: number; tilt: number } | null>(null);
  const gesture = useRef(0);
  const inside = (at: { pan: number; tilt: number }) => (area ? { pan: within(area.pan, at.pan), tilt: within(area.tilt, at.tilt) } : at);
  const at = inside(dragged ?? { pan, tilt });
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const part = (value: number) => Math.min(1, Math.max(0, value));
    const next = inside({ pan: part((event.clientX - box.left) / box.width), tilt: part((event.clientY - box.top) / box.height) });
    setDragged(next);
    onChange(next, gesture.current);
  };
  return (
    <div className="pad" title="Drag to aim. Double-click to centre."
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        gesture.current = newGesture();
        move(e);
      }}
      onPointerMove={(e) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) move(e); }}
      onPointerUp={() => setDragged(null)} onPointerCancel={() => setDragged(null)}
      onDoubleClick={() => onChange(inside({ pan: 0.5, tilt: 0.5 }), newGesture())}>
      {area && <AreaBox area={area} />}
      <i style={{ left: `${at.pan * 100}%`, top: `${at.tilt * 100}%` }} />
    </div>
  );
}
