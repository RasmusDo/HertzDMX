import { type LucideIcon, Move, Palette, Spline } from "lucide-react";
import { type ReactNode, useLayoutEffect, useRef, useState } from "react";
import { controlsOf } from "../attributes";
import { canDim, laserLabel, patternOf } from "../laser";
import { useApp } from "../store";
import type { Attribute, Effect, EffectKind, Fixture, Random, Snapshot, Time } from "../types";
import { steps } from "./pattern";
import { gradient, holdPart, members, pathAt, progress, sample } from "./shapes";

type Type = EffectKind["type"];

export const KINDS: Record<Type, { title: string; icon: LucideIcon; about: string; needs: Attribute[] }> = {
  colour: { title: "Color", icon: Palette, about: "Moves through a list of colors", needs: ["red", "cyan"] },
  curve: { title: "Curve", icon: Spline, about: "Moves the dimmer or any other function up and down", needs: [] },
  position: { title: "Position", icon: Move, about: "Moves pan and tilt along a path", needs: ["pan", "tilt"] },
};

export const START_BPM = 120;
export const useTempo = (master: number | null) => useApp((s) => {
  const beats = s.live?.beats;
  return (beats?.find((b) => b.master === master) ?? beats?.find((b) => b.master === 0))?.bpm ?? START_BPM;
});

const modeOf = (project: Snapshot["project"], light: Fixture) => project.profiles.find((p) => p.id === light.profileId)?.modes[light.mode];

/** The other functions of a laser choose patterns and programs, which a curve would only run through. */
const MOVES_A_LASER = /^(pan|tilt|zoom)2?$/;

/** Functions of the lights that a curve can move, with their names. */
export function functionsOf(project: Snapshot["project"], lights: number[]): Map<Attribute, string> {
  let dims = !lights.length;
  const own = project.fixtures.filter((f) => lights.includes(f.id)).flatMap((f) => {
    const mode = modeOf(project, f);
    if (!mode) return [];
    // Lights without a dimmer can still be dimmed by an effect, but a laser only turns on and off.
    dims ||= !f.limits || canDim(mode);
    if (!f.limits) return controlsOf(mode).map((c) => [c.attribute, c.label] as const);
    const moving = controlsOf(mode).filter((c) => MOVES_A_LASER.test(c.attribute));
    const two = moving.some((c) => patternOf(c) === "B");
    return moving.map((c) => [c.attribute, two ? `${laserLabel(c)} ${patternOf(c)}` : laserLabel(c)] as const);
  });
  return new Map([...(dims ? [["dimmer", "Dimmer"] as const] : []), ...own.filter(([attribute]) => dims || attribute !== "dimmer")]);
}

/** Whether at least one of the lights can show this kind of effect. */
export function canShow(project: Snapshot["project"], lights: number[], type: Type): boolean {
  const { needs } = KINDS[type];
  return project.fixtures.some((f) => lights.includes(f.id) && (!needs.length || modeOf(project, f)?.channels.some((c) => needs.includes(c.attribute))));
}

const SHAPES = { circle: "Circle", eight: "Eight", square: "Square", points: "Custom path" };

export function titleOf(kind: EffectKind, functions: Map<Attribute, string>): string {
  if (kind.type === "colour") return "Color";
  if (kind.type === "curve") {
    const names = kind.curves.map((c) => functions.get(c.attribute) ?? c.attribute).join(" + ");
    return kind.random ? `Random ${names.toLowerCase()}` : names;
  }
  return SHAPES[kind.path.shape.type];
}

/** The size of an element on the screen, for drawings that must stay sharp and undistorted. */
export function useSize<T extends Element>() {
  const element = useRef<T>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry!.contentRect;
      setSize({ width, height });
    });
    observer.observe(element.current!);
    return () => observer.disconnect();
  }, []);
  return { element, ...size };
}

export function Choice<T extends string>({ label, value, options, onChange }: {
  label: string; value: T | null; options: [value: T, text: ReactNode, title: string][]; onChange: (value: T) => void;
}) {
  return (
    <div className="choice" role="group" aria-label={label}>
      {options.map(([option, text, title]) => (
        <button key={option} aria-pressed={option === value} aria-label={typeof text === "object" ? title : undefined} title={title} onClick={() => onChange(option)}>{text}</button>
      ))}
    </div>
  );
}

/** More numbers than this only hide each other. */
const NUMBERED = 32;

