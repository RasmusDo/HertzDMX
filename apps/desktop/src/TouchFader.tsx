import { type CSSProperties, type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { placeOf, speedAt } from "./speedFader";
import { send } from "./store";
import type { Command } from "./types";

/** Not the press that opens the menu, which on a Mac can also be a click with Ctrl. */
export const isMainButton = (event: PointerEvent) => event.button === 0 && !event.ctrlKey;

const clamp = (value: number) => Math.min(1, Math.max(0, value));

/** Moves by as much as the finger moves, so that a touch alone never makes the light jump. */
export function Fader({ label, value, speed, flash, disabled, onChange }: {
  label: string; value: number; speed?: boolean; flash?: { on: Command; off: Command; held: boolean };
  /** It has nothing to act on now, such as the level of a scene that is not running. */
  disabled?: boolean; onChange: (value: number) => void;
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
    <div className={disabled ? "touch-fader disabled" : "touch-fader"}>
      <span title={label}>{label}</span>
      <div role="slider" tabIndex={disabled ? -1 : 0} aria-disabled={disabled} aria-label={label} aria-orientation="vertical" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(place * 100)} aria-valuetext={text}
        style={{ "--place": place } as CSSProperties} onKeyDown={disabled ? undefined : key}
        onPointerDown={(e) => { if (disabled || !isMainButton(e)) return; e.currentTarget.setPointerCapture(e.pointerId); start.current = { y: e.clientY, place }; setDragged(place); }}
        onPointerMove={move} onLostPointerCapture={() => setDragged(null)}><i /></div>
      <output>{disabled ? "" : text}</output>
      {flash ? (
        <button aria-pressed={flash.held} title="Full while you hold it" onPointerDown={(e) => { if (!isMainButton(e)) return; e.currentTarget.setPointerCapture(e.pointerId); letGo.current = flash.off; send(flash.on); }}
          onLostPointerCapture={() => { letGo.current = null; send(flash.off); }}>Flash</button>
      ) : speed && <button title="Normal speed" onClick={() => onChange(1)}>1x</button>}
    </div>
  );
}
