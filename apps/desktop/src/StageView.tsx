import { PictureInPicture2 } from "lucide-react";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { shownAccent } from "./accent";
import { choiceAt, controlsOf } from "./attributes";
import { arrange, ARRANGEMENTS, leftHalf, type Pick, pick, PICKS } from "./arrange";
import { contentsOf, nameLights } from "./contents";
import { openContextMenu } from "./ContextMenu";
import { Groups } from "./Groups";
import { lightMenu } from "./lightMenu";
import { Menu } from "./Menu";
import { select, send, useApp } from "./store";
import { drawBeam, drawBody, extent, type Look, symbolOf } from "./symbols";
import { isStageWindow, openStageWindow } from "./windows";
import type { Fixture, FixtureProfile, LiveFixture } from "./types";
import { useTab } from "./workspace";

interface View { scale: number; x: number; y: number }
const START: View = { scale: 72, x: 56, y: 56 };

/** Views that the user zoomed or moved. They stay when another tab opens. Any other view shows every light by itself. */
const views = new Map<string, View>();

/** The room that a light needs around it. A small one still has its name. */
const around = ({ size }: Fixture) => Math.max(1, size);

/** From back to front. Small lights are in front, so that a large one never hides them. */
const layered = (fixtures: Fixture[]) => [...fixtures].sort((a, b) => b.size - a.size);

/** In pixels from the middle. However small a light is drawn, it can still be clicked. */
const EASY = 9;

/** A view with every light in it, above the buttons along the bottom. */
function fit(fixtures: Fixture[], width: number, room: number): View {
  if (!fixtures.length || !width || room < 1) return { ...START };
  const [left, right] = [Math.min(...fixtures.map((f) => f.x - 0.6 * around(f))), Math.max(...fixtures.map((f) => f.x + 0.6 * around(f)))];
  const [top, bottom] = [Math.min(...fixtures.map((f) => f.y - 0.5 * around(f))), Math.max(...fixtures.map((f) => f.y + 0.6 * around(f)))];
  const scale = Math.min(80, Math.max(20, Math.min(width / (right - left), room / (bottom - top))));
  return { scale, x: (width - (left + right) * scale) / 2, y: (room - (top + bottom) * scale) / 2 };
}

/** Fast flashing can be harmful to look at, so the screen shows a fast strobe as at most 3 flashes a second. */
const flash = (strobe: number, now: number) => strobe <= 0 || (now / 1000 * (1 + 2 * strobe)) % 1 < 0.5;

/** The number of the gobo in the beam, or 0 when the beam is open. */
function goboOf(profiles: FixtureProfile[], fixture: Fixture, value: number | null): number {
  const mode = value === null ? undefined : profiles.find((p) => p.id === fixture.profileId)?.modes[fixture.mode];
  const choices = mode && controlsOf(mode).find((c) => c.attribute === "gobo")?.choices;
  if (!choices || value === null) return 0;
  const at = choiceAt(choices, value);
  return at < 0 || /open|no gobo|off|white/i.test(choices[at]!.label ?? "") ? 0 : at + 1;
}

type Drag =
  | { kind: "move"; hit: number; startX: number; startY: number; dx: number; dy: number }
  | { kind: "box"; startX: number; startY: number; x: number; y: number; keep: number[] }
  | { kind: "pan"; moved: boolean; startX: number; startY: number; viewX: number; viewY: number };

/** Cuts the middle, because the number at the end tells similar lights apart. */
function shorten(context: CanvasRenderingContext2D, name: string, width: number): string {
  if (context.measureText(name).width <= width) return name;
  for (let keep = name.length - 1; keep > 4; keep--) {
    const text = `${name.slice(0, keep - 3).trimEnd()}\u2026${name.slice(-2).trimStart()}`;
    if (context.measureText(text).width <= width) return text;
  }
  return name.slice(-2).trimStart();
}

/** The lights to pick from: the selected ones, or all of them when none are selected. */
function picking() {
  const { show, selection } = useApp.getState();
  const fixtures = show?.project.fixtures ?? [];
  const all = fixtures.map((f) => f.id);
  const from = selection.length ? selection : all;
  return { all, selection, from, lights: from.flatMap((id) => fixtures.filter((f) => f.id === id)) };
}
const narrow = (how: Pick) => () => { const { from, all } = picking(); select(pick(from, all, how)); };
const selectAll = () => select(picking().all);

