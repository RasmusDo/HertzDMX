import { type ReactNode, useRef, useState } from "react";
import { newGesture, useApp } from "../store";
import type { During, Effect } from "../types";
import { wholeLights } from "../zones";
import { add, apart, change, edit, functionFor, useBench, useWork, type Work } from "./bench";
import { functionOf, placed, placeOn, type Track } from "./blocks";
import { castOf } from "./cast";
import { ColourSettings } from "./ColourSettings";
import { isAimless, isStill, lasting, presetOf, ROUNDS, titleFor } from "./looks";
import { Choice, functionsOf, useTempo } from "./parts";
import { PatternPicker } from "./PatternPicker";
import { CurveSettings, MoreSettings, PathSettings } from "./ShapeSettings";
import { inBeats, beatText, lengthOf } from "./tracks";
import { hasSet, hasZones, nameTrack, pickZones, type ZoneSet } from "./zoneSets";

const NAMES: Record<string, string> = { dimmer: "Dimmer", colour: "Color", position: "Movement" };

/** Without an open block: what to do next with these lights. */
function Next({ work, track, lights }: { work: Work; track?: Track; lights: number[] }) {
  const { project } = work;
  if (!lights.length) return <p className="hint start-here">Press a block on the timeline to change it here.</p>;
  const halves = (one: ZoneSet, other: ZoneSet) => track && apart(track, pickZones(project, lights, one), pickZones(project, lights, other));
  const has = (id: string) => track?.rows.some((r) => r.id === id);
  const first = [["full", "Light", "dimmer"], ["one", "Color", "colour"], ["circles", "Movement", "position"]].filter(([preset, , row]) => !has(row!) && functionFor(project, lights, presetOf(preset!)!) !== null);
  const whole = lights.every((id) => id === wholeLights([id])[0]);
  return (
    <>
      <header><h3>{nameTrack(project, lights)}</h3><span className="hint">{track ? "Press a block to change it, or add more." : "They get a track when you add something."}</span></header>
      {first.length > 0 && <section><h3>Add to these lights</h3><div className="bar">{first.map(([preset, label]) => <button key={preset} onClick={() => add(presetOf(preset!)!, { track })}>{label}</button>)}</div></section>}
      {track && whole && hasZones(project, lights) && (
        <section>
          <h3>Patterns within the lights</h3>
          <div className="bar">
            {hasSet(project, lights, "bar") && <button onClick={() => halves("segments", "bar")}>Strobe bar and colors apart</button>}
            <button onClick={() => halves("outer", "inner")}>Outer and inner zones apart</button>
            <button onClick={() => halves("odd", "even")}>Every 2nd zone apart</button>
          </div>
          <span className="hint">Makes two tracks that do the same until you change one of them.</span>
        </section>
      )}
    </>
  );
}

function Slider({ label, title, value, min = 0, max, step, text, onChange }: { label: string; title?: string; value: number; min?: number; max: number; step: number; text: string; onChange: (value: number, gesture: number) => void }) {
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  return (
    <label className="slider" title={title}><span>{label}</span>
      <input type="range" min={min} max={max} step={step} value={value} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => onChange(e.target.valueAsNumber, gesture.current || newGesture())} /><output>{text}</output></label>
  );
}

/** How a block begins and ends. */
function OverTime({ effect, span }: { effect: Effect; span: number }) {
  const { start, length } = placeOn(effect, span);
  const during: During = placed(effect, {}, span).during!;
  const set = (part: Partial<During>, gesture?: number) => edit([effect.id], (e) => placed(e, part, span), gesture);
  const percent = (value: number) => `${Math.round(value * 100)}%`;
  const count = (value: number) => (value ? beatText(value) : "0");
  return (
    <section>
      <h3>Over time<span className="hint">Beat {beatText(start + 1)} to {beatText(start + length + 1)}</span></h3>
      <Slider label="Fade in" max={length} step={0.25} value={during.fadeIn} text={count(during.fadeIn)} onChange={(fadeIn, g) => set({ fadeIn }, g)} />
      <Slider label="Fade out" max={length} step={0.25} value={during.fadeOut} text={count(during.fadeOut)} onChange={(fadeOut, g) => set({ fadeOut }, g)} />
      <Slider label="At the start" title="How strong it is when it begins" max={1} step={0.05} value={during.from} text={percent(during.from)} onChange={(from, g) => set({ from }, g)} />
      <Slider label="At the end" title="How strong it is when it ends" max={1} step={0.05} value={during.to} text={percent(during.to)} onChange={(to, g) => set({ to }, g)} />
    </section>
  );
}

