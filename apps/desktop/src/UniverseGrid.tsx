import { type CSSProperties, useMemo, useState } from "react";
import { select, useApp } from "./store";

const ADDRESSES = Array.from({ length: 512 }, (_, i) => i);

/** All 512 channels of one universe: which light uses each channel, and the value being sent. */
export function UniverseGrid() {
  const [universe, setUniverse] = useState(1);
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const data = useApp((s) => s.live?.universes[universe]);

  const owners = useMemo(() => {
    const cells: number[][] = ADDRESSES.map(() => []);
    for (const f of show?.project.fixtures ?? []) {
      if (f.universe !== universe) continue;
      const length = show?.project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode]?.channels.length ?? 0;
      for (let i = 0; i < length; i++) cells[f.address - 1 + i]?.push(f.id);
    }
    return cells;
  }, [show?.project, universe]);

  return (
    <div className="universe">
      <header>
        <label>
          Universe
          <input type="number" min={1} max={256} value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
        </label>
      </header>
      <div className="cells">
        {ADDRESSES.map((i) => {
          const ids = owners[i] ?? [];
          const value = data?.[i] ?? 0;
          const start = ids.length > 0 && ids[0] !== owners[i - 1]?.[0];
          const state = ids.length > 1 ? "clash" : ids.some((id) => selection.includes(id)) ? "picked" : ids.length ? "used" : "";
          return (
            <div key={i} className={`${state} ${start ? "start" : ""}`} style={{ "--level": `${value / 2.55}%` } as CSSProperties}
              title={ids.map((id) => show?.project.fixtures.find((f) => f.id === id)?.name).join(", ") || undefined}
              onClick={() => select(ids)}>
              <small>{i + 1}</small>{ids.length ? value : ""}
            </div>
          );
        })}
      </div>
    </div>
  );
}
