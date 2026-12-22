import { ArrowLeft, ArrowRight } from "lucide-react";
import { useRef } from "react";
import { NumberField, TimeField } from "../fields";
import { MasterChoice } from "../Masters";
import { newGesture } from "../store";
import type { Effect, EffectKind, Random, Time } from "../types";
import type { Change } from "./draft";
import { Choice, useTempo } from "./parts";
import { between, colourRound, colourTimes, holdPart, round } from "./shapes";

const BEATS = [1, 2, 4, 8, 16];
const ORDERS: [value: string, text: string, title: string][] = [
  ["together", "Together", "All lights do the same at the same time"],
  ["turns", "In turn", "The lights follow each other"],
  ["random", "Random", "Other lights are picked every time"],
];
const MOST_SPREAD = 720;
const BLENDS: [Extract<EffectKind, { type: "curve" }>["blend"], string, string][] = [
  ["replace", "Replace", "The curve decides the value alone"],
  ["highest", "Highest", "The higher of the curve and the value below wins"],
  ["relative", "Around", "Swings around the value below. 50% on the curve leaves it unchanged."],
];

/** Timing, spread and mixing, which work the same way for every kind of effect. */
export function Settings({ effect, lights, onChange }: { effect: Effect; lights: number; onChange: Change }) {
  const gesture = useRef(0);
  const bpm = useTempo(effect.beatMaster);
  const { kind, phase } = effect;
  const change = (part: Partial<EffectKind>) => onChange({ kind: { ...kind, ...part } as EffectKind });
  const amount = Math.abs(phase.spread);
  const backwards = phase.spread < 0;
  const spread = (value: number, back = backwards, id?: number) => onChange({ phase: { ...phase, spread: back && value ? -value : value } }, id);
  const begin = () => { gesture.current = newGesture(); };
  const random = kind.type === "curve" ? kind.random : null;
  const order = random ? "random" : amount ? "turns" : "together";
  const setOrder = (next: string) => {
    if (next === order) return;
    const { unit, value } = kind.type === "colour" ? colourRound(kind, bpm) : kind.duration;
    // As many lights start in one round as before.
    const every = { unit, value: round(value / Math.max(1, lights)) };
    onChange({
      phase: next === "random" ? phase : { ...phase, spread: next === "turns" ? phase.spread || 360 : 0 },
      kind: kind.type === "curve" ? { ...kind, random: next === "random" ? { every, lights: 1 } : null } : kind,
    });
  };

  return (
    <div className="settings">
      <section>
        <h3>Order of the lights</h3>
        <Choice label="Order of the lights" value={order} options={ORDERS.slice(0, kind.type === "curve" ? 3 : 2)} onChange={setOrder} />
      </section>
      <section>
        <h3>
          Timing<span className="space" />
          {kind.type === "curve" && !random && <label className="check" title="Without this, the curve plays once"><input type="checkbox" checked={kind.loop} onChange={(e) => change({ loop: e.target.checked })} />Repeat</label>}
        </h3>
        {kind.type === "curve" && random
          ? <RandomTiming random={random} duration={kind.duration} lights={lights} onChange={change} />
          : <Round value={kind.type === "colour" ? colourRound(kind, bpm) : kind.duration}
              onChange={(time) => change(kind.type === "colour" ? colourTimes(time, kind.colours.length, holdPart(kind, bpm)) : { duration: time })} />}
        {kind.type === "colour" && <ColourChange kind={kind} bpm={bpm} onChange={change} />}
        {!random && (
          <div className="fields"><span title="Lets this effect run behind another one">Start later</span>
            <NumberField label="Start later, in degrees" value={phase.start} min={-360} max={360} onChange={(start) => onChange({ phase: { ...phase, start } })} /><span className="hint">°</span></div>
        )}
        <MasterChoice type="beat" value={effect.beatMaster} onChange={(beatMaster) => onChange({ beatMaster })} />
        <MasterChoice type="speed" value={effect.speedMaster} onChange={(speedMaster) => onChange({ speedMaster })} />
      </section>
      {order === "turns" && (
        <section>
          <h3>Spread over the lights</h3>
          <div className="bar slide">
            <input type="range" aria-label="Spread" title="How far the last light runs behind the first" min={15} max={MOST_SPREAD} step={15} value={amount} disabled={lights < 2}
              onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => spread(e.target.valueAsNumber, backwards, gesture.current)} />
            <NumberField label="Spread in degrees" value={amount} min={0} max={3600} onChange={(value) => spread(value)} /><span className="hint">°</span>
          </div>
          <div className="bar">
            <Choice label="Ready-made spread" value={[180, 360].includes(amount) ? String(amount) : null} onChange={(value) => spread(Number(value))}
              options={[["180", "Half", "Half a round over all lights"], ["360", "Full", "One whole round over all lights"]]} />
            <Choice label="Direction" value={backwards ? "back" : "on"} onChange={(way) => spread(amount, way === "back")}
              options={[["on", <ArrowRight key="i" size={14} />, "From the first light to the last"], ["back", <ArrowLeft key="i" size={14} />, "From the last light to the first"]]} />
          </div>
        </section>
      )}
      {kind.type === "curve" && (
        <section>
          <h3>Values</h3>
          <Heights kind={kind} onChange={change} />
          <Choice label="How the curve mixes with the value below" value={kind.blend} options={BLENDS} onChange={(blend) => change({ blend })} />
        </section>
      )}
    </div>
  );
}

