import { controlsOf } from "./attributes";
import type { Fixture, FixtureProfile, Mode } from "./types";
import { type Box, type Layout, layoutOf } from "./zones";

/** How a light is drawn on the stage. */
export type Symbol =
  | { kind: "par" | "lamp" | "blinder" | "strobe" | "laser" | "smoke" | "effect" }
  /** Shows the zones in its lens, if it has any. */
  | { kind: "head"; layout?: Layout }
  /** Each zone where it is. */
  | { kind: "zones"; layout: Layout }
  /** A bar or panel that is known to have pixels, but not how it is controlled. */
  | { kind: "cells"; columns: number; rows: number };

const COLOURS = ["red", "cyan", "colourWheel", "colourPreset", "addCyan"];

function work(profile: FixtureProfile, mode: Mode): Symbol {
  const can = new Set<string>(controlsOf(mode).map((c) => c.attribute));
  const categories = profile.categories ?? [];
  const is = (...names: string[]) => names.some((name) => categories.includes(name));
  // Lasers often move their beam on channels called pan and tilt.
  if (categories[0] === "Laser") return { kind: "laser" };
  const layout = layoutOf(mode);
  if (can.has("pan") && can.has("tilt")) return { kind: "head", layout };
  if (layout) return { kind: "zones", layout };
  if (is("Smoke", "Hazer") || can.has("fog")) return { kind: "smoke" };
  if (is("Flower", "Barrel Scanner") || categories[0] === "Effect") return { kind: "effect" };
  if (is("Laser")) return { kind: "laser" };
  if (is("Pixel Bar")) return { kind: "cells", columns: 8, rows: 1 };
  if (is("Matrix")) return { kind: "cells", columns: 4, rows: 4 };
  if (is("Blinder")) return { kind: "blinder" };
  if (categories[0] === "Strobe") return { kind: "strobe" };
  if (/\b(bar|batten|strip)\b/i.test(profile.name)) return { kind: "cells", columns: 8, rows: 1 };
  return { kind: COLOURS.some((c) => can.has(c)) ? "par" : "lamp" };
}

const known = new WeakMap<Mode, Symbol>();
const LAMP: Symbol = { kind: "lamp" };

/** Libraries and imports describe lights differently, so this looks at what a light can do before what it is called. */
export function symbolOf(profiles: FixtureProfile[], fixture: Fixture): Symbol {
  const profile = profiles.find((p) => p.id === fixture.profileId);
  const mode = profile?.modes[fixture.mode];
  if (!profile || !mode) return LAMP;
  const found = known.get(mode) ?? work(profile, mode);
  known.set(mode, found);
  return found;
}

/** The edge of the body around its zones. */
const FRAME = 0.02;
/** The lens of a moving head. */
const LENS = 0.155;

/** Half the width and height, where 1 is the distance between two grid lines. */
export function extent(symbol: Symbol): [number, number] {
  if (symbol.kind === "zones") return [symbol.layout.width + FRAME, symbol.layout.height + FRAME];
  if (symbol.kind === "cells") return symbol.rows === 1 ? [0.45, 0.13] : symbol.columns === 1 ? [0.13, 0.36] : [0.32, 0.32];
  if (symbol.kind === "strobe") return [0.36, 0.2];
  if (symbol.kind === "blinder") return [0.38, 0.22];
  if (symbol.kind === "laser" || symbol.kind === "smoke") return [0.3, 0.24];
  return [0.3, 0.3];
}

/** Where the zones are drawn, from the middle of the light. Empty for a symbol that does not show them. */
export function zoneBoxes(symbol: Symbol): Layout["zones"] {
  if (symbol.kind === "zones") return symbol.layout.zones;
  if (symbol.kind !== "head" || !symbol.layout) return [];
  const { width, height, zones } = symbol.layout;
  const small = LENS / Math.hypot(width, height);
  return zones.map((z) => ({ ...z, x: z.x * small, y: z.y * small, width: z.width * small, height: z.height * small }));
}

