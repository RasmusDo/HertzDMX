import { PictureInPicture2 } from "lucide-react";
import { type MouseEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { shownAccent } from "./accent";
import { choiceAt, controlsOf } from "./attributes";
import { arrange, type Arrangement, ARRANGEMENTS, leftHalf, type Pick, pick, PICKS } from "./arrange";
import { contentsOf, nameLights } from "./contents";
import { openContextMenu } from "./ContextMenu";
import { Groups } from "./Groups";
import { lightMenu } from "./lightMenu";
import { Menu } from "./Menu";
import { select, send, useApp } from "./store";
import { drawBeam, drawBody, extent, type Look, symbolOf, zoneAt, zoneBoxes, type ZoneLook } from "./symbols";
import { isStageWindow, openStageWindow } from "./windows";
import type { Fixture, FixtureProfile, LiveFixture, LiveZone } from "./types";
import { useTab } from "./workspace";
import { fixtureOf, lightOf, type Place, placeOf, placesOf, swapZones, wholeLights, zoneId, zoneOf, zonesOf } from "./zones";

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
/** The height that the number of a turn needs in a zone, in pixels. */
const NUMBERED = 10;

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
  | { kind: "box"; startX: number; startY: number; x: number; y: number; keep: number[]; /** Lights to pick zones of. */ open: number[] }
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

/** The lights and zones to pick from: the selected ones, or all lights when none are selected. */
function picking() {
  const { show, selection } = useApp.getState();
  const project = show?.project ?? { fixtures: [], profiles: [] };
  const lights = project.fixtures.map((f) => f.id);
  // With zones selected, the others are the other zones of the same lights.
  const all = selection.some(zoneOf) ? wholeLights(selection).flatMap((id) => (selection.includes(id) ? id : zonesOf(project, fixtureOf(project, id)))) : lights;
  const from = selection.length ? selection : lights;
  return { project, lights, all, selection, from };
}
const narrow = (how: Pick) => () => { const { from, all } = picking(); select(pick(from, all, how)); };
const swap = () => { const { selection, all } = picking(); select(pick(selection, all, "invert")); };
const selectAll = () => select(picking().lights);
/** Turns the selected lights into their zones, and back. */
const toggleZones = () => { const { project, selection } = picking(); select(swapZones(project, selection)); };
/** Whether zones are selected, or null when the selected lights have none. */
const useZones = () => useApp(({ show, selection }) => {
  if (selection.some(zoneOf)) return true;
  return show && selection.some((id) => zonesOf(show.project, fixtureOf(show.project, id)).length > 0) ? false : null;
});

/** Picks many lights at once, above the stage. */
function Selecting() {
  const zones = useZones();
  const building = useTab((s) => s.tab === "control") && !isStageWindow;
  return (
    <div className="stage-select">
      <h3>{building && "1. "}Select lights</h3>
      <button onClick={selectAll}>All</button>
      <Groups />
      <div className="joined">
        <button title="Keeps every second of the selected lights" onClick={narrow("odd")}>Every 2nd</button>
        <button title="Keeps every third of the selected lights" onClick={narrow("third")}>Every 3rd</button>
        <button title="Keeps the selected lights on the left side" onClick={() => { const { project, from } = picking(); select(leftHalf(placesOf(project, from))); }}>Left half</button>
        <button title="Selects the lights that are not selected now" onClick={swap}>Swap</button>
        <button onClick={() => select([])}>None</button>
      </div>
      <button aria-pressed={zones === true} disabled={zones === null} onClick={toggleZones}
        title={zones === null ? "For lights with several zones, such as the segments of a bar" : zones ? "Back to whole lights" : "Selects each zone of these lights, such as the segments of a bar. A click then picks one of them."}>Zones</button>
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
  const place = (how: Arrangement) => {
    const { project, selection } = picking();
    send({ type: "placeFixtures", positions: arrange(wholeLights(selection).flatMap((id) => fixtureOf(project, id) ?? []), how) });
  };
  return <Menu up label="Arrange" disabled={none} items={ARRANGEMENTS.map(([how, label]) => ({ label, run: () => place(how) }))} />;
}

/** On the Touch page there is room for one row. */
function TouchSelecting() {
  const none = useApp((s) => !s.selection.length);
  const zones = useZones();
  return (
    <>
      <div className="joined">
        <button onClick={selectAll}>All</button>
        <button aria-pressed={zones === true} disabled={zones === null} onClick={toggleZones}>Zones</button>
        <Menu up label="Select" disabled={none} items={PICKS.map(([how, label]) => ({ label, run: () => { const { selection, all } = picking(); select(pick(selection, all, how)); } }))} />
      </div>
      <Groups touch />
    </>
  );
}

/** The colors for the drawing, which are dark between two flashes. */
const seen = ({ colour, intensity, strobe }: LiveZone, now: number) => ({
  colour: colour.map((c) => Math.round(c * 255)) as Look["colour"], level: flash(strobe, now) ? intensity : 0,
});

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
      const flashes = live?.fixtures.flatMap((f) => [f, ...(f.zones ?? [])]).map((f) => (flash(f.strobe, now) ? 1 : 0)).join("");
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
      /** Also the lights with only some zones selected. They move as a whole. */
      const held = new Set(selection.map(lightOf));
      const lights = layered(fixtures).map((fixture) => {
        const selected = picked.has(fixture.id);
        const state = states.get(fixture.id) ?? OFF;
        const look: Look = { ...seen(state, now), pan: state.pan, tilt: state.tilt, gobo: goboOf(show!.project.profiles, fixture, state.gobo) };
        const symbol = symbolOf(show!.project.profiles, fixture);
        const zones = zoneBoxes(symbol).map(({ lit }, i): ZoneLook => ({ ...seen((lit && state.zones?.[i]) || state, now), selected: picked.has(zoneId(fixture.id, i + 1)) }));
        const moved = moving && held.has(fixture.id);
        return {
          fixture, selected, look, zones, size: scale * fixture.size, symbol,
          x: left + (fixture.x + (moved ? moving.dx : 0)) * scale,
          y: top + (fixture.y + (moved ? moving.dy : 0)) * scale,
        };
      }).filter(({ x, y, fixture }) => {
        const room = scale * 3 * around(fixture);
        return x > -room && y > -room && x < width + room && y < height + room;
      });

      for (const { symbol, look, x, y, size } of lights) drawBeam(context, symbol, look, x, y, size);
      for (const { symbol, look, zones, selected, x, y, size } of lights) drawBody(context, symbol, look, zones, selected, accent, x, y, size);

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
        const number = (turn: number | undefined, x: number, y: number) => {
          if (turn === undefined) return;
          context.strokeText(String(turn), x, y);
          context.fillText(String(turn), x, y);
        };
        for (const { fixture, x, y } of lights) number(order.get(fixture.id), x, y);
        context.font = "700 10px system-ui, sans-serif";
        context.lineWidth = 3;
        const widest = context.measureText(String(Math.max(...order.values()))).width + 1;
        for (const { fixture, symbol, x, y, size } of lights) {
          const boxes = zoneBoxes(symbol);
          if (boxes.some((box) => 2 * box.width * size < widest || 2 * box.height * size < NUMBERED)) continue;
          boxes.forEach((box, i) => number(order.get(zoneId(fixture.id, i + 1)), x + box.x * size, y + box.y * size));
        }
        context.textBaseline = "alphabetic";
      }
      const scene = show?.project.scenes.find((s) => s.id === pointed);
      if (scene) {
        const inside = new Set(contentsOf(show!.project, scene.steps.map((s) => s.look)).lights.map(lightOf));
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

  const screen = (f: Place) => ({
    x: view.current.x + f.x * view.current.scale,
    y: view.current.y + f.y * view.current.scale,
  });

  const lightAt = (x: number, y: number) => layered(useApp.getState().show?.project.fixtures ?? []).findLast((f) => {
    const at = screen(f);
    const [width, height] = extent(symbolOf(useApp.getState().show!.project.profiles, f)).map((half) => Math.max(EASY, (half + 0.05) * f.size * view.current.scale)) as [number, number];
    return Math.abs(at.x - x) <= width && Math.abs(at.y - y) <= height;
  });

  /** The light there, or its zone when zones of that light are selected. */
  const hitAt = (x: number, y: number): number | undefined => {
    const fixture = lightAt(x, y);
    const open = fixture && useApp.getState().selection.some((id) => zoneOf(id) && lightOf(id) === fixture.id);
    return open ? zoneOn(fixture, x, y) : fixture?.id;
  };
  const zoneOn = (fixture: Fixture, x: number, y: number): number => {
    const { project } = useApp.getState().show!;
    const at = screen(fixture);
    const size = fixture.size * view.current.scale;
    return zonesOf(project, fixture)[zoneAt(symbolOf(project.profiles, fixture), (x - at.x) / size, (y - at.y) / size)] ?? fixture.id;
  };

  const down = (event: PointerEvent<HTMLCanvasElement>) => {
    const { offsetX: x, offsetY: y } = event.nativeEvent;
    event.currentTarget.setPointerCapture(event.pointerId);
    if (event.button !== 0) {
      drag.current = { kind: "pan", moved: false, startX: x, startY: y, viewX: view.current.x, viewY: view.current.y };
      return;
    }
    const { selection } = useApp.getState();
    const hit = hitAt(x, y);
    const adding = touch || event.shiftKey || event.ctrlKey || event.metaKey;
    if (hit === undefined) {
      if (!adding) select([]);
      drag.current = { kind: "box", startX: x, startY: y, x, y, keep: adding ? selection : [], open: selection.filter(zoneOf).map(lightOf) };
      return;
    }
    if (adding) {
      select(selection.includes(hit) ? selection.filter((id) => id !== hit) : [...selection, hit]);
      return;
    }
    if (!selection.includes(hit)) select([hit]);
    drag.current = { kind: "move", hit, startX: x, startY: y, dx: 0, dy: 0 };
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
      const project = useApp.getState().show!.project;
      const zones = project.fixtures.flatMap((f) => (current.open.includes(f.id) ? zonesOf(project, f) : [f.id]));
      const inside = zones.filter((id) => {
        const at = screen(placeOf(project, id)!);
        return at.x >= Math.min(x, current.startX) && at.x <= Math.max(x, current.startX)
          && at.y >= Math.min(y, current.startY) && at.y <= Math.max(y, current.startY);
      });
      select([...new Set([...current.keep, ...inside])]);
    }
  };

  const reset = () => { views.delete(place); };
  const up = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    drag.current = null;
    // Dragging with the right button moves the view, so the menu waits for the button to go up.
    if (current?.kind === "pan" && !current.moved && event.button === 2) {
      const hit = hitAt(current.startX, current.startY);
      openContextMenu(event, hit !== undefined && !touch ? lightMenu(hit) : [{ label: "Select all", run: selectAll }, { label: "Show all lights", run: reset }]);
    }
    if (touch && current?.kind === "box" && Math.hypot(current.x - current.startX, current.y - current.startY) < 6) select([]);
    // A click on one of several selected lights picks only that one. A drag moves them all.
    if (current?.kind === "move" && !current.dx && !current.dy) select([current.hit]);
    if (current?.kind === "move" && (current.dx || current.dy)) {
      // Otherwise the stage would move away under the light that was just put down.
      views.set(place, view.current);
      send({ type: "moveFixtures", fixtures: wholeLights(useApp.getState().selection), dx: current.dx, dy: current.dy });
    }
  };

  /** Goes into a light with zones, and picks the one under the pointer. */
  const enter = (event: MouseEvent) => {
    const { offsetX: x, offsetY: y } = event.nativeEvent;
    const hit = touch || event.shiftKey || event.ctrlKey || event.metaKey ? undefined : lightAt(x, y);
    if (hit) select([zoneOn(hit, x, y)]);
  };

  return (
    <div className="stage">
      {!touch && <Selecting />}
      <div className="stage-view">
        <canvas ref={canvas} aria-label="Stage view" onPointerDown={down} onPointerMove={move} onPointerUp={up} onDoubleClick={enter}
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
