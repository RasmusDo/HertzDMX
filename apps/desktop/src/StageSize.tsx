import { useRef } from "react";
import { newGesture, send, useApp } from "./store";

/** The same as STAGE_SIZES in hertz-model, as powers of two, so that half and double are equally far from normal. */
const RANGE = { min: -1, max: 2, step: 0.05 };
/** In steps of 5%. */
export const sizeAt = (place: number) => Math.round(2 ** place * 20) / 20;

/** Changes how large lights are drawn on the stage. Part of the menu that a right-click on them opens. */
export function StageSize({ ids }: { ids: number[] }) {
  const fixtures = useApp((s) => s.show!.project.fixtures);
  /** One change, however often the slider moves, so that one undo takes it back. */
  const gesture = useRef(newGesture());
  const sizes = fixtures.filter((f) => ids.includes(f.id)).map((f) => f.size);
  if (!sizes.length) return null;
  const [low, high] = [Math.min(...sizes), Math.max(...sizes)].map((size) => Math.round(size * 100));
  const set = (size: number) => send({ type: "setSize", fixtures: ids, size, gesture: gesture.current });
  return (
    <div className="stage-size">
      <span>Size</span>
      <input type="range" {...RANGE} aria-label="Size on the stage" aria-valuetext={`${high}%`} value={Math.log2(sizes[0]!)} onChange={(e) => set(sizeAt(e.target.valueAsNumber))} />
      <output>{low === high ? `${high}%` : `${low} to ${high}%`}</output>
      <button disabled={low === 100 && high === 100} title="Back to the normal size" onClick={() => set(1)}>Reset</button>
    </div>
  );
}
