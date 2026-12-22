import { type PointerEvent, useEffect, useRef, useState } from "react";
import { choiceAt, controlsOf } from "./attributes";
import { arrange, ARRANGEMENTS, pick, PICKS } from "./arrange";
import { openContextMenu } from "./ContextMenu";
import { Groups } from "./Groups";
import { lightMenu } from "./lightMenu";
import { Menu } from "./Menu";
import { select, send, useApp } from "./store";
import type { Fixture, FixtureProfile } from "./types";

const LAMP = 0.24;
const START = { scale: 72, x: 56, y: 56 };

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

/** Menus that change the selection or line up the selected lights. */
function Helpers() {
  const none = useApp((s) => !s.selection.length);
  const state = () => {
    const { show, selection } = useApp.getState();
    const fixtures = show?.project.fixtures ?? [];
    return { selection, all: fixtures.map((f) => f.id), picked: selection.flatMap((id) => fixtures.filter((f) => f.id === id)) };
  };
  return (
    <>
      <Menu up label="Select" disabled={none} items={PICKS.map(([how, label]) => ({
        label, run: () => { const { selection, all } = state(); select(pick(selection, all, how)); },
      }))} />
      <Menu up label="Arrange" disabled={none} items={ARRANGEMENTS.map(([how, label]) => ({
        label, run: () => send({ type: "placeFixtures", positions: arrange(state().picked, how) }),
      }))} />
    </>
  );
}