/** Picks many lights at once, above the stage. */
function Selecting() {
  const building = useTab((s) => s.tab === "control") && !isStageWindow;
  return (
    <div className="stage-select">
      <h3>{building && "1. "}Select lights</h3>
      <button onClick={selectAll}>All</button>
      <Groups />
      <div className="joined">
        <button title="Keeps every second of the selected lights" onClick={narrow("odd")}>Every 2nd</button>
        <button title="Keeps every third of the selected lights" onClick={narrow("third")}>Every 3rd</button>
        <button title="Keeps the selected lights on the left side" onClick={() => select(leftHalf(picking().lights))}>Left half</button>
        <button title="Selects the lights that are not selected now" onClick={() => { const { selection, all } = picking(); select(pick(selection, all, "invert")); }}>Swap</button>
        <button onClick={() => select([])}>None</button>
      </div>
      <Menu label="Order" title="In which order the lights are selected" items={PICKS.filter(([how]) => how === "reverse" || how === "shuffle").map(([how, label]) => ({ label, run: narrow(how) }))} />
    </div>
  );
}

function Selected() {
  const project = useApp((s) => s.show?.project);
  const selection = useApp((s) => s.selection);
  if (!project?.fixtures.length) return null;
  return <strong className="selected-lights">{selection.length ? `${nameLights(project, selection)} selected` : "No lights selected"}</strong>;
}

/** Lines up the selected lights. */
function Arranging() {
  const none = useApp((s) => !s.selection.length);
  return <Menu up label="Arrange" disabled={none} items={ARRANGEMENTS.map(([how, label]) => ({ label, run: () => send({ type: "placeFixtures", positions: arrange(picking().lights, how) }) }))} />;
}

/** On the Touch page there is room for one row. */
function TouchSelecting() {
  const none = useApp((s) => !s.selection.length);
  return (
    <>
      <div className="joined">
        <button onClick={selectAll}>All</button>
        <Menu up label="Select" disabled={none} items={PICKS.map(([how, label]) => ({ label, run: () => { const { selection, all } = picking(); select(pick(selection, all, how)); } }))} />
      </div>
      <Groups touch />
    </>
  );
}

const OFF: LiveFixture = { id: 0, colour: [0, 0, 0], intensity: 0, pan: null, tilt: null, strobe: 0, gobo: null };

