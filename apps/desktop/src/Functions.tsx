import { ArrowDownToLine, ArrowUpToLine, Droplet, Lightbulb, List, type LucideIcon, Move, Palette, Sun, Zap } from "lucide-react";
import { type CSSProperties, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { newGesture, send, useApp } from "./store";
import type { Attribute, Snapshot, Values } from "./types";

type Category = "All" | "Dimmer" | "Color" | "Position" | "Beam";

const CATEGORIES: [Category, LucideIcon][] = [
  ["All", List], ["Dimmer", Sun], ["Color", Palette], ["Position", Move], ["Beam", Lightbulb],
];

const FADERS: { attribute: Attribute; label: string; category: Category; icon: LucideIcon; tint: string }[] = [
  { attribute: "dimmer", label: "Dimmer", category: "Dimmer", icon: Sun, tint: "#b58a1b" },
  { attribute: "strobe", label: "Strobe", category: "Beam", icon: Zap, tint: "#6b7280" },
  { attribute: "red", label: "Red", category: "Color", icon: Droplet, tint: "#c0392b" },
  { attribute: "green", label: "Green", category: "Color", icon: Droplet, tint: "#2c8a4b" },
  { attribute: "blue", label: "Blue", category: "Color", icon: Droplet, tint: "#2f66c8" },
  { attribute: "white", label: "White", category: "Color", icon: Droplet, tint: "#7d8590" },
  { attribute: "amber", label: "Amber", category: "Color", icon: Droplet, tint: "#c77a12" },
  { attribute: "uv", label: "UV", category: "Color", icon: Droplet, tint: "#7442c8" },
];

/** The current value for each selected fixture that has this attribute. */
function valuesOf(show: Snapshot, selection: number[], attribute: Attribute): number[] {
  return selection.flatMap((id) => {
    const fixture = show.project.fixtures.find((f) => f.id === id);
    const mode = show.project.profiles.find((p) => p.id === fixture?.profileId)?.modes[fixture?.mode ?? 0];
    const channel = mode?.channels.find((c) => c.attribute === attribute);
    return channel ? [show.programmer[id]?.[attribute] ?? channel.default] : [];
  });
}

function Card({ label, icon: Icon, tint, touched, children }: {
  label: string; icon: LucideIcon; tint: string; touched: boolean; children: ReactNode;
}) {
  return (
    <section className={touched ? "card touched" : "card"}>
      <h3><i style={{ background: tint }}><Icon size={13} /></i>{label}</h3>
      <div>{children}</div>
    </section>
  );
}

function Fader({ label, value, mixed, onChange }: {
  label: string; value: number; mixed: boolean; onChange: (value: number, gesture: number) => void;
}) {
  // While dragging, the fader follows the hand instead of waiting for the engine to answer.
  const [dragged, setDragged] = useState<number | null>(null);
  const [typed, setTyped] = useState<string | null>(null);
  const cancelled = useRef(false);
  const gesture = useRef(0);
  const shown = Math.round((dragged ?? value) * 255);
  const commit = () => {
    const number = Number(typed);
    if (!cancelled.current && typed?.trim() && Number.isFinite(number)) {
      onChange(Math.min(255, Math.max(0, number)) / 255, newGesture());
    }
    cancelled.current = false;
    setTyped(null);
  };
  return (
    <div className="fader">
      <div className="track">
        <input type="range" style={{ "--level": `${shown / 2.55}%` } as CSSProperties} aria-label={label} min={0} max={255} value={shown}
          onPointerDown={() => { gesture.current = newGesture(); }}
          onKeyDown={(e) => { if (!e.repeat) gesture.current = newGesture(); }}
          onChange={(e) => {
            const next = e.target.valueAsNumber / 255;
            setDragged(next);
            onChange(next, gesture.current);
          }}
          onPointerUp={() => setDragged(null)} onKeyUp={() => setDragged(null)} onBlur={() => setDragged(null)} />
      </div>
      <div className="ends">
        <button aria-label={`${label} full`} title="Full" onClick={() => onChange(1, newGesture())}><ArrowUpToLine size={14} /></button>
        <button aria-label={`${label} zero`} title="Zero" onClick={() => onChange(0, newGesture())}><ArrowDownToLine size={14} /></button>
      </div>
      <input className="value" inputMode="numeric" aria-label={`${label} value`} value={typed ?? (mixed ? "mixed" : shown)}
        onFocus={(e) => { setTyped(mixed ? "" : String(shown)); requestAnimationFrame(() => e.target.select()); }}
        onChange={(e) => setTyped(e.target.value)} onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Escape") cancelled.current = true;
          if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
        }} />
    </div>
  );
}

