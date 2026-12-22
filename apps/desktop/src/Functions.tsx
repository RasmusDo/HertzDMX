import { ArrowDownToLine, ArrowUpToLine, Droplet, Lightbulb, List, type LucideIcon, Move, Palette, Settings2, Sun, Zap } from "lucide-react";
import { type CSSProperties, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { type Category, choiceAt, type Control, controlsOf, middle } from "./attributes";
import { evaluate } from "./expressions";
import { programmed } from "./programmer";
import { newGesture, send, showError, useApp } from "./store";
import type { Attribute, Snapshot, Values } from "./types";

const CATEGORIES: ["All" | Category, LucideIcon][] = [
  ["All", List], ["Dimmer", Sun], ["Color", Palette], ["Position", Move], ["Beam", Lightbulb], ["Other", Settings2],
];
const LOOKS: Record<Category, [LucideIcon, string]> = {
  Dimmer: [Sun, "#b58a1b"], Color: [Droplet, "#7d8590"], Position: [Move, "#2c8a4b"], Beam: [Lightbulb, "#6b7280"], Other: [Settings2, "#6b7280"],
};
const TINTS: Partial<Record<Attribute, string>> = {
  red: "#c0392b", green: "#2c8a4b", blue: "#2f66c8", amber: "#c77a12", uv: "#7442c8", lime: "#7a9a1c", indigo: "#4b3fb0", warmWhite: "#a8875a",
  addCyan: "#1c93a3", addMagenta: "#b0379b", addYellow: "#a8921a", cyan: "#1c93a3", magenta: "#b0379b", yellow: "#a8921a",
};

const TYPING = "0 to 255, 50%, 90° or +10. \"0 to 255\" spreads over the selected lights.";

interface Part {
  control: Control;
  /** For each light that can do it, in the order they were picked. */
  lights: { id: number; value: number; degrees?: [number, number] }[];
  touched: boolean;
}

/** What the selected lights can do together, with the current value of each light that can do it. */
function partsOf(show: Snapshot, selection: number[]): Map<Attribute, Part> {
  const parts = new Map<Attribute, Part>();
  for (const id of selection) {
    const fixture = show.project.fixtures.find((f) => f.id === id);
    const mode = show.project.profiles.find((p) => p.id === fixture?.profileId)?.modes[fixture?.mode ?? 0];
    const set = programmed(show, id);
    for (const control of mode ? controlsOf(mode) : []) {
      const value = set[control.attribute] ?? control.default;
      const touched = control.attribute in set;
      const part = parts.get(control.attribute);
      if (part) {
        part.lights.push({ id, value, degrees: control.degrees });
        part.touched ||= touched;
      } else {
        parts.set(control.attribute, { control, lights: [{ id, value, degrees: control.degrees }], touched });
      }
    }
  }
  return parts;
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

function Fader({ label, value, mixed, onChange, onType }: {
  label: string; value: number; mixed: boolean; onChange: (value: number, gesture: number) => void; onType: (text: string) => void;
}) {
  // While dragging, the fader follows the hand instead of waiting for the engine to answer.
  const [dragged, setDragged] = useState<number | null>(null);
  const [typed, setTyped] = useState<string | null>(null);
  const cancelled = useRef(false);
  const gesture = useRef(0);
  const shown = Math.round((dragged ?? value) * 255);
  const commit = () => {
    if (!cancelled.current && typed?.trim() && typed !== String(shown)) onType(typed);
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
  const [category, setCategory] = useState<"All" | Category>("All");
  const gesture = useRef(0);

  const change = (values: Values, id: number) => send({ type: "setValues", fixtures: selection, values, gesture: id });
  const parts = show ? partsOf(show, selection) : new Map<Attribute, Part>();
  const values = (a: Attribute) => parts.get(a)?.lights.map((light) => light.value) ?? [];
  const touched = (...list: Attribute[]) => list.some((a) => parts.get(a)?.touched);
  const shows = (c: Category) => category === "All" || category === c;
  const isPad = values("pan").length > 0 && values("tilt").length > 0;
  const cards = (c: Category) => [...parts.values()].filter(({ control }) => control.category === c && shows(c)
    && !(isPad && (control.attribute === "pan" || control.attribute === "tilt"))).map(renderCard);
  const fader = (attribute: Attribute, label: string) => {
    const all = values(attribute);
    return all[0] === undefined ? null : (
      <Fader key={`${attribute}/${selection.join()}`} label={label} value={all[0]} mixed={all.some((v) => v !== all[0])}
        onChange={(value, id) => change({ [attribute]: value }, id)}
        onType={(text) => {
          const { lights } = parts.get(attribute)!;
          const typed = evaluate(text, lights);
          if (!typed) return showError(`"${text}" is not a value. Type a number such as 128, 50% or +10, or a range such as 0 to 255.`);
          send({ type: "setEach", values: lights.map(({ id }, i) => [id, { [attribute]: typed[i]! }]), gesture: newGesture() });
        }} />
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
        {cards("Dimmer")}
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
        {cards("Color")}
        {shows("Position") && pan !== undefined && tilt !== undefined && (
          <Card label="Pan/Tilt" icon={Move} tint="#2c8a4b" touched={touched("pan", "tilt")}>
            <PositionPad pan={pan} tilt={tilt} onChange={change} />
            {fader("pan", "Pan")}
            {fader("tilt", "Tilt")}
          </Card>
        )}
        {cards("Position")}
        {cards("Beam")}
        {cards("Other")}
      </div>
    </div>
  );

  function renderCard({ control, lights }: Part) {
    const all = lights.map((light) => light.value);
    const { attribute, label, choices } = control;
    const [icon, tint] = LOOKS[control.category];
    const value = all[0] ?? control.default;
    const chosen = all.every((v) => v === value) ? choiceAt(choices, value) : -1;
    return (
      <Card key={attribute} label={label} icon={attribute === "strobe" ? Zap : icon} tint={TINTS[attribute] ?? tint} touched={touched(attribute)}>
        {fader(attribute, label)}
        {choices.length > 0 && (
          <select className="choices" size={2} aria-label={`${label} choice`} value={chosen}
            onChange={(e) => {
              const range = choices[Number(e.target.value)];
              if (range) change({ [attribute]: middle(range) }, newGesture());
            }}>
            {choices.map((range, i) => <option key={i} value={i}>{range.label}</option>)}
          </select>
        )}
      </Card>
    );
  }
}
