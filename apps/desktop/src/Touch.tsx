import { Eraser, Moon, OctagonX, Timer, Waves } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { LaserSwitch } from "./LaserSwitch";
import { applyPreset, swatch } from "./Presets";
import { SceneBoard } from "./SceneBoard";
import { placeOf, speedAt } from "./speedFader";
import { StageView } from "./StageView";
import { fadeOutProgrammer, isProgrammerEmpty, send, useApp } from "./store";
import type { Command, Preset, Snapshot } from "./types";

/** Everything needed while the show runs, large enough for a finger. It fills itself from the show. */
export function Touch() {
  const show = useApp((s) => s.show);
  if (!show) return <main className="touch" />;
  return (
    <main className="touch">
      <SceneBoard large />
      <Faders show={show} />
      <div className="touch-stage"><StageView touch /></div>
      <Pads show={show} />
    </main>
  );
}

function Pads({ show }: { show: Snapshot }) {
  const none = useApp((s) => !s.selection.length);
  const presets = [...show.project.presets].sort((a, b) => a.page - b.page || a.slot - b.slot);
  const empty = isProgrammerEmpty(show);
  /** Colors and positions need to know which lights they are for. */
  const needsLights = ({ kind }: Preset) => none && kind.type === "values";
  return (
    <section className="touch-presets" aria-label="Presets">
      <div className="bar">
        <h3>Presets</h3>
        {none && presets.some(needsLights) && <span className="hint">Pick lights on the stage first.</span>}
        <span className="space" />
        <button disabled={empty} onClick={() => fadeOutProgrammer()}><Waves size={16} /> Fade out</button>
        <button disabled={empty} onClick={() => send({ type: "clearProgrammer" })}><Eraser size={16} /> Clear</button>
      </div>
      {!presets.length && <p className="hint">Presets you store under Control appear here.</p>}
      <div className="pads">
        {presets.map((preset) => {
          const color = swatch(preset);
          return (
            <button key={preset.id} disabled={needsLights(preset)} aria-pressed={show.programmerPresets.some((u) => u.preset === preset.id)}
              style={color ? { "--swatch": color } as CSSProperties : undefined} onClick={() => applyPreset(preset)}>{preset.name}</button>
          );
        })}
      </div>
    </section>
  );
}

function Faders({ show }: { show: Snapshot }) {
  const { masters } = show.project;
  const groups = masters.filter((m) => m.kind.type === "group");
  const speeds = masters.filter((m) => m.kind.type === "speed");
  const lit = useApp((s) => ((s.live?.beats.find((b) => b.master === 0)?.beat ?? 0) % 1) < 0.25);
  const bpm = useApp((s) => Math.round((s.live?.beats.find((b) => b.master === 0)?.bpm ?? 120) * 10) / 10);
  const following = useApp((s) => s.dj.state === "following");
  const flash = (master?: number) => ({
    on: { type: "holdMaster", master, value: 1 } satisfies Command,
    off: { type: "holdMaster", master, value: null } satisfies Command,
    held: show.heldMasters[master ?? 0] !== undefined,
  });
  return (
    <aside className="touch-faders" aria-label="Masters">
      <div className="faders">
        <Fader label="Grand" value={show.grandMaster} flash={flash()} onChange={(value) => send({ type: "setGrandMaster", value })} />
        {groups.map((m) => (
          <Fader key={m.id} label={m.name} value={show.groupMasters[m.id] ?? 1} flash={flash(m.id)} onChange={(value) => send({ type: "setGroupMaster", master: m.id, value })} />
        ))}
        {[{ id: 0, name: "Speed" }, ...speeds].map((m) => (
          <Fader key={`speed ${m.id}`} label={m.name} speed value={show.speeds[m.id] ?? 1} onChange={(value) => send({ type: "setSpeed", master: m.id, value })} />
        ))}
      </div>
      <div className="touch-keys">
        <button className={lit ? "lit" : ""} disabled={following} title={following ? "The tempo follows the DJ" : undefined} onPointerDown={() => send({ type: "tapTempo" })}
          onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) send({ type: "tapTempo" }); }}><Timer size={18} />{following ? "DJ" : "Tap"} {bpm}</button>
        <LaserSwitch className="" size={18} />
        <button className="stop" aria-pressed={show.blackout} onClick={() => send({ type: "setBlackout", on: !show.blackout })}><Moon size={18} />Blackout</button>
        <button onClick={() => send({ type: "stopAll" })}><OctagonX size={18} />Stop all</button>
      </div>
    </aside>
  );
}

const clamp = (value: number) => Math.min(1, Math.max(0, value));

/** Moves by as much as the finger moves, so that a touch alone never makes the light jump. */
function Fader({ label, value, speed, flash, onChange }: {
  label: string; value: number; speed?: boolean; flash?: { on: Command; off: Command; held: boolean }; onChange: (value: number) => void;
}) {
  const [dragged, setDragged] = useState<number | null>(null);
  const start = useRef({ y: 0, place: 0 });
  /** Lets go of a flash that is held while the page closes, which happens with a keyboard shortcut. */
  const letGo = useRef<Command | null>(null);
  useEffect(() => () => { if (letGo.current) send(letGo.current); }, []);
  const place = dragged ?? (speed ? placeOf(value) : value);
  const shown = dragged === null ? value : speed ? speedAt(dragged) : dragged;
  const text = speed ? `${Math.round(shown * 100) / 100}x` : `${Math.round(shown * 100)}%`;
  const set = (next: number) => onChange(speed ? speedAt(clamp(next)) : clamp(next));
  const move = (event: PointerEvent<HTMLDivElement>) => {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
    const next = clamp(start.current.place + (start.current.y - event.clientY) / (event.currentTarget.clientHeight - 36));
    setDragged(next);
    set(next);
  };
  const key = (event: KeyboardEvent) => {
    const step = { ArrowUp: 0.02, ArrowRight: 0.02, ArrowDown: -0.02, ArrowLeft: -0.02, PageUp: 0.1, PageDown: -0.1 }[event.key];
    const next = event.key === "Home" ? 0 : event.key === "End" ? 1 : step === undefined ? undefined : place + step;
    if (next === undefined) return;
    event.preventDefault();
    set(next);
  };
  return (
    <div className="touch-fader">
      <span title={label}>{label}</span>
      <div role="slider" tabIndex={0} aria-label={label} aria-orientation="vertical" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(place * 100)} aria-valuetext={text}
        style={{ "--place": place } as CSSProperties} onKeyDown={key}
        onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); start.current = { y: e.clientY, place }; setDragged(place); }}
        onPointerMove={move} onLostPointerCapture={() => setDragged(null)}><i /></div>
      <output>{text}</output>
      {flash ? (
        <button aria-pressed={flash.held} title="Full while you hold it" onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); letGo.current = flash.off; send(flash.on); }}
          onLostPointerCapture={() => { letGo.current = null; send(flash.off); }}>Flash</button>
      ) : <button title="Normal speed" onClick={() => onChange(1)}>1x</button>}
    </div>
  );
}
