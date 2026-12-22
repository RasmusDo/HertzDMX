import { useState } from "react";
import type { Along, Energy, Made } from "./types";
import { partName } from "./words";

const CHOICES: [Energy, string][] = [["calm", "Calm"], ["groove", "Groove"], ["peak", "Peak"]];

interface Props {
  along: Along;
  looks: Made[];
  /** The look in the preview. */
  shown: Made | undefined;
  chosen: Record<number, Energy>;
  onShow: (look: Made) => void;
  onChoose: (part: number, energy: Energy | null) => void;
}

/** The whole song from left to right: how loud it is, and below that the looks that go with it. */
export function Music({ along, looks, shown, chosen, onShow, onChoose }: Props) {
  const [picked, setPicked] = useState(0);
  const start = along.parts[0]?.startMs ?? 0;
  const length = (along.parts.at(-1)?.endMs ?? 0) - start;
  const place = (item: { startMs: number; endMs: number }) => ({ left: `${((item.startMs - start) / length) * 100}%`, width: `${((item.endMs - item.startMs) / length) * 100}%` });
  const index = Math.min(picked, along.parts.length - 1);
  const part = along.parts[index];
  if (!part) return null;
  return (
    <div className="music">
      <div className="parts">
        {along.parts.map((p, i) => (
          <button key={i} className={p.energy} style={place(p)} aria-pressed={i === index} title={partName(p, i)} aria-label={partName(p, i)} onClick={() => setPicked(i)}>
            {p.levels.map((level, bar) => <i key={bar} style={{ height: `${Math.max(4, level * 100)}%` }} />)}
          </button>
        ))}
      </div>
      <div className="placed">
        {along.clips.map((clip) => {
          const look = looks.find((l) => l.scene === clip.scene);
          return look && (
            <button key={clip.startMs} className={look.energy ?? ""} style={place(clip)} title={look.name} aria-label={look.name} aria-pressed={look === shown} onClick={() => onShow(look)}>{look.name}</button>
          );
        })}
      </div>
      <div className="bar">
        <span>{partName(part, index)}</span>
        {CHOICES.map(([energy, label]) => (
          <button key={energy} aria-pressed={part.energy === energy} onClick={() => onChoose(index, energy)}>{label}</button>
        ))}
        {chosen[index] && <button title="Goes back to what Hertz heard" onClick={() => onChoose(index, null)}>Reset</button>}
      </div>
    </div>
  );
}
