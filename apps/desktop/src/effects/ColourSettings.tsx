import { Minus, Plus } from "lucide-react";
import { useRef, useState } from "react";
import { newGesture } from "../store";
import type { EffectKind } from "../types";
import { withColours } from "./looks";
import { Palettes } from "./Palettes";
import { Choice } from "./parts";
import { colourRound, colourTimes, fromHex, holdPart, recolour, type Rgb, toHex } from "./shapes";
import { beats } from "./tracks";

type Colour = Extract<EffectKind, { type: "colour" }>;

const PAINTS: [string, string][] = [
  ["Red", "#ff0000"], ["Orange", "#ff5a00"], ["Amber", "#ffa000"], ["Yellow", "#ffff00"], ["Green", "#00ff00"], ["Cyan", "#00ffff"], ["Light blue", "#0080ff"],
  ["Blue", "#0000ff"], ["Purple", "#8000ff"], ["Magenta", "#ff00ff"], ["Pink", "#ff4090"], ["Warm white", "#ffd9a0"], ["White", "#ffffff"], ["Off", "#000000"],
];
const MOST = 12;

type Moves = "round" | "still" | "liquid" | "flames";
const MOVES: [Moves, string, string][] = [
  ["round", "Travel", "The colors move over the lights"], ["still", "Stand still", "Each light keeps its color, side by side"],
  ["liquid", "Liquid", "The colors flow into each other over the stage"], ["flames", "Flames", "Every light flickers between the colors"],
];

/** The colors of an effect, one by one, and how they change. */
export function ColourSettings({ kind, bpm, onChange }: { kind: Colour; bpm: number; onChange: (kind: Colour, gesture?: number) => void }) {
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  const [picked, setPicked] = useState(0);
  const { colours, style } = kind;
  const at = Math.min(picked, colours.length - 1);
  const paint = (colour: Rgb, id?: number) => onChange({ ...kind, colours: colours.map((c, i) => (i === at ? colour : c)) }, id);
  const stays = !kind.delay.value && !kind.fade.value;
  const moves: Moves = style === "liquid" || style === "flames" ? style : stays ? "still" : "round";
  const move = (next: Moves) => {
    const times = next === "still" ? { delay: beats(0), fade: beats(0) } : stays ? colourTimes(beats(8), colours.length, 0) : {};
    onChange({ ...kind, ...times, style: next === "liquid" || next === "flames" ? next : undefined });
  };
  const fading = Math.round((1 - holdPart(kind, bpm)) * 100);
  return (
    <section className="colour-settings">
      <h3>Colors</h3>
      <div className="bar own-colours" role="group" aria-label="Colors of the effect">
        {colours.map((colour, i) => <button key={i} aria-pressed={i === at} aria-label={`Color ${i + 1}, ${toHex(colour)}`} title="Press it, then press a color below" style={{ background: toHex(colour) }} onClick={() => setPicked(i)} />)}
        <button className="icon" aria-label="Add a color" title="Add a color" disabled={colours.length >= MOST} onClick={() => { onChange({ ...kind, ...recolour(kind, [...colours, fromHex(PAINTS.find(([, hex]) => !colours.some((c) => toHex(c) === hex))![1])]) }); setPicked(colours.length); }}><Plus size={14} /></button>
        <button className="icon" aria-label="Remove this color" title="Remove the color that is marked" disabled={colours.length < 2} onClick={() => onChange({ ...kind, ...recolour(kind, colours.filter((_, i) => i !== at)) })}><Minus size={14} /></button>
      </div>
      <div className="bar paints">
        {PAINTS.map(([name, hex]) => <button key={name} aria-label={name} title={name} style={{ background: hex }} onClick={() => paint(fromHex(hex))} />)}
        <label title="Choose any color">Any color <input type="color" value={toHex(colours[at] ?? [1, 1, 1])} onFocus={begin} onClick={begin} onChange={(e) => paint(fromHex(e.target.value), gesture.current)} /></label>
      </div>
      {colours.length > 1 && <Choice label="How the colors move" value={moves} options={MOVES} onChange={move} />}
      {colours.length > 1 && moves === "round" && (
        <label className="pair" title="How one color goes over into the next">Jump
          <input type="range" aria-label="Fading in percent" min={0} max={100} step={5} value={fading} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }}
            onChange={(e) => onChange({ ...kind, ...colourTimes(colourRound(kind, bpm), colours.length, 1 - e.target.valueAsNumber / 100) }, gesture.current)} /> Fade</label>
      )}
      <Palettes colours={colours} onUse={(next) => onChange(withColours(kind, next))} />
    </section>
  );
}