/** Marks where every light is right now. The numbers are the steps of the pattern, as on the stage. */
export function Markers({ effect, lights, at }: { effect: Effect; lights: number; at: (x: number) => [x: number, y: number] }) {
  // The live frames only know the effects in the programmer, not those of a step.
  const live = useApp((s) => (s.editing ? undefined : s.live?.effects.find((e) => e.effect === effect.id)));
  const project = useApp((s) => s.show?.project);
  if (!live || !project) return null;
  const random = effect.kind.type === "curve" && effect.kind.random !== null;
  const placed = members(effect, project.groups).flatMap((id) => project.fixtures.filter((f) => f.id === id));
  const { total } = steps(effect.pattern, placed);
  // Lights on the same step are at the same place.
  const count = random ? lights : total;
  const numbered = count <= NUMBERED;
  // The first light is drawn last, so that it stays on top.
  return Array.from({ length: count }, (_, i) => count - 1 - i).map((i) => {
    const place = random ? live.places[i] ?? 1 : progress(effect, live.cycles, i, total);
    if (random && place >= 1) return null;
    const [x, y] = at(place);
    return (
      <g key={i} className="marker" transform={`translate(${x} ${y})`}>
        <circle r={numbered ? 8 : 4} />
        {numbered && <text>{i + 1}</text>}
      </g>
    );
  });
}

const WIDTH = 96;
const HEIGHT = 48;
const EDGE = 6;
const STEPS = 96;
const DOTS = 4;

/** Draws one round of any curve or path. */
export const trace = (at: (x: number) => [number, number], steps = STEPS) =>
  Array.from({ length: steps + 1 }, (_, i) => at(i / steps).map((v) => Math.round(v * 100) / 100).join(" ")).map((p, i) => `${i ? "L" : "M"}${p}`).join("");

/** The lamps in the picture of a random effect, and the order in which they light up. */
const LAMPS = { across: 4, order: [0, 5, 2, 7, 4, 1, 6, 3] };
/** How many lamps still glow in a picture that stands still. */
const TRAIL = 4;

function RandomPreview({ kind, random, beat }: { kind: Extract<EffectKind, { type: "curve" }>; random: Random; beat?: number }) {
  const count = LAMPS.order.length;
  const points = kind.curves[0]?.points ?? [];
  const beats = ({ unit, value }: Time) => (unit === "beats" ? value : (value * START_BPM) / 60000);
  const picks = beat === undefined ? count : beat / (beats(random.every) || 1);
  const trail = beat === undefined ? TRAIL : beats(kind.duration) / (beats(random.every) || 1);
  return (
    <svg className="preview" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden>
      {LAMPS.order.map((turn, i) => {
        const since = (((picks - turn) % count) + count) % count;
        return <circle key={i} className="lamp" cx={15 + (i % LAMPS.across) * 22} cy={i < LAMPS.across ? 14 : 34} r={8} fillOpacity={0.12 + 0.88 * sample(points, Math.min(1, since / (trail || 1)))} />;
      })}
    </svg>
  );
}

/** A small picture of an effect. With `beat`, dots move along it. */
export function Preview({ kind, beat }: { kind: EffectKind; beat?: number }) {
  if (kind.type === "colour") {
    const hold = holdPart(kind, START_BPM);
    const shift = beat === undefined ? 0 : -(beat / kind.colours.length) % 1;
    // Twice as wide as its box, so that it can slide.
    return <span className="preview"><i style={{ background: gradient([...kind.colours, ...kind.colours], hold), translate: `${shift * 50}%` }} /></span>;
  }
  if (kind.type === "curve" && kind.random) return <RandomPreview kind={kind} random={kind.random} beat={beat} />;
  const at = (x: number): [number, number] => {
    if (kind.type === "curve") {
      return [EDGE + x * (WIDTH - 2 * EDGE), HEIGHT - EDGE - sample(kind.curves[0]?.points ?? [], x) * (HEIGHT - 2 * EDGE)];
    }
    const { size } = kind.path;
    const scale = (HEIGHT - 2 * EDGE) / Math.max(size[0], size[1], 0.01);
    const [pan, tilt] = pathAt(kind.path, x);
    return [WIDTH / 2 + pan * scale, HEIGHT / 2 + tilt * scale];
  };
  const line = trace(at);
  const rounds = (beat ?? 0) / (kind.duration.unit === "beats" ? kind.duration.value || 1 : 4);
  return (
    <svg className="preview" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} aria-hidden>
      {kind.type === "curve" && <path className="fill" d={`${line}L${WIDTH - EDGE} ${HEIGHT - EDGE}L${EDGE} ${HEIGHT - EDGE}Z`} />}
      <path d={line} />
      {beat !== undefined && Array.from({ length: DOTS }, (_, i) => {
        const [x, y] = at((((rounds - i / DOTS) % 1) + 1) % 1);
        return <circle key={i} cx={x} cy={y} r={3.5} />;
      })}
    </svg>
  );
}
