import { useRef } from "react";
import { TextField } from "../fields";
import { newGesture } from "../store";
import type { EffectKind } from "../types";
import { Palettes, usePalettes } from "./Palettes";
import { Choice } from "./parts";
import { colourRound, colourTimes, fromHex, holdPart, recolour, type Rgb, toHex } from "./shapes";
import { boxesText, boxSize, lengthOf, painted, reboxed, runs } from "./tracks";

type Colour = Extract<EffectKind, { type: "colour" }>;

const PAINTS: [string, string][] = [
  ["Red", "#ff0000"], ["Orange", "#ff5a00"], ["Amber", "#ffa000"], ["Yellow", "#ffff00"], ["Green", "#00ff00"], ["Cyan", "#00ffff"], ["Light blue", "#0080ff"],
  ["Blue", "#0000ff"], ["Purple", "#8000ff"], ["Magenta", "#ff00ff"], ["Pink", "#ff4090"], ["Warm white", "#ffd9a0"], ["White", "#ffffff"], ["Off", "#000000"],
];
const SIZES: [string, string][] = [["2", "2"], ["1", "1"], ["0.5", "½"], ["0.25", "¼"]];

/** Gives the highlighted boxes of the color track a color. */
export function ColourSettings({ kind, bpm, picked, onPick, onChange }: {
  kind: Colour; bpm: number; picked: number[]; onPick: (boxes: number[]) => void; onChange: (kind: Colour, gesture?: number) => void;
}) {
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  const { colours } = kind;
  const known = new Set(PAINTS.map(([, hex]) => hex));
  const own = [...new Set(usePalettes().flatMap((p) => p.colours.map(toHex)))].filter((hex) => !known.has(hex));
  const size = boxSize(kind, bpm);
  const all = colours.map((_, i) => i);
  const boxes = picked.length ? picked : all;
  const paint = (next: Rgb[], id?: number) => onChange({ ...kind, colours: painted(colours, boxes, next) }, id);
  const current = toHex(colours[boxes[0]!] ?? [1, 1, 1]);
  const fading = Math.round((1 - holdPart(kind, bpm)) * 100);
  const setFading = (percent: number, id?: number) => onChange({ ...kind, ...colourTimes(colourRound(kind, bpm), colours.length, 1 - percent / 100) }, id);
  return (
    <div className="track-settings colour">
      <div className="bar"><strong>{boxesText(boxes, size)}</strong><span className="hint">Click a box on the color track, or drag over several, then press a color.</span></div>
      <div className="bar paints">
        {[...PAINTS, ...own.map((hex) => [hex, hex] as const)].map(([name, hex]) => (
          <button key={name} aria-label={name} title={name} style={{ background: hex }} onClick={() => paint([fromHex(hex)])} />
        ))}
        <label title="Choose any color">Any color <input type="color" value={current} onFocus={begin} onClick={begin} onChange={(e) => paint([fromHex(e.target.value)], gesture.current)} /></label>
        <TextField label="Color code" value={current} onChange={(text) => {
          const code = `#${text.replace("#", "")}`;
          if (/^#[\da-f]{6}$/i.test(code)) paint([fromHex(code)]);
        }} />
      </div>
      <div className="bar wide">
        <span className="pair">One box is
          <Choice label="Beats in one box" value={SIZES.find(([n]) => Math.abs(Number(n) - size) < 0.001)?.[0] ?? null}
            options={SIZES.filter(([n]) => Number(n) <= lengthOf(kind, bpm)).map(([n, text]) => [n, text, `One color for ${text} ${Number(n) > 1 ? "beats" : "beat"}`])}
            onChange={(n) => { onChange(reboxed(kind, Number(n), bpm)); onPick([0]); }} /> beats</span>
        <button aria-pressed={picked.length === colours.length} onClick={() => onPick(all)}>Highlight all</button>
        <label className="pair" title="How colors change from one box to the next">Jump
          <input type="range" aria-label="Fading in percent" min={0} max={100} step={5} value={fading} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => setFading(e.target.valueAsNumber, gesture.current)} /> Fade</label>
      </div>
      {/* Several boxes take the colors in turn. A single one is no place for a whole palette. */}
      <Palettes colours={runs(colours)} onUse={(next) => {
        if (boxes.length > 1) return paint(next);
        onChange({ ...kind, ...recolour(kind, next) });
        onPick(next.map((_, i) => i));
      }} />
    </div>
  );
}
