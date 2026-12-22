import { type PointerEvent, useRef, useState } from "react";
import { NumberField } from "./fields";
import { type Area, canDim, canTurnOff, seenArea, sentArea } from "./laser";
import { send } from "./store";
import type { Fixture, LaserLimits as Limits, Mode } from "./types";

const percent = (value: number) => `${Math.round(value * 100)}%`;
const DIRECTIONS: [Limits["sizeDirection"], string][] = [
  ["unknown", "Not checked yet"], ["higherIsLarger", "Higher is larger"], ["higherIsSmaller", "Higher is smaller"],
];

/** What the picked lasers never cross. */
export function LaserLimits({ lasers, modes }: { lasers: Fixture[]; modes: Mode[] }) {
  const first = lasers[0]!;
  const limits = first.limits!;
  const change = (part: (laser: Fixture) => Partial<Limits>) => {
    for (const laser of lasers) send({ type: "setLimits", fixtures: [laser.id], limits: { ...laser.limits!, ...part(laser) } });
  };
  return (
    <section className="laser-limits">
      <h3>Laser limits</h3>
      <p className="hint">No scene, effect or controller gets past these. Set them while the beam points at a wall with nobody near it.</p>
      {!modes.every(canTurnOff) && <p className="warning">Hertz does not know how to turn this laser off. Use the switch on the laser.</p>}
      <Slider label="Largest size" value={limits.size} onChange={(size) => change(() => ({ size }))} />
      <label className="bar">
        Size control
        <select value={limits.sizeDirection} onChange={(e) => change(() => ({ sizeDirection: e.target.value as Limits["sizeDirection"] }))}>
          {DIRECTIONS.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
        </select>
      </label>
      {limits.sizeDirection === "unknown" && (
        <p className="hint">Until you choose, the limit holds both ways and the size stays around the middle. Set the largest size to 70%, move Size under Functions and look which way the pattern grows.</p>
      )}
      {modes.some(canDim)
        ? <Slider label="Highest brightness" value={limits.brightness} onChange={(brightness) => change(() => ({ brightness }))} />
        : <p className="warning">This laser has no brightness channel, so it is always at full power when it is on.</p>}
      <div className="area">
        <AreaPad area={seenArea(limits, first.orientation)} onChange={(area) => change((laser) => sentArea(area, laser.orientation))} />
      </div>
      <p className="hint">Drag to draw where the middle of a pattern may be. The pattern itself reaches further, by half its size.</p>
      <label className="check">
        <input type="checkbox" checked={limits.programs} onChange={(e) => { const programs = e.target.checked; change(() => ({ programs })); }} />Allow automatic movement and programs
      </label>
      {limits.programs && <p className="warning">The laser decides the size and position of its own programs. The limits above do not hold for them.</p>}
      <p className="hint">These limits do not replace the key switch, the interlock, an emergency stop or a safe installation. Never point a laser at people. If the DMX signal is lost, the laser itself decides what it does.</p>
    </section>
  );
}

function Slider({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  const [dragged, setDragged] = useState<number | null>(null);
  const drop = () => setDragged(null);
  const shown = dragged ?? value;
  return (
    <label className="limit">
      <span>{label}<output>{percent(shown)}</output></span>
      <input type="range" min={0} max={1} step={0.01} value={shown} onPointerUp={drop} onKeyUp={drop} onBlur={drop}
        onChange={(e) => { setDragged(e.target.valueAsNumber); onChange(e.target.valueAsNumber); }} />
    </label>
  );
}

const SIDES = [["Left", "pan", 0], ["Right", "pan", 1], ["Top", "tilt", 0], ["Bottom", "tilt", 1]] as const;

function AreaPad({ area, onChange }: { area: Area; onChange: (area: Area) => void }) {
  const [drawn, setDrawn] = useState<Area | null>(null);
  const corner = useRef<[number, number]>([0, 0]);
  const { pan, tilt } = drawn ?? area;
  const at = (event: PointerEvent<HTMLDivElement>): [number, number] => {
    const box = event.currentTarget.getBoundingClientRect();
    const part = (value: number) => Math.min(1, Math.max(0, value));
    return [part((event.clientX - box.left) / box.width), part((event.clientY - box.top) / box.height)];
  };
  const span = (a: number, b: number): [number, number] => [Math.min(a, b), Math.max(a, b)];
  const finish = () => {
    // A click without a drag is not an area.
    if (drawn && drawn.pan[1] - drawn.pan[0] > 0.02 && drawn.tilt[1] - drawn.tilt[0] > 0.02) onChange(drawn);
    setDrawn(null);
  };
  return (
    <>
      <div className="pad" title="Drag to draw the area"
        onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); corner.current = at(e); }}
        onPointerMove={(e) => {
          if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
          const [x, y] = at(e);
          setDrawn({ pan: span(corner.current[0], x), tilt: span(corner.current[1], y) });
        }}
        onPointerUp={finish} onPointerCancel={() => setDrawn(null)}>
        <AreaBox area={{ pan, tilt }} />
      </div>
      <div className="sides">
        {SIDES.map(([label, axis, end]) => (
          <label key={label}>
            {label}
            <NumberField label={`${label} side in percent`} value={(axis === "pan" ? pan : tilt)[end] * 100} min={end ? (axis === "pan" ? pan : tilt)[0] * 100 : 0}
              max={end ? 100 : (axis === "pan" ? pan : tilt)[1] * 100}
              onChange={(value) => {
                const [low, high] = area[axis];
                onChange({ ...area, [axis]: end ? [low, value / 100] : [value / 100, high] });
              }} />
          </label>
        ))}
      </div>
    </>
  );
}

/** The allowed area on a position pad. */
export function AreaBox({ area: { pan, tilt } }: { area: Area }) {
  return <b style={{ left: percent(pan[0]), top: percent(tilt[0]), width: percent(pan[1] - pan[0]), height: percent(tilt[1] - tilt[0]) }} />;
}
