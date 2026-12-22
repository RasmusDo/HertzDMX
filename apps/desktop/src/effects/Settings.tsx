import { ArrowLeft, ArrowRight } from "lucide-react";
import { useRef } from "react";
import { NumberField, TimeField } from "../fields";
import { MasterChoice } from "../Masters";
import { newGesture } from "../store";
import type { Effect, EffectKind, Time } from "../types";
import type { Change } from "./draft";
import { Choice, useTempo } from "./parts";
import { between, holdPart, round, stretch } from "./shapes";

const BEATS = [1, 2, 4, 8, 16];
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

  return (
    <div className="settings">
      <section>
        <h3>
          Timing<span className="space" />
          {kind.type === "curve" && <label className="check" title="Without this, the curve plays once"><input type="checkbox" checked={kind.loop} onChange={(e) => change({ loop: e.target.checked })} />Repeat</label>}
        </h3>
        {kind.type === "colour" ? (
          <>
            <ColourTiming kind={kind} bpm={bpm} onChange={change} />
            <div className="bar">
              <button title="Takes half as long" onClick={() => change(stretch(kind, 0.5))}>Faster ×2</button>
              <button title="Takes twice as long" onClick={() => change(stretch(kind, 2))}>Slower ÷2</button>
            </div>
          </>
        ) : (
          <>
            <div className="fields"><span>One round</span><TimeField label="One round" value={kind.duration} onChange={(duration) => change({ duration })} /></div>
            <Choice label="Beats in one round" value={kind.duration.unit === "beats" ? String(kind.duration.value) : null}
              options={BEATS.map((n) => [String(n), n, `One round in ${n} ${n === 1 ? "beat" : "beats"}`])} onChange={(n) => change({ duration: { unit: "beats", value: Number(n) } })} />
          </>
        )}
        <MasterChoice type="beat" value={effect.beatMaster} onChange={(beatMaster) => onChange({ beatMaster })} />
        <MasterChoice type="speed" value={effect.speedMaster} onChange={(speedMaster) => onChange({ speedMaster })} />
      </section>
      <section>
        <h3>Spread over the lights</h3>
        <div className="bar slide">
          <input type="range" aria-label="Spread" title="How far the last light runs behind the first" min={0} max={MOST_SPREAD} step={15} value={amount} disabled={lights < 2}
            onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => spread(e.target.valueAsNumber, backwards, gesture.current)} />
          <NumberField label="Spread in degrees" value={amount} min={0} max={3600} onChange={(value) => spread(value)} /><span className="hint">°</span>
        </div>
        <div className="bar">
          <Choice label="Ready-made spread" value={[0, 180, 360].includes(amount) ? String(amount) : null} onChange={(value) => spread(Number(value))}
            options={[["0", "None", "All lights move together"], ["180", "Half", "Half a round over all lights"], ["360", "Full", "One whole round over all lights"]]} />
          <Choice label="Direction" value={amount ? (backwards ? "back" : "on") : null} onChange={(way) => spread(amount || 360, way === "back")}
            options={[["on", <ArrowRight key="i" size={14} />, "From the first light to the last"], ["back", <ArrowLeft key="i" size={14} />, "From the last light to the first"]]} />
        </div>
        <div className="fields"><span title="Lets this effect run behind another one">Start later</span>
          <NumberField label="Start later, in degrees" value={phase.start} min={-360} max={360} onChange={(start) => onChange({ phase: { ...phase, start } })} /><span className="hint">°</span></div>
      </section>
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

function ColourTiming({ kind, bpm, onChange }: { kind: Extract<EffectKind, { type: "colour" }>; bpm: number; onChange: (part: { delay?: Time; fade?: Time }) => void }) {
  const hold = holdPart(kind, bpm);
  // Keeps the length of each color when only the way it changes is chosen.
  const { unit } = kind.fade.value ? kind.fade : kind.delay;
  const inUnit = (time: Time) => (time.unit === unit ? time.value : unit === "ms" ? (time.value * 60000) / bpm : (time.value * bpm) / 60000);
  const length = inUnit(kind.delay) + inUnit(kind.fade) || (unit === "ms" ? 1000 : 1);
  const split = (part: number) => onChange({ delay: { unit, value: round(length * part) }, fade: { unit, value: round(length * (1 - part)) } });
  return (
    <>
      <Choice label="How colors change" value={hold === 1 ? "1" : hold === 0 ? "0" : hold === 0.5 ? "0.5" : null} onChange={(part) => split(Number(part))}
        options={[["1", "Jump", "Each color stays, then jumps to the next"], ["0.5", "Half", "Each color stays half of its time, then fades"], ["0", "Fade", "Colors fade all the time"]]} />
      <div className="fields">
        <span>Hold</span><TimeField label="Hold" value={kind.delay} onChange={(delay) => onChange({ delay })} />
        <span>Fade</span><TimeField label="Fade" value={kind.fade} onChange={(fade) => onChange({ fade })} />
      </div>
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
