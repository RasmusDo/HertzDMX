import { useEffect, useRef, useState } from "react";
import { newGesture, send } from "../store";
import type { Effect, StepPlace } from "../types";

/** Long enough for the engine to answer. After that it must have refused the change. */
const ANSWER_MS = 1000;

// The engine keeps 32-bit numbers, so the last digits differ.
const text = (effect: Effect) => JSON.stringify(effect, (_, value) => (typeof value === "number" ? Math.round(value * 10000) / 10000 : value));
const same = (a: Effect, b: Effect) => text(a) === text(b);

export type Change = (part: Partial<Effect>, gesture?: number) => void;

/** The effect as last changed here, so that a drag follows the hand instead of waiting for the engine. */
export function useDraft(effect: Effect, step?: StepPlace): [Effect, Change] {
  const [draft, setDraft] = useState<Effect | null>(null);
  const latest = useRef(effect);
  latest.current = draft ?? effect;
  useEffect(() => {
    if (!draft) return;
    if (same(draft, effect)) return setDraft(null);
    const timer = setTimeout(() => setDraft(null), ANSWER_MS);
    return () => clearTimeout(timer);
  }, [draft, effect]);
  return [latest.current, (part, gesture = newGesture()) => {
    const next = { ...latest.current, ...part };
    latest.current = next;
    setDraft(next);
    send({ type: "saveEffect", effect: next, step, gesture });
  }];
}