/** Everything about the open block. */
export function BlockSettings() {
  const work = useWork();
  const selection = useApp((s) => s.selection);
  const block = useBench((s) => s.block);
  const bpm = useTempo(null);
  const [alone, setAlone] = useState(false);
  if (!work) return null;
  const { project, effects, span, tracks } = work;
  const effect = effects.find((e) => e.id === block);
  const frame = (children: ReactNode) => <div className="effects block-settings" tabIndex={-1} onKeyDown={(e) => { if (e.key === "Delete") e.stopPropagation(); }}>{children}</div>;
  const track = tracks.find((t) => t.rows.some((r) => r.lanes.some((l) => l.some((e) => e.id === block))));
  if (!effect || !track) {
    const own = tracks.find((t) => t.lights.length === selection.length && t.lights.every((id) => selection.includes(id)));
    return frame(<Next work={work} track={own} lights={selection} />);
  }
  const { kind } = effect;
  const id = functionOf(kind);
  const functions = functionsOf(project, track.lights);
  const name = titleFor(effect);
  const units = (e: Effect) => castOf(project, e).units.length;
  const save = (part: Partial<Effect>, gesture?: number) => edit([effect.id], () => part, gesture);
  const random = kind.type === "curve" ? kind.random : null;
  const length = random && kind.type === "curve" ? inBeats(kind.duration, bpm) : lengthOf(kind, bpm);
  const setLength = (n: number) => {
    // Lights that are picked at random come as often as before, compared with how long each one lasts.
    if (kind.type === "curve" && random) return save({ kind: { ...kind, duration: { unit: "beats", value: n }, random: { ...random, every: { unit: "beats", value: (inBeats(random.every, bpm) * n) / (length || 1) } } } });
    save({ kind: lasting(kind, n, bpm) });
  };
  const others = track.rows.flatMap((r) => r.lanes.flat()).filter((e) => e.id !== effect.id && !isAimless(e.kind));
  const onPattern = (part: (effect: Effect) => Partial<Effect>, gesture = newGesture()) => {
    const ids = [effect.id, ...(alone ? [] : others.map((e) => e.id))];
    change(effects.map((e) => (ids.includes(e.id) ? { ...e, ...part(e) } : e)), gesture);
  };
  /** A dimmer can pick lights at random by itself, which the other blocks of the track cannot follow. */
  const aimless = isAimless(kind);
  return frame(
    <>
      <header>
        <h3>{name}</h3>
        <span className="hint">{NAMES[id] ?? functions.get(id as never) ?? id} of {nameTrack(project, track.lights)}</span>
      </header>
      {kind.type === "colour" && <ColourSettings key={effect.id} kind={kind} bpm={bpm} onChange={(next, gesture) => save({ kind: next }, gesture)} />}
      {kind.type === "curve" && <section><h3>{id === "dimmer" ? "Brightness" : "Curve"}</h3><CurveSettings key={effect.id} effect={effect} kind={kind} lights={units(effect)} functions={functions} onChange={(part, gesture) => save({ kind: { ...kind, ...part } }, gesture)} /></section>}
      {kind.type === "position" && <section><h3>Movement</h3><PathSettings key={effect.id} effect={effect} kind={kind} lights={units(effect)} onChange={(part, gesture) => save({ kind: { ...kind, ...part } }, gesture)} /></section>}
      {!isStill(kind) && (
        <section>
          <h3>{random ? "Each light lasts" : "One round takes"}</h3>
          <span className="pair"><Choice label="Beats for one round" value={String(ROUNDS.find((n) => Math.abs(n - length) < 0.001) ?? "")} options={ROUNDS.map((n) => [String(n), beatText(n), `${beatText(n)} ${n > 1 ? "beats" : "beat"}`])} onChange={(n) => setLength(Number(n))} /> beats</span>
        </section>
      )}
      {(!aimless || random) && <PatternPicker effect={effect} lights={units(effect)} zoned={hasZones(project, track.lights) && kind.type !== "position"} several={wholeLights(track.lights).length > 1} bpm={bpm} name={name} alone={others.length ? alone : null} onAlone={setAlone} onChange={onPattern} />}
      <OverTime effect={effect} span={span} />
      <MoreSettings effect={effect} lights={track.lights} bpm={bpm} onChange={(part, gesture) => save(part, gesture)} />
    </>,
  );
}
