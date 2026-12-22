import { Siren, ShieldCheck } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { hasLasers } from "./laser";
import { send, useApp } from "./store";

const HOLD_MS = 800;

/** Cuts every laser with one press. Turning them on takes a longer one, so that a second press in a hurry never does. */
export function LaserSwitch({ className, size }: { className: string; size: number }) {
  const on = useApp((s) => s.show?.lasers ?? false);
  const needed = useApp((s) => hasLasers(s.show?.project.fixtures ?? []));
  const [holding, setHolding] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  /** The press that cut the lasers must not turn them on again when it is held. */
  const start = () => {
    if (on) return send({ type: "setLasers", on: false });
    window.clearTimeout(timer.current);
    setHolding(true);
    timer.current = window.setTimeout(() => {
      setHolding(false);
      send({ type: "setLasers", on: true });
    }, HOLD_MS);
  };
  const stop = () => {
    window.clearTimeout(timer.current);
    setHolding(false);
  };
  useEffect(() => () => window.clearTimeout(timer.current), []);
  if (!needed) return null;
  const Icon = on ? Siren : ShieldCheck;
  return (
    <button className={`${className} laser-switch${on ? " on" : ""}${holding ? " holding" : ""}`}
      title={on ? "Turns every laser off at once. In an emergency, use the emergency stop or the power switch." : "Hold to let the lasers give light"}
      onPointerDown={(e) => { if (e.button === 0) start(); }} onPointerUp={stop} onPointerLeave={stop} onPointerCancel={stop}
      onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) start(); }} onKeyUp={stop} onBlur={stop}>
      <Icon size={size} />{on ? "Cut lasers" : holding ? "Keep holding" : "Lasers off"}
    </button>
  );
}