/** Speed, fade and how many lights, for an effect that picks lights by itself. */
function RandomTiming({ random, duration, lights, onChange }: {
  random: Random; duration: Time; lights: number; onChange: (part: { random?: Random; duration?: Time }) => void;
}) {
  return (
    <>
      <div className="fields">
        <span title="How soon other lights start">Next after</span><TimeField label="Next lights after" value={random.every} onChange={(every) => onChange({ random: { ...random, every } })} />
        <span title="How long each light takes to play the curve once">Fade</span><TimeField label="Fade of each light" value={duration} onChange={(value) => onChange({ duration: value })} />
      </div>
      <div className="fields">
        <span title="How many lights start together">Lights at once</span>
        <NumberField label="Lights at once" value={random.lights} min={1} max={Math.max(1, lights)} onChange={(count) => onChange({ random: { ...random, lights: Math.round(count) } })} />
        <span className="hint">of {lights}</span>
      </div>
    </>
  );
}

/** How long an effect takes before it starts over, the same for every kind of effect. */
function Round({ value, onChange }: { value: Time; onChange: (value: Time) => void }) {
  const beats = value.unit === "beats" ? BEATS.find((n) => Math.abs(n - value.value) < 0.001) : undefined;
  return (
    <>
      <div className="fields"><span>One round</span><TimeField label="One round" value={value} onChange={onChange} /></div>
      <Choice label="Beats in one round" value={beats ? String(beats) : null}
        options={BEATS.map((n) => [String(n), n, `One round in ${n} ${n === 1 ? "beat" : "beats"}`])} onChange={(n) => onChange({ unit: "beats", value: Number(n) })} />
    </>
  );
}

/** Whether colors jump or fade. The round stays as long as it is. */
function ColourChange({ kind, bpm, onChange }: { kind: Extract<EffectKind, { type: "colour" }>; bpm: number; onChange: (part: { delay: Time; fade: Time }) => void }) {
  const fading = Math.round((1 - holdPart(kind, bpm)) * 100);
  const setFading = (percent: number) => onChange(colourTimes(colourRound(kind, bpm), kind.colours.length, 1 - percent / 100));
  return (
    <>
      <Choice label="How colors change" value={String(fading)} onChange={(percent) => setFading(Number(percent))}
        options={[["0", "Jump", "Each color stays, then jumps to the next"], ["50", "Half", "Each color stays half of its time, then fades"], ["100", "Fade", "Colors fade all the time"]]} />
      <div className="fields"><span title="The part of each color's time that it fades to the next">Fading</span>
        <NumberField label="Fading, in percent" value={fading} min={0} max={100} onChange={setFading} /><span className="hint">%</span></div>
    </>
  );
}

/** The lowest and highest value that the curves reach. */
function Heights({ kind, onChange }: { kind: Extract<EffectKind, { type: "curve" }>; onChange: (part: Partial<EffectKind>) => void }) {
  const heights = kind.curves.flatMap((c) => c.points.map((p) => p.y));
  const [low, high] = [Math.min(...heights) * 100, Math.max(...heights) * 100];
  const fit = (from: number, to: number) => onChange({ curves: kind.curves.map((c) => ({ ...c, points: between(c.points, from / 100, to / 100) })) });
  return (
    <div className="bar">
      <span>From</span><NumberField label="Lowest, in percent" value={low} min={0} max={Math.max(0, high - 1)} onChange={(value) => fit(value, high)} />
      <span>to</span><NumberField label="Highest, in percent" value={high} min={Math.min(100, low + 1)} max={100} onChange={(value) => fit(low, value)} /><span className="hint">%</span>
    </div>
  );
}