function PositionPad({ pan, tilt, onChange }: { pan: number; tilt: number; onChange: (values: Values, gesture: number) => void }) {
  const [dragged, setDragged] = useState<{ pan: number; tilt: number } | null>(null);
  const gesture = useRef(0);
  const at = dragged ?? { pan, tilt };
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const part = (value: number) => Math.min(1, Math.max(0, value));
    const next = { pan: part((event.clientX - box.left) / box.width), tilt: part((event.clientY - box.top) / box.height) };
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
      onDoubleClick={() => onChange({ pan: 0.5, tilt: 0.5 }, newGesture())}>
      <i style={{ left: `${at.pan * 100}%`, top: `${at.tilt * 100}%` }} />
    </div>
  );
}

const hex = (value: number) => Math.round(value * 255).toString(16).padStart(2, "0");

export function Functions() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const [category, setCategory] = useState<Category>("All");
  const gesture = useRef(0);

  const change = (values: Values, id: number) => send({ type: "setValues", fixtures: selection, values, gesture: id });
  const values = (a: Attribute) => (show ? valuesOf(show, selection, a) : []);
  const touched = (...list: Attribute[]) => selection.some((id) => list.some((a) => show?.programmer[id]?.[a] !== undefined));
  const shows = (c: Category) => category === "All" || category === c;
  const fader = (attribute: Attribute, label: string) => {
    const all = values(attribute);
    return all[0] === undefined ? null : (
      <Fader key={`${attribute}/${selection.join()}`} label={label} value={all[0]} mixed={all.some((v) => v !== all[0])}
        onChange={(value, id) => change({ [attribute]: value }, id)} />
    );
  };
  const [red, green, blue, pan, tilt] = (["red", "green", "blue", "pan", "tilt"] as const).map((a) => values(a)[0]);

  return (
    <div className="functions">
      <nav>
        {CATEGORIES.map(([name, Icon]) => (
          <button key={name} aria-pressed={category === name} onClick={() => setCategory(name)}><Icon size={14} />{name}</button>
        ))}
      </nav>
      {!selection.length && <p className="hint">Select one or more lights to control them.</p>}
      <div className="cards">
        {FADERS.filter((f) => f.category === "Dimmer" && shows("Dimmer")).map(renderFader)}
        {shows("Color") && red !== undefined && green !== undefined && blue !== undefined && (
          <Card label="Color" icon={Palette} tint="#2f66c8" touched={touched("red", "green", "blue")}>
            <input type="color" aria-label="Color" value={`#${hex(red)}${hex(green)}${hex(blue)}`}
              onFocus={() => { gesture.current = newGesture(); }}
              onChange={(e) => {
                const part = (at: number) => parseInt(e.target.value.slice(at, at + 2), 16) / 255;
                change({ red: part(1), green: part(3), blue: part(5) }, gesture.current);
              }} />
          </Card>
        )}
        {FADERS.filter((f) => f.category === "Color" && shows("Color")).map(renderFader)}
        {shows("Position") && pan !== undefined && tilt !== undefined && (
          <Card label="Pan/Tilt" icon={Move} tint="#2c8a4b" touched={touched("pan", "tilt")}>
            <PositionPad pan={pan} tilt={tilt} onChange={change} />
            {fader("pan", "Pan")}
            {fader("tilt", "Tilt")}
          </Card>
        )}
        {FADERS.filter((f) => f.category === "Beam" && shows("Beam")).map(renderFader)}
      </div>
    </div>
  );

  function renderFader({ attribute, label, icon, tint }: (typeof FADERS)[number]) {
    const content = fader(attribute, label);
    return content && <Card key={attribute} label={label} icon={icon} tint={tint} touched={touched(attribute)}>{content}</Card>;
  }
}
