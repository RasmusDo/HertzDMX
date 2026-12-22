import { type CSSProperties, type PointerEvent, useEffect, useMemo, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { lightMenu } from "./lightMenu";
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

  /** The picked lights of this universe being dragged, from the cell under the pointer to where it is now. */
  const [drag, setDrag] = useState<{ ids: number[]; hit: number; from: number; to: number } | null>(null);
  const project = show?.project;
  const dragged = (project?.fixtures ?? []).filter((f) => drag?.ids.includes(f.id)).map((f) => ({
    ...f, length: project?.profiles.find((p) => p.id === f.profileId)?.modes[f.mode]?.channels.length ?? 1,
  }));
  // Stops at the ends of the universe.
  const by = drag && dragged.length ? Math.min(
    ...dragged.map((f) => 513 - f.length - f.address),
    Math.max(...dragged.map((f) => 1 - f.address), drag.to - drag.from),
  ) : 0;
  const target = new Set(by ? dragged.flatMap((f) => Array.from({ length: f.length }, (_, i) => f.address - 1 + by + i)) : []);
  const clash = [...target].some((i) => owners[i]?.some((id) => !drag?.ids.includes(id)));
  const marked = useMemo(() => new Set(planned.filter((p) => p.universe === universe)
    .flatMap((p) => Array.from({ length: p.channels }, (_, i) => p.address - 1 + i))), [planned, universe]);
  useEffect(() => {
    if (!drag) return;
    const drop = () => {
      if (by) send({ type: "moveAddresses", fixtures: drag.ids, by });
      // A press on one of several picked lights picks only that one, unless it was a drag.
      else if (drag.from === drag.to) select([drag.hit]);
      setDrag(null);
    };
    const cancel = () => setDrag(null);
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      cancel();
    };
    window.addEventListener("pointerup", drop);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", escape, true);
    return () => {
      window.removeEventListener("pointerup", drop);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", escape, true);
    };
  }, [drag, by]);

  const press = (event: PointerEvent, ids: number[], cell: number) => {
    if (event.button !== 0) return;
    // Where lights overlap, a picked one stays picked.
    const hit = ids.find((id) => selection.includes(id)) ?? ids[0];
    const adding = event.shiftKey || event.ctrlKey || event.metaKey;
    if (hit === undefined) return adding ? undefined : select([]);
    if (adding) return select(selection.includes(hit) ? selection.filter((id) => id !== hit) : [...selection, hit]);
    const picked = selection.includes(hit) ? selection : [hit];
    if (picked !== selection) select(picked);
    const here = (project?.fixtures ?? []).filter((f) => f.universe === universe && picked.includes(f.id));
    setDrag({ ids: here.map((f) => f.id), hit, from: cell, to: cell });
  };

  return (
    <div className="universe">
      <header>
        <label>
          Universe
          <input type="number" min={1} max={256} value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
        </label>
        <span className="legend">{SOURCES.map((name, i) => <span key={name} data-source={i}><i />{name}</span>)}</span>
        {by !== 0 && (
          <span className={clash ? "conflict" : "hint"}>
            {dragged.length > 1 ? `${dragged.length} lights` : dragged[0]?.name} to {Math.min(...dragged.map((f) => f.address)) + by}{clash && ", which is in use"}
          </span>
        )}
      </header>
      <div className={drag ? "cells dragging" : "cells"}>
        {ADDRESSES.map((i) => {
          const ids = owners[i] ?? [];
          const value = data?.[i] ?? 0;
          const start = ids.length > 0 && ids[0] !== owners[i - 1]?.[0];
          const state = ids.length > 1 ? "clash" : ids.some((id) => selection.includes(id)) ? "picked" : ids.length ? "used" : "";
          return (
            <div key={i} data-source={ids.length ? sources?.[i] : undefined} className={`${state} ${start ? "start" : ""}`} style={{ "--level": `${value / 2.55}%` } as CSSProperties}
              title={ids.map((id) => show?.project.fixtures.find((f) => f.id === id)?.name).join(", ") || undefined}
              data-target={(by ? target : marked).has(i) ? "" : undefined}
              onPointerDown={(e) => press(e, ids, i)}
              onContextMenu={(e) => { if (ids[0] !== undefined) openContextMenu(e, lightMenu(ids.find((id) => selection.includes(id)) ?? ids[0])); }}
              onPointerEnter={() => setDrag((d) => d && { ...d, to: i })}>
              <small>{i + 1}</small>{ids.length ? value : ""}
            </div>
          );
        })}
      </div>
    </div>
  );
}