/** The zone at a place, or the nearest one. Counted from 0. */
export function zoneAt(symbol: Symbol, x: number, y: number): number {
  const far = zoneBoxes(symbol).map((z) => Math.hypot(Math.max(0, Math.abs(x - z.x) - z.width), Math.max(0, Math.abs(y - z.y) - z.height)));
  return far.indexOf(Math.min(...far));
}

/** How one zone of a light looks now. */
export interface ZoneLook extends Pick<Look, "colour" | "level"> { selected: boolean }

export interface Look {
  /** Red, green and blue from 0 to 255. */
  colour: [number, number, number];
  /** From 0 to 1. */
  level: number;
  /** From 0 to 1, or null for a light that does not move. */
  pan: number | null;
  tilt: number | null;
  /** 0 for an open beam. */
  gobo: number;
}

const BODY = "#343942";
const EDGE = "#99a1ae";
const DARK = "#08090b";

type Context = CanvasRenderingContext2D;

const paint = ({ colour: [r, g, b] }: Pick<Look, "colour">, alpha: number) => `rgb(${r} ${g} ${b} / ${alpha})`;

/** From the middle of the light to where it points, at most 1 long. */
export function aim({ pan, tilt }: Pick<Look, "pan" | "tilt">): [number, number] {
  const [x, y] = [((pan ?? 0.5) - 0.5) * 2, ((tilt ?? 0.5) - 0.5) * 2];
  const length = Math.max(1, Math.hypot(x, y));
  return [x / length, y / length];
}

/** The light in the air. Drawn below every body, so that no light hides another. */
export function drawBeam(context: Context, symbol: Symbol, look: Look, x: number, y: number, scale: number) {
  if (look.level <= 0.01 || symbol.kind === "smoke") return;
  const [halfWidth, halfHeight] = extent(symbol);
  context.save();
  context.globalCompositeOperation = "lighter";
  context.translate(x, y);
  if (symbol.kind === "head") {
    const [dx, dy] = aim(look);
    const length = Math.hypot(dx, dy);
    if (length > 0.06) {
      const reach = scale * (0.35 + length * 1.5);
      context.save();
      context.rotate(Math.atan2(dy, dx));
      const beam = context.createLinearGradient(0, 0, reach, 0);
      beam.addColorStop(0, paint(look, 0.6 * look.level));
      beam.addColorStop(1, paint(look, 0));
      context.fillStyle = beam;
      context.beginPath();
      context.moveTo(0, -scale * 0.1);
      context.lineTo(reach, -scale * (0.12 + length * 0.22));
      context.lineTo(reach, scale * (0.12 + length * 0.22));
      context.lineTo(0, scale * 0.1);
      context.fill();
      context.restore();
    }
  }
  context.scale(1, (halfHeight + 0.2) / (halfWidth + 0.2));
  const size = (halfWidth + 0.2) * scale;
  const glow = context.createRadialGradient(0, 0, size * 0.35, 0, 0, size);
  glow.addColorStop(0, paint(look, 0.5 * look.level));
  glow.addColorStop(1, paint(look, 0));
  context.fillStyle = glow;
  context.fillRect(-size, -size, size * 2, size * 2);
  context.restore();
}

function box(context: Context, width: number, height: number, round: number) {
  context.beginPath();
  context.roundRect(-width, -height, width * 2, height * 2, round);
}

function circle(context: Context, x: number, y: number, radius: number) {
  context.beginPath();
  context.arc(x, y, radius, 0, Math.PI * 2);
}

/** Fills the current shape with black glass and the light behind it. */
function glass(context: Context, look: Look) {
  context.fillStyle = DARK;
  context.fill();
  context.fillStyle = paint(look, look.level);
  context.fill();
}

function body(context: Context, edge: string) {
  context.fillStyle = BODY;
  context.fill();
  context.strokeStyle = edge;
  context.stroke();
}

