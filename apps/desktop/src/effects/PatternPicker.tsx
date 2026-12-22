import { useRef } from "react";
import { NumberField } from "../fields";
import { newGesture } from "../store";
import type { Direction, Effect, Pattern } from "../types";
import { Choice } from "./parts";
import { DIRECTIONS, IN_ORDER, seenPattern, steps } from "./pattern";
import { travel } from "./tracks";

const FULL = 360;
/** Two whole rounds over the lights. */
const MOST_SPREAD = 200;
/** The little lamps in the pictures, and how many shades they have. */
const LAMPS = Array.from({ length: 15 }, (_, i) => ({ id: i + 1, x: i % 5, y: Math.floor(i / 5) }));
const SHADES = 5;

/** Shows the way with lamps that light up from white to dark. */
function Picture({ direction }: { direction: Direction }) {
  const { at, total } = steps({ ...IN_ORDER, direction }, LAMPS);
  return (
    <svg width={48} height={30} viewBox="0 0 48 30" aria-hidden>
      {LAMPS.map(({ id, x, y }, i) => <circle key={id} cx={6 + x * 9} cy={6 + y * 9} r={3.4} className={`shade-${total > 1 ? Math.floor((at[i]! / total) * SHADES) : 0}`} />)}
    </svg>
  );
}

/** Which lights go first, together and last. */
export function PatternPicker({ effect, lights, zoned, bpm, name, alone, onAlone, onChange }: {
  effect: Effect; lights: number; /** Some of the lights have zones. */ zoned: boolean; bpm: number; name: string;
  /** Whether changes are only for this track. null when there is no other. */
  alone: boolean | null; onAlone: (alone: boolean) => void; onChange: (change: (effect: Effect) => Partial<Effect>, gesture?: number) => void;
}) {
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  const pattern = seenPattern(effect);
  const { phase, kind } = effect;
  const random = kind.type === "curve" && !!kind.random;
  const spread = Math.round((Math.abs(phase.spread) / FULL) * 100);
  const backwards = phase.spread < 0;
  const set = (part: Partial<Pattern>) => onChange((e) => travel(e, part, lights, bpm));
  const setSpread = (percent: number, back = backwards, id?: number) => onChange(({ phase: old }) => ({ phase: { ...old, spread: (percent * FULL * (back ? -1 : 1)) / 100 } }), id);
  const together = pattern.direction === "together" || random;
  return (
    <section className="pattern">
      <div className="bar">
        <h3>3. How it moves across the lights</h3>
        <span className="space" />
        {alone !== null && (
          <Choice label="What this is for" value={alone ? "own" : "all"} onChange={(value) => onAlone(value === "own")}
            options={[["all", "Same for everything", "All tracks move across the lights in the same way"], ["own", `Only ${name}`, `The other tracks keep their own way`]]} />
        )}
      </div>
      <div className="directions" role="group" aria-label="Direction">
        {DIRECTIONS.map(([direction, label]) => (
          <button key={direction} aria-pressed={pattern.direction === direction} title={direction === "picked" ? "In the order you selected the lights" : direction === "random" && kind.type === "curve" ? "Other lights every time" : undefined}
            onClick={() => set({ direction })}><Picture direction={direction} />{label}</button>
        ))}
      </div>
      {zoned && pattern.direction !== "together" && (
        <label className="check" title="Each segment or pixel takes a step of its own. Without this, all of one light does the same.">
          <input type="checkbox" checked={effect.zones} onChange={(e) => onChange(() => ({ zones: e.target.checked }))} />Run across the zones of each light
        </label>
      )}
      {!together && (
        <div className="bar wide">
          <span className="pair" title="How many steps next to each other do the same">Steps together
            <Choice label="Steps together" value={String(pattern.together)} options={["1", "2", "3", "4"].map((n) => [n, n, n === "1" ? "Every step for itself" : `${n} steps do the same`])} onChange={(n) => set({ together: Number(n) })} /></span>
          <span className="pair" title="After so many steps the next lights begin again from the first">Start over every
            <Choice label="Start over after" value={String(pattern.repeat)} onChange={(n) => set({ repeat: Number(n) })}
              options={[["2", "2", "Every 2 steps"], ["3", "3", "Every 3 steps"], ["4", "4", "Every 4 steps"], ["8", "8", "Every 8 steps"], ["0", "Never", "Goes over all lights once"]]} /></span>
          <label className="check" title="The second half runs back over the first"><input type="checkbox" checked={pattern.mirror} onChange={(e) => set({ mirror: e.target.checked })} />Mirror</label>
          <label className="check" title="The last lights go first"><input type="checkbox" checked={backwards} onChange={(e) => setSpread(spread || 100, e.target.checked)} />Backwards</label>
          <label className="pair" title="How much of one round the lights spread over">Spread
            <input type="range" aria-label="Spread" min={5} max={MOST_SPREAD} step={5} value={spread} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => setSpread(e.target.valueAsNumber, backwards, gesture.current)} />
            <NumberField label="Spread in percent" value={spread} min={1} max={1000} onChange={(value) => setSpread(value)} />%</label>
        </div>
      )}
    </section>
  );
}
