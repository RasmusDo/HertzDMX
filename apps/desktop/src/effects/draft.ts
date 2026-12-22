import { useEffect, useRef, useState } from "react";
import { newGesture, send } from "../store";
import type { Effect, StepPlace } from "../types";
import { textOf } from "./shapes";

/** Long enough for the engine to answer. After that it must have refused the change. */
const ANSWER_MS = 1000;

const same = (a: Effect, b: Effect) => textOf(a) === textOf(b);

export type Change = (part: Partial<Effect>, gesture?: number) => void;

/** The effects as last changed here, so that a drag follows the hand instead of waiting for the engine. */
export function useDrafts(effects: Effect[], step?: StepPlace): [Effect[], (id: number, part: Partial<Effect>, gesture?: number) => void] {
  const [drafts, setDrafts] = useState<Effect[]>([]);
  const latest = useRef(drafts);
  latest.current = drafts;
  useEffect(() => {
    if (!drafts.length) return;
    const waiting = drafts.filter((d) => effects.some((e) => e.id === d.id && !same(d, e)));
    if (waiting.length < drafts.length) return setDrafts(waiting);
    const timer = setTimeout(() => setDrafts([]), ANSWER_MS);
    return () => clearTimeout(timer);
  }, [drafts, effects]);
  return [effects.map((e) => drafts.find((d) => d.id === e.id) ?? e), (id, part, gesture = newGesture()) => {
    const old = latest.current.find((d) => d.id === id) ?? effects.find((e) => e.id === id);
    if (!old) return;
    const next = { ...old, ...part };
    latest.current = [...latest.current.filter((d) => d.id !== id), next];
    setDrafts(latest.current);
    send({ type: "saveEffect", effect: next, step, gesture });
  }];
}