/** One LED or lamp in the middle and a ring of them around it. */
function ring(context: Context, count: number, distance: number, radius: number) {
  context.beginPath();
  context.arc(0, 0, radius, 0, Math.PI * 2);
  for (let i = 0; i < count; i++) {
    const angle = (i / count) * Math.PI * 2;
    const [x, y] = [Math.cos(angle) * distance, Math.sin(angle) * distance];
    context.moveTo(x + radius, y);
    context.arc(x, y, radius, 0, Math.PI * 2);
  }
}

/** Half of the smallest zone with room for an outline, in pixels. */
const SMALL = 2.5;

/** Each zone in its own color. A selected one gets an outline. */
function drawZones(context: Context, boxes: Box[], zones: ZoneLook[], accent: string, scale: number) {
  const outline = (box: Box, gap: number) => {
    const [width, height] = [Math.max(0.5, box.width * scale - gap), Math.max(0.5, box.height * scale - gap)];
    return [box.x * scale - width, box.y * scale - height, width * 2, height * 2] as const;
  };
  const least = Math.min(...boxes.flatMap((b) => [b.width, b.height])) * scale;
  const gap = Math.min(scale * 0.0125, least * 0.3);
  boxes.forEach((box, i) => {
    const { colour, level } = zones[i]!;
    context.fillStyle = DARK;
    context.fillRect(...outline(box, gap));
    context.fillStyle = paint({ colour }, level);
    context.fillRect(...outline(box, gap));
  });
  if (least < SMALL) {
    // An outline would hide the color, so only the ends are marked.
    context.fillStyle = accent;
    boxes.forEach((box, i) => {
      if (!zones[i]!.selected) return;
      const [left, top, width, height] = outline(box, 0);
      const wide = width > height;
      for (const end of [0, 1]) context.fillRect(left + (wide ? end * (width - 2) : 0), top + (wide ? 0 : end * (height - 2)), wide ? 2 : width, wide ? height : 2);
    });
    return;
  }
  context.lineWidth = Math.min(2, least * 0.5);
  // Two colors, so that it shows on every light.
  for (const [color, by] of [["#ffffff", 0], [accent, context.lineWidth]] as const) {
    context.strokeStyle = color;
    boxes.forEach((box, i) => { if (zones[i]!.selected) context.strokeRect(...outline(box, -by / 2)); });
  }
}

