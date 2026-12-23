import { useEffect, useRef } from "react";
import { layoutOf, lightOf, modeOf, type Place, zoneOf } from "../zones";
import type { Effect, Snapshot } from "../types";
import { functionOf, placeOn, type Track } from "./blocks";
import { castOf } from "./cast";
import { playerOf, strengthAt } from "./play";
import { useSize } from "./parts";
import { type Rgb, textOf, toHex } from "./shapes";

type Project = Snapshot["project"];

/** More lights and zones than this cannot be told apart in a row. */
const MOST_ROWS = 18;
const MOST_COLUMNS = 640;
/** How dark a light that is off looks, so that a block can still be seen. */
const FLOOR = 14;
const WHITE: Rgb = [0.93, 0.95, 0.94];

type Shade = (unit: number, column: number) => Rgb;

/** Draws one row of pixels for each light or zone, and one column for each moment. */
function pixels(columns: number, rows: number, at: Shade): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [Math.max(1, columns), Math.max(1, rows)];
  const context = canvas.getContext("2d")!;
  const image = context.createImageData(canvas.width, canvas.height);
  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < columns; x++) {
      const colour = at(y, x);
      const i = (y * columns + x) * 4;
      for (let c = 0; c < 3; c++) image.data[i + c] = FLOOR + (255 - FLOOR) * colour[c]!;
      image.data[i + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  return canvas;
}

/** Picks lights evenly when there are too many, in the order of the pattern. */
const chosen = (order: number[]) => {
  const rows = Math.min(MOST_ROWS, order.length);
  return Array.from({ length: rows }, (_, y) => order[Math.floor((y * order.length) / rows)]!);
};

const across = (width: number, beats: number) => Math.max(1, Math.round(Math.min(MOST_COLUMNS, Math.max(width / 2, beats * 16))));

/** What a block does, as wide as it is long. */
function drawBlock(canvas: HTMLCanvasElement, project: Project, effect: Effect, span: number, bpm: number, width: number, height: number) {
  const { length } = placeOn(effect, span);
  const { units, closeness } = castOf(project, effect);
  const context = clean(canvas, width, height);
  if (!units.length) return;
  const player = playerOf(effect, units, closeness, bpm);
  const id = functionOf(effect.kind);
  const strength = (beat: number) => strengthAt(effect, beat) ?? 0;
  if (id === "dimmer" || id === "colour") {
    const order = units.map((_, i) => i);
    // The way through each light is easier to see with its zones next to each other.
    if (!effect.pattern.inside) sortByPlace(order, units, effect);
    const rows = chosen(order);
    const columns = across(width, length);
    const lit = (unit: number, beat: number): Rgb => (id === "dimmer" ? (WHITE.map((c) => c * player.value(unit, beat)) as Rgb) : player.colour(unit, beat));
    const picture = pixels(columns, rows.length, (y, x) => { const beat = ((x + 0.5) / columns) * length; const s = strength(beat); return lit(rows[y]!, beat).map((c) => c * s) as Rgb; });
    context.imageSmoothingEnabled = false;
    context.drawImage(picture, 0, 0, width, height);
    return;
  }
  const line = (at: (beat: number) => number, colour: string) => {
    context.strokeStyle = colour;
    context.lineWidth = 2;
    context.lineJoin = "round";
    context.beginPath();
    for (let x = 0; x <= width; x++) { const beat = (x / width) * length * 0.99999; context.lineTo(x, height - 5 - at(beat) * (height - 12)); }
    context.stroke();
  };
  if (id === "position") {
    const reach = effect.kind.type === "position" ? Math.max(...effect.kind.path.size, 0.01) : 1;
    const axis = (i: 0 | 1) => (beat: number) => 0.5 + (player.place(0, beat)[i] / reach) * strength(beat);
    line(axis(1), "#7d8a86");
    line(axis(0), "#4fd183");
  } else line((beat) => player.value(0, beat) * strength(beat), "#f2c063");
}

/** From left to right, so that a wave over the stage looks like one. */
function sortByPlace(order: number[], units: Place[], effect: Effect) {
  if (effect.phase.spread) order.sort((a, b) => units[a]!.x - units[b]!.x || units[a]!.y - units[b]!.y);
}

/** What the lights of a track show, with all of its rows together. */
function drawTrack(canvas: HTMLCanvasElement, project: Project, track: Track, span: number, bpm: number, width: number, height: number) {
  const context = clean(canvas, width, height);
  const effects = track.rows.filter((r) => r.id === "dimmer" || r.id === "colour").flatMap((r) => r.lanes.flat().map((effect) => {
    const { units, closeness } = castOf(project, effect);
    return { effect, dims: r.id === "dimmer", start: placeOn(effect, span).start, units: new Map(units.map((u, i) => [u.id, i])), player: playerOf(effect, units, closeness, bpm) };
  }));
  if (!effects.length) return;
  const most = effects.reduce((a, b) => (b.units.size > a.units.size ? b : a));
  const rows = chosen([...most.units.keys()]);
  const dimmed = effects.some((e) => e.dims);
  const columns = across(width, span);
  const picture = pixels(columns, rows.length, (y, x) => {
    const beat = ((x + 0.5) / columns) * span;
    let level = dimmed ? 0 : 1;
    let colour = WHITE;
    for (const { effect, dims, start, units, player } of effects) {
      const unit = units.get(rows[y]!) ?? units.get(lightOf(rows[y]!));
      const strength = unit === undefined ? null : strengthAt(effect, beat - start);
      if (unit === undefined || strength === null) continue;
      if (dims) { const value = player.value(unit, beat - start) * strength; level = effect.kind.type === "curve" && effect.kind.blend === "highest" ? Math.max(level, value) : value; }
      else { const next = player.colour(unit, beat - start); colour = colour.map((c, i) => c + (next[i]! - c) * strength) as Rgb; }
    }
    return colour.map((c) => c * level) as Rgb;
  });
  context.imageSmoothingEnabled = false;
  context.drawImage(picture, 0, 0, width, height);
}

/** An empty canvas that is sharp on this screen. */
function clean(canvas: HTMLCanvasElement, width: number, height: number) {
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  [canvas.width, canvas.height] = [Math.round(width * ratio), Math.round(height * ratio)];
  const context = canvas.getContext("2d")!;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  return context;
}

function Picture({ of, draw }: { /** Draws anew when this text changes. */ of: string; draw: (canvas: HTMLCanvasElement, width: number, height: number) => void }) {
  const { element, width, height } = useSize<HTMLDivElement>();
  const canvas = useRef<HTMLCanvasElement>(null);
  const latest = useRef(draw);
  latest.current = draw;
  useEffect(() => { if (width >= 1 && height >= 1) latest.current(canvas.current!, width, height); }, [of, width, height]);
  return <div className="picture" ref={element} aria-hidden><canvas ref={canvas} /></div>;
}

/** Changes with everything about the lights that a picture shows. */
const placesText = (project: Project, lights: number[]) => {
  const whole = new Set(lights.map(lightOf));
  return project.fixtures.filter((f) => whole.has(f.id)).map((f) => [f.id, f.x, f.y, f.size, f.mode].join(":")).join();
};

export function BlockPicture({ project, effect, lights, span, bpm }: { project: Project; effect: Effect; lights: number[]; span: number; bpm: number }) {
  // Where it is in the loop does not change how it looks.
  const text = textOf([{ ...effect, during: effect.during && { ...effect.during, start: 0 } }, effect.during ? 0 : span, placesText(project, lights), bpm]);
  return <Picture of={text} draw={(canvas, width, height) => drawBlock(canvas, project, effect, span, bpm, width, height)} />;
}

export function TrackPicture({ project, track, span, bpm }: { project: Project; track: Track; span: number; bpm: number }) {
  return <Picture of={textOf([track.rows, placesText(project, track.lights), span, bpm])} draw={(canvas, width, height) => drawTrack(canvas, project, track, span, bpm, width, height)} />;
}

/** The zones of a light, with the ones that take part in the accent color. */
export function ZonePicture({ project, lights, width, height, colourOf, onPick }: {
  project: Project; lights: number[]; width: number; height: number; colourOf?: (zone: number) => Rgb | null; /** Gets the number of a zone, from 1. */ onPick?: (zone: number) => void;
}) {
  const fixtures = [...new Set(lights.map(lightOf))].flatMap((id) => project.fixtures.find((f) => f.id === id) ?? []);
  const fixture = fixtures.find((f) => layoutOf(modeOf(project, f))) ?? fixtures[0];
  const layout = fixture && layoutOf(modeOf(project, fixture));
  const own = new Set(lights.filter((id) => fixture && lightOf(id) === fixture.id).map(zoneOf));
  const [w, h] = layout ? [layout.width, layout.height] : [0.3, 0.3];
  const scale = Math.min((width - 6) / (2 * w), (height - 6) / (2 * h));
  const boxes = layout?.zones ?? [{ x: 0, y: 0, width: 0.26, height: 0.26, label: "", lit: true }];
  return (
    <svg className="zone-picture" width={width} height={height} viewBox={`${-width / 2} ${-height / 2} ${width} ${height}`} aria-hidden={!onPick}>
      {boxes.map((zone, i) => {
        const on = own.has(0) || own.has(i + 1);
        const colour = colourOf?.(i + 1);
        const [zw, zh] = [Math.max(1, zone.width * scale - 0.5), Math.max(1, zone.height * scale - 0.5)];
        return <rect key={i} className={on ? "on" : undefined} x={zone.x * scale - zw} y={zone.y * scale - zh} width={2 * zw} height={2 * zh} rx={layout ? Math.min(2, zw) : zw}
          style={on && colour ? { fill: toHex(colour) } : undefined} onClick={onPick && (() => onPick(i + 1))}>{onPick && <title>{zone.label || `Zone ${i + 1}`}</title>}</rect>;
      })}
    </svg>
  );
}
