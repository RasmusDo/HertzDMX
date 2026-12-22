import { type CSSProperties, type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { hueOf } from "./lightColor";
import { lightMenu } from "./lightMenu";
import { words } from "./mappings";
import { select, send, useApp } from "./store";
import { covers, lightOf, wholeLights, zoneId, zonesOf } from "./zones";

const ADDRESSES = Array.from({ length: 512 }, (_, i) => i);
const SOURCES = ["Default", "Scene", "Programmer", "Highlight or held"];

const CELL_WIDTH = 32;
const VIEW = "hertz.universeView";

/** All 512 channels of one universe: which light uses each channel, or the value being sent. */
export function UniverseGrid() {
  const [universe, setUniverse] = useState(1);
  const [values, setValues] = useState(() => localStorage.getItem(VIEW) === "values");
  const cells = useRef<HTMLDivElement>(null);
  const [columns, setColumns] = useState(16);
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => setColumns(Math.max(1, Math.floor(entry!.contentRect.width / CELL_WIDTH))));
    observer.observe(cells.current!);
    return () => observer.disconnect();
  }, []);
  const chooseView = (next: boolean) => { setValues(next); localStorage.setItem(VIEW, next ? "values" : "lights"); };
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  /** Lights with a selected zone count too. */
  const chosen = wholeLights(selection);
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
    const hit = ids.find((id) => chosen.includes(id)) ?? ids[0];
    const adding = event.shiftKey || event.ctrlKey || event.metaKey;
    if (hit === undefined) return adding ? undefined : select([]);
    if (adding) return select(chosen.includes(hit) ? selection.filter((id) => lightOf(id) !== hit) : [...selection, hit]);
    const picked = chosen.includes(hit) ? selection : [hit];
    if (picked !== selection) select(picked);
    const here = (project?.fixtures ?? []).filter((f) => f.universe === universe && wholeLights(picked).includes(f.id));
    setDrag({ ids: here.map((f) => f.id), hit, from: cell, to: cell });
  };

  return (
    <div className="universe">
      <header>
        <label>
          Universe
          <input type="number" min={1} max={256} value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
        </label>
        <span className="views" role="group" aria-label="What the map shows">
          <button aria-pressed={!values} title="Shows which light uses each address" onClick={() => chooseView(false)}>Lights</button>
          <button aria-pressed={values} title="Shows the value being sent to each address" onClick={() => chooseView(true)}>Values</button>
        </span>
        {values && <span className="legend">{SOURCES.map((name, i) => <span key={name} data-source={i}><i />{name}</span>)}</span>}
        {by !== 0 && (
          <span className={clash ? "conflict" : "hint"}>
            {dragged.length > 1 ? `${dragged.length} lights` : dragged[0]?.name} to {Math.min(...dragged.map((f) => f.address)) + by}{clash && ", which is in use"}
          </span>
        )}
      </header>
      <div ref={cells} className={`cells ${values ? "" : "by-light"} ${drag ? "dragging" : ""}`} style={{ gridTemplateColumns: `repeat(${columns}, 1fr)` }}>
        {ADDRESSES.map((i) => {
          const ids = owners[i] ?? [];
          const value = data?.[i] ?? 0;
          const owner = ids.length ? project?.fixtures.find((f) => f.id === ids[0]) : undefined;
          const channel = owner && project?.profiles.find((p) => p.id === owner.profileId)?.modes[owner.mode]?.channels[i + 1 - owner.address];
          const last = owner ? owner.address - 1 + (project?.profiles.find((p) => p.id === owner.profileId)?.modes[owner.mode]?.channels.length ?? 1) : 0;
          // The name stands at the first channel, and again where a light continues on the next row.
          const named = !values && owner && ids.length === 1 && (owners[i - 1]?.[0] !== owner.id || owners[i - 1]!.length > 1 || i % columns === 0);
          const start = ids.length > 0 && ids[0] !== owners[i - 1]?.[0];
          // Of a light with selected zones, only their channels.
          const part = owner && (channel?.pixel === undefined || !zonesOf(project!, owner).length ? owner.id : zoneId(owner.id, channel.pixel + 1));
          const state = ids.length > 1 ? "clash" : part !== undefined && covers(selection, part) ? "picked" : ids.length ? "used" : "";
          return (
            <div key={i} data-source={ids.length ? sources?.[i] : undefined} className={`${state} ${start ? "start" : ""}`} 
              style={{ "--level": `${value / 2.55}%`, "--hue": owner && hueOf(owner.id) } as CSSProperties}
              title={owner && [
                ids.map((id) => project?.fixtures.find((f) => f.id === id)?.name).join(" and "),
                ids.length === 1 && channel ? `Channel ${i + 2 - owner.address}: ${channel.label || words(channel.attribute)}${channel.fine ? " (fine)" : ""}` : null, `Sending ${value}`,
              ].filter(Boolean).join("\n")}
              data-target={(by ? target : marked).has(i) ? "" : undefined}
              onPointerDown={(e) => press(e, ids, i)}
              onContextMenu={(e) => { if (ids[0] !== undefined) openContextMenu(e, lightMenu(ids.find((id) => chosen.includes(id)) ?? ids[0])); }}
              onPointerEnter={() => setDrag((d) => d && { ...d, to: i })}>
              <small>{i + 1}</small>
              {values && ids.length ? value : ""}
              {named && <span style={{ width: `${Math.min(last - i, columns - (i % columns)) * 100}%` }}>{owner.id} {owner.name}</span>}
            </div>
          );
        })}
      </div>
    </div>
  );
}