/** With `selected`, the light is marked in the accent color. `zones` are its zones as they look now, for a symbol that shows them. */
export function drawBody(context: Context, symbol: Symbol, look: Look, zones: ZoneLook[], selected: boolean, accent: string, x: number, y: number, scale: number) {
  const edge = selected ? "#ffffff" : EDGE;
  const [width, height] = extent(symbol).map((half) => half * scale) as [number, number];
  context.save();
  context.translate(x, y);
  if (selected) {
    context.beginPath();
    context.roundRect(-width - 5, -height - 5, width * 2 + 10, height * 2 + 10, 6);
    context.fillStyle = accent;
    context.globalAlpha = 0.28;
    context.fill();
    context.globalAlpha = 1;
    context.lineWidth = 2;
    context.strokeStyle = accent;
    context.stroke();
  }
  context.lineWidth = Math.max(1, scale * 0.02);
  switch (symbol.kind) {
    case "head": {
      // The base and the two arms stay still, the head in between leans to where it points.
      box(context, width, height * 0.42, scale * 0.05);
      body(context, edge);
      for (const side of [-1, 1]) {
        context.beginPath();
        context.roundRect(side * width * 0.86 - scale * 0.04, -height * 0.7, scale * 0.08, height * 1.4, scale * 0.03);
        body(context, edge);
      }
      const [dx, dy] = aim(look);
      circle(context, dx * scale * 0.04, dy * scale * 0.04, scale * 0.215);
      body(context, edge);
      circle(context, dx * scale * 0.075, dy * scale * 0.075, scale * LENS);
      glass(context, zones.length ? { ...look, level: 0 } : look);
      if (zones.length) {
        context.translate(dx * scale * 0.075, dy * scale * 0.075);
        drawZones(context, zoneBoxes(symbol), zones, accent, scale);
        break;
      }
      if (look.gobo) {
        // A ring of spots. Different gobos have a different number of them.
        context.translate(dx * scale * 0.075, dy * scale * 0.075);
        ring(context, 2 + (look.gobo % 7), scale * 0.1, scale * 0.024);
        context.fillStyle = DARK;
        context.fill();
      }
      break;
    }
    case "par":
      circle(context, 0, 0, width);
      body(context, edge);
      circle(context, 0, 0, width * 0.82);
      glass(context, look);
      ring(context, 6, width * 0.5, width * 0.17);
      context.strokeStyle = "rgb(255 255 255 / 0.22)";
      context.stroke();
      break;
    case "lamp":
      circle(context, 0, 0, width);
      body(context, edge);
      for (const part of [0.82, 0.5]) {
        circle(context, 0, 0, width * part);
        if (part > 0.6) glass(context, look);
        context.strokeStyle = "rgb(255 255 255 / 0.22)";
        context.stroke();
      }
      break;
    case "effect":
      circle(context, 0, 0, width);
      body(context, edge);
      ring(context, 8, width * 0.66, width * 0.2);
      glass(context, look);
      break;
    case "zones":
      box(context, width, height, scale * 0.04);
      body(context, edge);
      drawZones(context, zoneBoxes(symbol), zones, accent, scale);
      break;
    case "cells": {
      box(context, width, height, scale * 0.04);
      body(context, edge);
      const { columns, rows } = symbol;
      const pad = scale * 0.035;
      const [w, h] = [(width * 2 - pad) / columns, (height * 2 - pad) / rows];
      const gap = Math.min(pad, w * 0.3, h * 0.3);
      context.beginPath();
      for (let row = 0; row < rows; row++) {
        for (let column = 0; column < columns; column++) {
          context.rect(-width + (pad + gap) / 2 + column * w, -height + (pad + gap) / 2 + row * h, w - gap, h - gap);
        }
      }
      glass(context, look);
      break;
    }
    case "strobe":
      box(context, width, height, scale * 0.05);
      body(context, edge);
      box(context, width * 0.86, height * 0.7, scale * 0.03);
      glass(context, look);
      // The tube.
      context.beginPath();
      context.moveTo(-width * 0.66, 0);
      context.lineTo(width * 0.66, 0);
      context.strokeStyle = "rgb(255 255 255 / 0.5)";
      context.lineWidth = Math.max(1.5, scale * 0.05);
      context.stroke();
      break;
    case "blinder":
      box(context, width, height, scale * 0.05);
      body(context, edge);
      for (const side of [-1, 1]) {
        circle(context, side * width * 0.48, 0, height * 0.74);
        glass(context, look);
        context.strokeStyle = "rgb(255 255 255 / 0.22)";
        context.stroke();
      }
      break;
    case "laser":
      box(context, width, height, scale * 0.04);
      body(context, edge);
      box(context, width * 0.78, height * 0.68, scale * 0.02);
      glass(context, look);
      context.beginPath();
      for (const angle of [-0.9, -0.45, 0, 0.45, 0.9]) {
        context.moveTo(0, -height * 0.5);
        context.lineTo(Math.sin(angle) * height * 1.1, -height * 0.5 + Math.cos(angle) * height);
      }
      context.strokeStyle = "rgb(255 255 255 / 0.5)";
      context.stroke();
      break;
    case "smoke":
      box(context, width, height, scale * 0.05);
      body(context, edge);
      context.beginPath();
      for (const [cx, cy, radius] of [[-0.11, 0.03, 0.08], [0, -0.03, 0.11], [0.12, 0.03, 0.08]] as const) {
        context.moveTo((cx + radius) * scale, cy * scale);
        context.arc(cx * scale, cy * scale, radius * scale, 0, Math.PI * 2);
      }
      context.fillStyle = `rgb(200 206 216 / ${0.35 + 0.65 * look.level})`;
      context.fill();
      break;
  }
  context.restore();
}
