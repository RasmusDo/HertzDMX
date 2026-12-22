import { type CSSProperties, useEffect, useMemo, useState } from "react";
import { select, send, useApp } from "./store";

const ADDRESSES = Array.from({ length: 512 }, (_, i) => i);
const SOURCES = ["Default", "Scene", "Programmer", "Highlight or held"];

/** All 512 channels of one universe: which light uses each channel, and the value being sent. */
export function UniverseGrid() {
  const [universe, setUniverse] = useState(1);
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const planned = useApp((s) => s.planned);
  const data = useApp((s) => s.live?.universes[universe]);

  const sources = useApp((s) => s.live?.sources[universe]);

  const owners = useMemo(() => {
    const cells: number[][] = ADDRESSES.map(() => []);
    for (const f of show?.project.fixtures ?? []) {
      if (f.universe !== universe) continue;
      const length = show?.project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode]?.channels.length ?? 0;
      for (let i = 0; i < length; i++) cells[f.address - 1 + i]?.push(f.id);
    }
    return cells;
  }, [show?.project, universe]);

  /** A light being dragged, from the cell it was picked up by to the cell under the pointer. */
  const [drag, setDrag] = useState<{ id: number; from: number; to: number } | null>(null);
  const dragged = show?.project.fixtures.find((f) => f.id === drag?.id);
  const length = show?.project.profiles.find((p) => p.id === dragged?.profileId)?.modes[dragged?.mode ?? 0]?.channels.length ?? 0;
  const target = drag && dragged && drag.from !== drag.to
    ? Math.min(513 - length, Math.max(1, dragged.address + drag.to - drag.from)) : null;
  const marked = useMemo(() => new Set(planned.filter((p) => p.universe === universe)
    .flatMap((p) => Array.from({ length: p.channels }, (_, i) => p.address - 1 + i))), [planned, universe]);
  useEffect(() => {
    if (!drag) return;
    const drop = () => {
      if (target !== null) send({ type: "readdress", fixture: drag.id, universe, address: target });
      setDrag(null);
    };
    const cancel = () => setDrag(null);
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", cancel);
    return () => {
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", cancel);
    };
  }, [drag, target, universe]);

  return (
    <div className="universe">
      <header>
        <label>
          Universe
          <input type="number" min={1} max={256} value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
        </label>
        <span className="legend">{SOURCES.map((name, i) => <span key={name} data-source={i}><i />{name}</span>)}</span>
        {target !== null && <span className="hint">Drop to move {dragged?.name} to {target}</span>}
      </header>
      <div className="cells">
        {ADDRESSES.map((i) => {
          const ids = owners[i] ?? [];
          const value = data?.[i] ?? 0;
          const start = ids.length > 0 && ids[0] !== owners[i - 1]?.[0];
          const state = ids.length > 1 ? "clash" : ids.some((id) => selection.includes(id)) ? "picked" : ids.length ? "used" : "";
          return (
            <div key={i} data-source={ids.length ? sources?.[i] : undefined} className={`${state} ${start ? "start" : ""}`} style={{ "--level": `${value / 2.55}%` } as CSSProperties}
              title={ids.map((id) => show?.project.fixtures.find((f) => f.id === id)?.name).join(", ") || undefined}
              data-target={(target === null ? marked.has(i) : i + 1 >= target && i + 1 < target + length) ? "" : undefined}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                select(ids);
                if (ids[0] !== undefined) setDrag({ id: ids[0], from: i, to: i });
              }}
              onPointerEnter={() => setDrag((d) => d && { ...d, to: i })}>
              <small>{i + 1}</small>{ids.length ? value : ""}
            </div>
          );
        })}
      </div>
    </div>
  );
}