/** On the Touch page a tap adds a light or takes it away, and nothing can be moved or deleted. */
export function StageView({ touch = false }: { touch?: boolean }) {
  const place = touch ? "touch" : "panel";
  const canvas = useRef<HTMLCanvasElement>(null);
  const tools = useRef<HTMLDivElement>(null);
  const view = useRef<View>(views.get(place) ?? { ...START });
  const drag = useRef<Drag | null>(null);
  const [empty, setEmpty] = useState(true);

  useEffect(() => useApp.subscribe((s) => setEmpty(!s.show?.project.fixtures.length)), []);

  useEffect(() => {
    const element = canvas.current!;
    const context = element.getContext("2d")!;
    let request = 0;
    let drawn: unknown[] = [];
    const draw = () => {
      request = requestAnimationFrame(draw);
      const { clientWidth: width, clientHeight: height } = element;
      const ratio = window.devicePixelRatio;
      const { show, live, selection, order, pointed } = useApp.getState();
      const fixtures = show?.project.fixtures ?? [];
      view.current = views.get(place) ?? fit(fixtures, width, height - tools.current!.offsetHeight - 12);
      const { scale, x: left, y: top } = view.current;

      const now = performance.now();
      const accent = shownAccent();
      const states = new Map(live?.fixtures.map((f) => [f.id, f]));
      const flashes = live?.fixtures.map((f) => (flash(f.strobe, now) ? 1 : 0)).join("");
      // Nothing is drawn again until something changes. A drag changes in place, so it always counts.
      const state = [show?.project, live, selection, order, pointed, accent, width, height, ratio, scale, left, top, flashes, drag.current ? now : 0];
      if (state.every((part, i) => part === drawn[i])) return;
      drawn = state;

      if (element.width !== Math.round(width * ratio) || element.height !== Math.round(height * ratio)) {
        element.width = Math.round(width * ratio);
        element.height = Math.round(height * ratio);
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);

      context.fillStyle = "#24282b";
      for (let x = ((left % scale) + scale) % scale; x < width; x += scale) context.fillRect(Math.round(x), 0, 1, height);
      for (let y = ((top % scale) + scale) % scale; y < height; y += scale) context.fillRect(0, Math.round(y), width, 1);

      const moving = drag.current?.kind === "move" ? drag.current : null;
      const picked = new Set(selection);
      const lights = layered(fixtures).map((fixture) => {
        const selected = picked.has(fixture.id);
        const state = states.get(fixture.id) ?? OFF;
        const look: Look = {
          colour: state.colour.map((c) => Math.round(c * 255)) as Look["colour"],
          level: flash(state.strobe, now) ? state.intensity : 0,
          pan: state.pan,
          tilt: state.tilt,
          gobo: goboOf(show!.project.profiles, fixture, state.gobo),
        };
        return {
          fixture, selected, look, size: scale * fixture.size, symbol: symbolOf(show!.project.profiles, fixture),
          x: left + (fixture.x + (moving && selected ? moving.dx : 0)) * scale,
          y: top + (fixture.y + (moving && selected ? moving.dy : 0)) * scale,
        };
      }).filter(({ x, y, fixture }) => {
        const room = scale * 3 * around(fixture);
        return x > -room && y > -room && x < width + room && y < height + room;
      });

      for (const { symbol, look, x, y, size } of lights) drawBeam(context, symbol, look, x, y, size);
      for (const { symbol, look, selected, x, y, size } of lights) drawBody(context, symbol, look, selected ? accent : null, x, y, size);

      context.textAlign = "center";
      context.font = `${scale < 60 ? 11 : 12}px system-ui, sans-serif`;
      context.lineWidth = 3;
      context.lineJoin = "round";
      context.strokeStyle = "rgb(20 22 26 / 0.85)";
      for (const { fixture, symbol, selected, x, y, size } of lights) {
        if (scale <= 45) continue;
        const name = shorten(context, fixture.name, scale * around(fixture) * 0.98);
        const below = y + extent(symbol)[1] * size + (selected ? 18 : 14);
        // An outline keeps the name readable on top of a beam.
        context.strokeText(name, x, below);
        context.fillStyle = "#d6dae0";
        context.fillText(name, x, below);
      }

      // The order of the open effect, on top of the lights.
      if (order && scale > 24) {
        context.font = `700 ${scale < 60 ? 11 : 13}px system-ui, sans-serif`;
        context.textBaseline = "middle";
        context.lineWidth = 4;
        context.fillStyle = "#ffffff";
        for (const { fixture, x, y } of lights) {
          const turn = order.get(fixture.id);
          if (turn === undefined) continue;
          context.strokeText(String(turn), x, y);
          context.fillText(String(turn), x, y);
        }
        context.textBaseline = "alphabetic";
      }
      const scene = show?.project.scenes.find((s) => s.id === pointed);
      if (scene) {
        const inside = new Set(contentsOf(show!.project, scene.steps.map((s) => s.look)).lights);
        context.strokeStyle = "#f2c063";
        context.lineWidth = 2;
        context.setLineDash([6, 4]);
        for (const { fixture, symbol, x, y, size } of lights) {
          if (!inside.has(fixture.id)) continue;
          context.beginPath();
          context.arc(x, y, Math.max(...extent(symbol)) * size + 5, 0, 2 * Math.PI);
          context.stroke();
        }
        context.setLineDash([]);
      }

      if (drag.current?.kind === "box") {
        const { startX, startY, x, y } = drag.current;
        context.fillStyle = context.strokeStyle = accent;
        context.lineWidth = 1;
        context.globalAlpha = 0.18;
        context.fillRect(startX, startY, x - startX, y - startY);
        context.globalAlpha = 1;
        context.strokeRect(startX, startY, x - startX, y - startY);
      }
    };
    draw();

    const zoom = (event: WheelEvent) => {
      event.preventDefault();
      const { scale, x, y } = view.current;
      const next = Math.min(200, Math.max(16, scale * Math.exp(-event.deltaY / 500)));
      const factor = next / scale;
      view.current = {
        scale: next,
        x: event.offsetX - (event.offsetX - x) * factor,
        y: event.offsetY - (event.offsetY - y) * factor,
      };
      views.set(place, view.current);
    };
    element.addEventListener("wheel", zoom, { passive: false });
    return () => {
      cancelAnimationFrame(request);
      element.removeEventListener("wheel", zoom);
    };
  }, [place]);

  const screen = (f: Fixture) => ({
    x: view.current.x + f.x * view.current.scale,
    y: view.current.y + f.y * view.current.scale,
  });

  const lightAt = (x: number, y: number) => layered(useApp.getState().show?.project.fixtures ?? []).findLast((f) => {
    const at = screen(f);
    const [width, height] = extent(symbolOf(useApp.getState().show!.project.profiles, f)).map((half) => Math.max(EASY, (half + 0.05) * f.size * view.current.scale)) as [number, number];
    return Math.abs(at.x - x) <= width && Math.abs(at.y - y) <= height;
  });

  const down = (event: PointerEvent<HTMLCanvasElement>) => {
    const { offsetX: x, offsetY: y } = event.nativeEvent;
    event.currentTarget.setPointerCapture(event.pointerId);
    if (event.button !== 0) {
      drag.current = { kind: "pan", moved: false, startX: x, startY: y, viewX: view.current.x, viewY: view.current.y };
      return;
    }
    const { selection } = useApp.getState();
    const hit = lightAt(x, y);
    const adding = touch || event.shiftKey || event.ctrlKey || event.metaKey;
    if (!hit) {
      if (!adding) select([]);
      drag.current = { kind: "box", startX: x, startY: y, x, y, keep: adding ? selection : [] };
      return;
    }
    if (adding) {
      select(selection.includes(hit.id) ? selection.filter((id) => id !== hit.id) : [...selection, hit.id]);
      return;
    }
    if (!selection.includes(hit.id)) select([hit.id]);
    drag.current = { kind: "move", hit: hit.id, startX: x, startY: y, dx: 0, dy: 0 };
  };

  const move = (event: PointerEvent) => {
    const { offsetX: x, offsetY: y } = event.nativeEvent;
    const current = drag.current;
    if (current?.kind === "move") {
      current.dx = Math.round((x - current.startX) / view.current.scale);
      current.dy = Math.round((y - current.startY) / view.current.scale);
    } else if (current?.kind === "pan") {
      current.moved ||= Math.hypot(x - current.startX, y - current.startY) > 4;
      if (!current.moved) return;
      view.current = { ...view.current, x: current.viewX + x - current.startX, y: current.viewY + y - current.startY };
      views.set(place, view.current);
    } else if (current?.kind === "box") {
      current.x = x;
      current.y = y;
      const inside = (useApp.getState().show?.project.fixtures ?? []).filter((f) => {
        const at = screen(f);
        return at.x >= Math.min(x, current.startX) && at.x <= Math.max(x, current.startX)
          && at.y >= Math.min(y, current.startY) && at.y <= Math.max(y, current.startY);
      });
      select([...new Set([...current.keep, ...inside.map((f) => f.id)])]);
    }
  };

  const reset = () => { views.delete(place); };
  const up = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    drag.current = null;
    // Dragging with the right button moves the view, so the menu waits for the button to go up.
    if (current?.kind === "pan" && !current.moved && event.button === 2) {
      const hit = lightAt(current.startX, current.startY);
      openContextMenu(event, hit && !touch ? lightMenu(hit.id) : [{ label: "Select all", run: selectAll }, { label: "Show all lights", run: reset }]);
    }
    if (touch && current?.kind === "box" && Math.hypot(current.x - current.startX, current.y - current.startY) < 6) select([]);
    // A click on one of several selected lights picks only that one. A drag moves them all.
    if (current?.kind === "move" && !current.dx && !current.dy) select([current.hit]);
    if (current?.kind === "move" && (current.dx || current.dy)) {
      // Otherwise the stage would move away under the light that was just put down.
      views.set(place, view.current);
      send({ type: "moveFixtures", fixtures: useApp.getState().selection, dx: current.dx, dy: current.dy });
    }
  };

  return (
    <div className="stage">
      {!touch && <Selecting />}
      <div className="stage-view">
        <canvas ref={canvas} aria-label="Stage view" onPointerDown={down} onPointerMove={move} onPointerUp={up}
          onPointerCancel={() => { drag.current = null; }} onContextMenu={(e) => e.preventDefault()} />
        {empty && <p className="hint">Lights you add appear here.</p>}
        <div className="stage-tools" ref={tools}>
          {touch && <TouchSelecting />}
          <div className="joined">
            {!touch && <Arranging />}
            <button title="Zooms so that every light is in view" onClick={reset}>Fit</button>
            {!isStageWindow && <button title="Opens the stage view in its own window, for example for a second screen" onClick={openStageWindow}><PictureInPicture2 size={13} /> Own window</button>}
          </div>
          {!touch && <Selected />}
        </div>
      </div>
    </div>
  );
}
