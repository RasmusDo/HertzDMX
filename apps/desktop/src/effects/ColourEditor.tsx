import { ArrowLeft, ArrowRight, Plus, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import { openContextMenu } from "../ContextMenu";
import { TextField } from "../fields";
import { newGesture } from "../store";
import type { Effect, EffectKind } from "../types";
import { Markers, useSize, useTempo } from "./parts";
import { Palettes, usePalettes } from "./Palettes";
import { fromHex, gradient, holdPart, recolour, type Rgb, toHex } from "./shapes";

type Colour = Extract<EffectKind, { type: "colour" }>;

const QUICK: [string, string][] = [
  ["Red", "#ff0000"], ["Orange", "#ff5a00"], ["Amber", "#ffa000"], ["Yellow", "#ffff00"], ["Green", "#00ff00"], ["Cyan", "#00ffff"],
  ["Light blue", "#0080ff"], ["Blue", "#0000ff"], ["Purple", "#8000ff"], ["Magenta", "#ff00ff"], ["Pink", "#ff4090"], ["Warm white", "#ffd9a0"], ["White", "#ffffff"], ["Off", "#000000"],
];

/** The colors of one round, laid out in time. */
export function ColourEditor({ effect, kind, lights, onChange }: {
  effect: Effect; kind: Colour; lights: number; onChange: (part: Partial<Colour>, gesture?: number) => void;
}) {
  const [picked, setPicked] = useState(0);
  const { element, width } = useSize<SVGSVGElement>();
  const gesture = useRef(0);
  const dragged = useRef<number | null>(null);
  const bpm = useTempo(effect.beatMaster);
  const { colours } = kind;
  const known = new Set(QUICK.map(([, hex]) => hex));
  const own = [...new Set(usePalettes().flatMap((p) => p.colours.map(toHex)))].filter((hex) => !known.has(hex));
  const at = Math.min(picked, colours.length - 1);
  const colour = colours[at];

  const paint = (next: Rgb, id?: number) => onChange({ colours: colours.map((c, i) => (i === at ? next : c)) }, id);
  const move = (from: number, to: number) => {
    if (to < 0 || to >= colours.length || from === to) return;
    onChange({ colours: colours.toSpliced(from, 1).toSpliced(to, 0, colours[from]!) });
    setPicked(to);
  };
  const insert = (next: Rgb) => {
    onChange(recolour(kind, colours.toSpliced(at + 1, 0, next)));
    setPicked(Math.min(at + 1, colours.length));
  };
  const remove = (index: number) => {
    if (colours.length < 2) return;
    onChange(recolour(kind, colours.toSpliced(index, 1)));
    if (index < at) setPicked(at - 1);
  };
  const begin = () => { gesture.current = newGesture(); };

  return (
    <div className="colour-editor">
      <div className="strip" style={{ background: gradient(colours, holdPart(kind, bpm)) }}>
        <svg ref={element} aria-hidden><Markers effect={effect} lights={lights} at={(x) => [x * width, 28]} /></svg>
      </div>
      <div className="stops" tabIndex={-1} onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") remove(at); }} style={{ gridTemplateColumns: `repeat(${colours.length}, minmax(0, 1fr))` }}>
        {colours.map((c, i) => (
          <button key={i} aria-pressed={i === at} aria-label={`Color ${i + 1}, ${toHex(c)}`} draggable onClick={() => setPicked(i)} onFocus={() => setPicked(i)}
            onDragStart={(e) => { dragged.current = i; e.dataTransfer.setData("text/plain", toHex(c)); setPicked(i); }}
            onDragOver={(e) => { if (dragged.current !== null) e.preventDefault(); }}
            onDrop={(e) => { e.preventDefault(); if (dragged.current !== null) move(dragged.current, i); }}
            onDragEnd={() => { dragged.current = null; }}
            onContextMenu={(e) => { setPicked(i); openContextMenu(e, [
              { label: "Move earlier", disabled: i === 0, run: () => move(i, i - 1) },
              { label: "Move later", disabled: i === colours.length - 1, run: () => move(i, i + 1) },
              { label: "Duplicate", run: () => onChange(recolour(kind, colours.toSpliced(i, 0, c))) },
              null,
              { label: "Delete", shortcut: "Del", danger: true, disabled: colours.length < 2, run: () => remove(i) },
            ]); }}>
            <i style={{ background: toHex(c) }} /><span>{i + 1}</span>
          </button>
        ))}
      </div>
      {colour && (
        <div className="paint">
          <input type="color" aria-label={`Color ${at + 1}`} title="Choose any color" value={toHex(colour)} onFocus={begin} onClick={begin}
            onChange={(e) => paint(fromHex(e.target.value), gesture.current)} />
          <TextField label="Color code" value={toHex(colour)} onChange={(text) => {
            const code = `#${text.replace("#", "")}`;
            if (/^#[\da-f]{6}$/i.test(code)) paint(fromHex(code));
          }} />
          <div className="quick">
            {[...QUICK, ...own.map((hex) => [hex, hex] as const)].map(([name, hex]) => <button key={name} aria-label={name} title={name} style={{ background: hex }} onClick={() => paint(fromHex(hex))} />)}
          </div>
          <span className="space" />
          <button aria-label="Move earlier" title="Move earlier" disabled={at === 0} onClick={() => move(at, at - 1)}><ArrowLeft size={14} /></button>
          <button aria-label="Move later" title="Move later" disabled={at === colours.length - 1} onClick={() => move(at, at + 1)}><ArrowRight size={14} /></button>
          <button aria-label="Delete this color" title="Delete this color" disabled={colours.length < 2} onClick={() => remove(at)}><Trash2 size={14} /></button>
          <button onClick={() => insert([1, 1, 1])}><Plus size={14} /> Add color</button>
        </div>
      )}
      <Palettes colours={colours} onUse={(next) => { onChange(recolour(kind, next)); setPicked(0); }} />
    </div>
  );
}