export function StageView() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef({ ...START });
  const drag = useRef<Drag | null>(null);
  const [empty, setEmpty] = useState(true);

  useEffect(() => useApp.subscribe((s) => setEmpty(!s.show?.project.fixtures.length)), []);

  useEffect(() => {
    const element = canvas.current!;
    const context = element.getContext("2d")!;
    let request = 0;
    const draw = () => {
      request = requestAnimationFrame(draw);
      const { clientWidth: width, clientHeight: height } = element;
      const ratio = window.devicePixelRatio;
      if (element.width !== Math.round(width * ratio) || element.height !== Math.round(height * ratio)) {
        element.width = Math.round(width * ratio);
        element.height = Math.round(height * ratio);
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      const { scale, x: left, y: top } = view.current;

      context.fillStyle = "#4a4f59";
      for (let x = left % scale; x < width; x += scale) {
        for (let y = top % scale; y < height; y += scale) context.fillRect(x - 1, y - 1, 2, 2);
      }

      const { show, live, selection } = useApp.getState();
      const moving = drag.current?.kind === "move" ? drag.current : null;
      context.textAlign = "center";
      context.font = "12px system-ui, sans-serif";
      for (const fixture of show?.project.fixtures ?? []) {
        const selected = selection.includes(fixture.id);
        const x = left + (fixture.x + (moving && selected ? moving.dx : 0)) * scale;
        const y = top + (fixture.y + (moving && selected ? moving.dy : 0)) * scale;
        const state = live?.fixtures.find((f) => f.id === fixture.id);
        const [r, g, b] = (state?.colour ?? [0, 0, 0]).map((c) => Math.round(c * 255));
        const radius = LAMP * scale;

        const tile = radius * 1.3;
        context.fillStyle = selected ? "#28518c" : "#000";
        context.fillRect(x - tile, y - tile, tile * 2, tile * 2);
        if (selected) {
          context.lineWidth = 2;
          context.strokeStyle = "#6aa8ff";
          context.strokeRect(x - tile, y - tile, tile * 2, tile * 2);
        }

        context.beginPath();
        context.arc(x, y, radius, 0, Math.PI * 2);
        context.globalAlpha = state && flash(state.strobe, performance.now()) ? state.intensity : 0;
        context.fillStyle = `rgb(${r} ${g} ${b})`;
        context.fill();
        const gobo = goboOf(show!.project.profiles, fixture, state?.gobo ?? null);
        if (gobo) {
          // A ring of spots. Different gobos have a different number of them.
          context.beginPath();
          const spots = 2 + (gobo % 7);
          for (let i = 0; i < spots; i++) {
            const angle = (i / spots) * Math.PI * 2;
            const [sx, sy] = [x + Math.cos(angle) * radius * 0.65, y + Math.sin(angle) * radius * 0.65];
            context.moveTo(sx + radius * 0.16, sy);
            context.arc(sx, sy, radius * 0.16, 0, Math.PI * 2);
          }
          context.fillStyle = "#000";
          context.fill();
        }
        context.globalAlpha = 1;
        context.lineWidth = 1.5;
        context.strokeStyle = "#dfe3e8";
        context.stroke();

        if (state && state.pan !== null && state.tilt !== null) {
          context.beginPath();
          context.arc(x + (state.pan - 0.5) * radius * 1.4, y + (state.tilt - 0.5) * radius * 1.4, 4, 0, Math.PI * 2);
          context.fillStyle = "#fff";
          context.fill();
          context.lineWidth = 1.5;
          context.strokeStyle = "#000";
          context.stroke();
        }
        if (scale > 45) {
          context.fillStyle = "#d6dae0";
          context.fillText(shorten(context, fixture.name, scale * 0.95), x, y + tile + 13);
        }
      }

      if (drag.current?.kind === "box") {
        const { startX, startY, x, y } = drag.current;
        context.fillStyle = "rgb(106 168 255 / 0.18)";
        context.strokeStyle = "#6aa8ff";
        context.lineWidth = 1;
        context.fillRect(startX, startY, x - startX, y - startY);
        context.strokeRect(startX, startY, x - startX, y - startY);
      }
    };
    draw();

    const zoom = (event: WheelEvent) => {
      event.preventDefault();
      const { scale, x, y } = view.current;
      const next = Math.min(200, Math.max(20, scale * Math.exp(-event.deltaY / 500)));
      const factor = next / scale;
      view.current = {
        scale: next,
        x: event.offsetX - (event.offsetX - x) * factor,
        y: event.offsetY - (event.offsetY - y) * factor,
      };
    };
    element.addEventListener("wheel", zoom, { passive: false });
    return () => {
      cancelAnimationFrame(request);
      element.removeEventListener("wheel", zoom);
    };
  }, []);

  const screen = (f: Fixture) => ({
    x: view.current.x + f.x * view.current.scale,
    y: view.current.y + f.y * view.current.scale,
  });

  const lightAt = (x: number, y: number) => useApp.getState().show?.project.fixtures.findLast((f) => {
    const at = screen(f);
    return Math.hypot(at.x - x, at.y - y) <= LAMP * 1.4 * view.current.scale;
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
    const adding = event.shiftKey || event.ctrlKey || event.metaKey;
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
      view.current.x = current.viewX + x - current.startX;
      view.current.y = current.viewY + y - current.startY;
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

  const all = () => select(useApp.getState().show?.project.fixtures.map((f) => f.id) ?? []);
  const reset = () => { view.current = { ...START }; };
  const up = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    drag.current = null;
    // Dragging with the right button moves the view, so the menu waits for the button to go up.
    if (current?.kind === "pan" && !current.moved && event.button === 2) {
      const hit = lightAt(current.startX, current.startY);
      openContextMenu(event, hit ? lightMenu(hit.id) : [{ label: "Select all", run: all }, { label: "Reset view", run: reset }]);
    }
    // A click on one of several selected lights picks only that one. A drag moves them all.
    if (current?.kind === "move" && !current.dx && !current.dy) select([current.hit]);
    if (current?.kind === "move" && (current.dx || current.dy)) {
      send({ type: "moveFixtures", fixtures: useApp.getState().selection, dx: current.dx, dy: current.dy });
    }
  };

  return (
    <div className="stage">
      <canvas ref={canvas} aria-label="Stage view" onPointerDown={down} onPointerMove={move} onPointerUp={up}
        onPointerCancel={() => { drag.current = null; }} onContextMenu={(e) => e.preventDefault()} />
      {empty && <p className="hint">Lights you add appear here.</p>}
      <div className="stage-tools">
        <button onClick={all}>All</button>
        <Helpers />
        <Groups />
        <button onClick={reset}>Reset view</button>
      </div>
    </div>
  );
}
