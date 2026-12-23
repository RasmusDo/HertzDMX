import { useRef } from "react";
import { NumberField } from "../fields";
import { newGesture } from "../store";
import type { Direction, Effect, Inside, Pattern, Turns } from "../types";
import { zoneId } from "../zones";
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

type Zones = "lights" | "inside" | "stage";
const ZONES: [Zones, string, string][] = [
  ["lights", "Whole lights", "All of one light does the same"],
  ["inside", "In each light", "Every light runs the pattern through its own zones"],
  ["stage", "One picture", "The pattern runs over all zones on the stage, as if they were one large light"],
];
/** Two lights with six zones each. */
const TWO = [1, 2].flatMap((light) => Array.from({ length: 6 }, (_, i) => ({ id: zoneId(light, i + 1), x: (light - 1) * 7.6 + i, y: 0 })));

function ZonesPicture({ zones }: { zones: Zones }) {
  const { part } = steps({ ...IN_ORDER, direction: "right", ...(zones === "inside" ? { inside: INSIDE } : {}) }, zones === "lights" ? [{ id: 1, x: 0, y: 0 }, { id: 2, x: 7.6, y: 0 }] : TWO);
  return (
    <svg width={86} height={16} viewBox="0 0 86 16" aria-hidden>
      {TWO.map(({ id, x }, i) => <rect key={id} x={3 + x * 6.2} y={3} width={5.2} height={10} rx={1} className={`shade-${Math.min(SHADES - 1, Math.floor(part[zones === "lights" ? Math.floor(i / 6) : i]! * SHADES))}`} />)}
    </svg>
  );
}
const INSIDE: Inside = { order: "right", offset: 0, alternate: false };
const zonesOfEffect = ({ zones, pattern }: Effect): Zones => (!zones ? "lights" : pattern.inside ? "inside" : "stage");
const TURNS: [Turns, string, string][] = [
  ["onward", "Go on", "The next round follows at once"], ["backAndForth", "Run back", "Every second round runs the other way"], ["startOver", "Start over", "Lights that had their turn wait for the next round, so that a row fills up"],
];

/** Which lights and zones go first, together and last. */
export function PatternPicker({ effect, lights, zoned, several, bpm, name, alone, onAlone, onChange }: {
  effect: Effect; lights: number; /** Some of the lights have zones. */ zoned: boolean; /** There is more than one light. */ several: boolean; bpm: number; name: string;
  /** Whether changes are only for this block. null when there is no other. */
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
  const zones = zonesOfEffect(effect);
  const { inside } = effect.pattern;
  const setZones = (next: Zones) => onChange(({ pattern: old }) => ({ zones: next !== "lights", pattern: { ...old, inside: next === "inside" ? old.inside ?? INSIDE : undefined } }));
  const within = (part: Partial<Inside>, id?: number) => onChange(({ pattern: old }) => (old.inside ? { pattern: { ...old, inside: { ...old.inside, ...part } } } : {}), id);
  return (
    <section className="pattern">
      <div className="bar">
        <h3>Pattern over the stage</h3>
        <span className="space" />
        {alone !== null && (
          <Choice label="What this is for" value={alone ? "own" : "all"} onChange={(value) => onAlone(value === "own")}
            options={[["all", "Whole track", "Everything on this track moves over the lights in the same way"], ["own", "Only this", `Changes ${name} alone`]]} />
        )}
      </div>
      {zoned && (
        <div className="directions wide" role="group" aria-label="Zones">
          {ZONES.map(([value, label, title]) => (
            <button key={value} aria-pressed={zones === value} title={title} onClick={() => setZones(value)}><ZonesPicture zones={value} />{label}</button>
          ))}
        </div>
      )}
      <div className="directions" role="group" aria-label="Direction">
        {DIRECTIONS.map(([direction, label]) => (
          <button key={direction} aria-pressed={pattern.direction === direction} title={direction === "picked" ? "In the order you selected the lights" : direction === "random" && kind.type === "curve" ? "Other lights every time" : undefined}
            onClick={() => set({ direction })}><Picture direction={direction} />{label}</button>
        ))}
      </div>
      {!together && (
        <div className="bar wide">
          <span className="pair" title="How many steps next to each other do the same">Steps together
            <Choice label="Steps together" value={String(pattern.together)} options={["1", "2", "3", "4"].map((n) => [n, n, n === "1" ? "Every step for itself" : `${n} steps do the same`])} onChange={(n) => set({ together: Number(n) })} /></span>
          <span className="pair" title="After so many steps the next lights begin again from the first">Start over every
            <Choice label="Start over after" value={String(pattern.repeat)} onChange={(n) => set({ repeat: Number(n) })}
              options={[["2", "2", "Every 2 steps"], ["3", "3", "Every 3 steps"], ["4", "4", "Every 4 steps"], ["8", "8", "Every 8 steps"], ["0", "Never", "Goes over all lights once"]]} /></span>
          <span className="pair">After a round <Choice label="After a round" value={pattern.turns ?? "onward"} options={TURNS} onChange={(turns) => set({ turns: turns === "onward" ? undefined : turns })} /></span>
          <label className="check" title="The second half runs back over the first"><input type="checkbox" checked={pattern.mirror} onChange={(e) => set({ mirror: e.target.checked })} />Mirror</label>
          <label className="check" title="The last lights go first"><input type="checkbox" checked={backwards} onChange={(e) => setSpread(spread || 100, e.target.checked)} />Backwards</label>
          <label className="pair" title="How much of one round the lights spread over">Spread
            <input type="range" aria-label="Spread" min={5} max={MOST_SPREAD} step={5} value={spread} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => setSpread(e.target.valueAsNumber, backwards, gesture.current)} />
            <NumberField label="Spread in percent" value={spread} min={1} max={1000} onChange={(value) => setSpread(value)} />%</label>
          {zones === "inside" && several && inside && (
            <>
              <label className="pair" title="How much later each light starts than the one before. At 0 all of them are in step.">Later per light
                <input type="range" aria-label="Later per light" min={0} max={FULL} step={15} value={inside.offset} onPointerDown={begin} onKeyDown={(e) => { if (!e.repeat) begin(); }} onChange={(e) => within({ offset: e.target.valueAsNumber }, gesture.current)} /></label>
              <label className="check" title="Every second light runs through its zones backwards"><input type="checkbox" checked={inside.alternate} onChange={(e) => within({ alternate: e.target.checked })} />Every 2nd light the other way</label>
            </>
          )}
        </div>
      )}
    </section>
  );
}
