import { Plus, Trash2 } from "lucide-react";
import { useRef } from "react";
import { controlsOf } from "./attributes";
import { NumberField, TimeField } from "./fields";
import { MasterChoice } from "./Masters";
import { newGesture, send, useApp } from "./store";
import type { Attribute, Curve, Effect, EffectKind } from "./types";

const TITLES: [EffectKind["type"], string][] = [["colour", "Color"], ["curve", "Curve"], ["position", "Position"]];

const toHex = (colour: number[]) => `#${colour.map((c) => Math.round(c * 255).toString(16).padStart(2, "0")).join("")}`;
const fromHex = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255) as [number, number, number];

/** What lights need for this effect to show. */
const NEEDS: Record<EffectKind["type"], Attribute[]> = { colour: ["red", "cyan"], curve: [], position: ["pan", "tilt"] };

/** Which function a curve moves, and between which values. */
function CurveTarget({ effect, curve, onChange }: { effect: Effect; curve: Curve; onChange: (curve: Curve) => void }) {
  const project = useApp((s) => s.show?.project);
  const lights = project?.fixtures.filter((f) => effect.fixtures.includes(f.id)) ?? [];
  const controls = new Map(lights.flatMap((f) => {
    const mode = project?.profiles.find((p) => p.id === f.profileId)?.modes[f.mode];
    return (mode ? controlsOf(mode) : []).map((c) => [c.attribute, c.label] as const);
  }));
  // Lights without a dimmer can still be dimmed by an effect.
  if (!controls.has("dimmer")) controls.set("dimmer", "Dimmer");
  const heights = curve.points.map((p) => p.y);
  const low = Math.min(...heights);
  const high = Math.max(...heights);
  const stretch = (to: [number, number]) => onChange({
    ...curve, points: curve.points.map((p) => ({ ...p, y: high === low ? to[1] : to[0] + ((p.y - low) / (high - low)) * (to[1] - to[0]) })),
  });
  return (
    <>
      <select aria-label="Function" value={curve.attribute} onChange={(e) => onChange({ ...curve, attribute: e.target.value as Attribute })}>
        {[...controls].map(([attribute, label]) => <option key={attribute} value={attribute}>{label}</option>)}
      </select>
      <span className="hint">from</span>
      <NumberField label="Lowest, in percent" value={low * 100} min={0} max={Math.max(0, high * 100 - 1)} onChange={(v) => stretch([v / 100, high])} />
      <span className="hint">to</span>
      <NumberField label="Highest, in percent" value={high * 100} min={Math.min(100, low * 100 + 1)} max={100} onChange={(v) => stretch([low, v / 100])} />
      <span className="hint">%</span>
    </>
  );
}

function Editor({ effect }: { effect: Effect }) {
  const gesture = useRef(0);
  const { kind } = effect;
  const save = (part: Partial<Effect>, id = newGesture()) => send({ type: "saveEffect", effect: { ...effect, ...part }, gesture: id });
  const change = (part: Partial<EffectKind>, id?: number) => save({ kind: { ...kind, ...part } as EffectKind }, id);
  const count = effect.fixtures.length;
  return (
    <section className="effect">
      <div className="bar">
        {kind.type !== "curve" && <strong>{TITLES.find(([t]) => t === kind.type)?.[1]}</strong>}
        {kind.type === "curve" && kind.curves.map((curve, i) => (
          <CurveTarget key={i} effect={effect} curve={curve} onChange={(next) => change({ curves: kind.curves.map((c, at) => (at === i ? next : c)) })} />
        ))}
        <span className="hint">{count} {count === 1 ? "light" : "lights"}</span>
        <span className="space" />
        <button aria-label="Remove effect" title="Remove" onClick={() => send({ type: "deleteEffect", effect: effect.id })}><Trash2 size={12} /></button>
      </div>
      {kind.type === "colour" ? (
        <>
          <div className="bar swatches">
            {kind.colours.map((colour, i) => (
              <input key={i} type="color" aria-label={`Color ${i + 1}`} title="Alt-click removes the color" value={toHex(colour)}
                onClick={(e) => {
                  if (!e.altKey) return;
                  e.preventDefault();
                  if (kind.colours.length > 1) change({ colours: kind.colours.filter((_, at) => at !== i) });
                }}
                onFocus={() => { gesture.current = newGesture(); }}
                onChange={(e) => change({ colours: kind.colours.map((c, at) => (at === i ? fromHex(e.target.value) : c)) }, gesture.current)} />
            ))}
            <button aria-label="Add color" onClick={() => change({ colours: [...kind.colours, [1, 1, 1]] })}><Plus size={12} /></button>
          </div>
          <div className="bar">
            <span className="hint">Hold</span><TimeField label="Hold" value={kind.delay} onChange={(delay) => change({ delay })} />
            <span className="hint">Fade</span><TimeField label="Fade" value={kind.fade} onChange={(fade) => change({ fade })} />
          </div>
        </>
      ) : (
        <div className="bar">
          <span className="hint">One round</span><TimeField label="One round" value={kind.duration} onChange={(duration) => change({ duration })} />
          {kind.type === "position" && (
            <>
              <span className="hint">Size</span>
              <NumberField label="Size, in percent" value={kind.path.size[0] * 100} min={0} max={100}
                onChange={(size) => change({ path: { ...kind.path, size: [size / 100, size / 100] } })} />
              <span className="hint">%</span>
            </>
          )}
        </div>
      )}
      <label className="spread" title="0 moves all lights together. 360 spreads one round over them.">
        Spread
        <input type="range" min={0} max={360} step={5} value={effect.phase.spread}
          onPointerDown={() => { gesture.current = newGesture(); }} onKeyDown={(e) => { if (!e.repeat) gesture.current = newGesture(); }}
          onChange={(e) => save({ phase: { ...effect.phase, spread: e.target.valueAsNumber } }, gesture.current)} />
        <output>{Math.round(effect.phase.spread)}°</output>
      </label>
      <div className="bar">
        <MasterChoice type="beat" value={effect.beatMaster} onChange={(beatMaster) => save({ beatMaster })} />
        <MasterChoice type="speed" value={effect.speedMaster} onChange={(speedMaster) => save({ speedMaster })} />
      </div>
    </section>
  );
}

export function Effects() {
  const show = useApp((s) => s.show);
  const templates = useApp((s) => s.templates);
  const selection = useApp((s) => s.selection);
  if (!show) return null;
  const has = (type: EffectKind["type"]) =>
    !NEEDS[type].length ? selection.length > 0 : show.project.fixtures.some((f) => selection.includes(f.id) &&
      show.project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode]?.channels.some((c) => NEEDS[type].includes(c.attribute)));
  const add = (kind: EffectKind) => send({
    type: "saveEffect",
    effect: { id: 0, fixtures: selection, groups: [], phase: { start: 0, spread: selection.length > 1 ? 360 : 0 }, beatMaster: null, speedMaster: null, kind },
  });
  return (
    <div className="panel effects">
      {!selection.length && <p className="hint">Select lights, then choose an effect.</p>}
      {TITLES.map(([type, title]) => (
        <div className="templates" key={type}>
          <span className="hint">{title}</span>
          {templates.filter((t) => t.kind.type === type).map((t) => (
            <button key={t.name} disabled={!has(type)} onClick={() => add(t.kind)}>{t.name.replace("Colour", "Color")}</button>
          ))}
        </div>
      ))}
      {show.programmerEffects.length > 0 && <h3>In the programmer</h3>}
      {show.programmerEffects.map((e) => <Editor key={e.id} effect={e} />)}
    </div>
  );
}
