import { invoke } from "@tauri-apps/api/core";
import { type FormEvent, memo, type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import { arrange, editPixel, freeOther, guess, makeFine, owners, repeat, setFunction, setZone, setZoneCount, type Shape } from "./adjust";
import { type Category, FUNCTIONS } from "./attributes";
import { NumberField, TextField } from "./fields";
import { type Adjusting, send, useApp } from "./store";
import type { Attribute, Channel, FixtureProfile, Mode } from "./types";

const close = () => useApp.setState({ adjusting: null });
const CATEGORIES: Category[] = ["Dimmer", "Color", "Position", "Beam", "Other"];
const SHAPES: [Shape, string][] = [["row", "Row"], ["column", "Column"], ["grid", "Grid"], ["ring", "Ring"]];
const labelOf = (mode: Mode, pixel: number) => mode.pixels?.[pixel]?.label || String(pixel + 1);

/** Corrects what the channels of a light do, and tries it on a real one. Never opened for lasers. */
export function AdjustDialog({ profile, mode: first, light, onSaved }: Adjusting) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [modes, setModes] = useState(profile.modes);
  const [index, setIndex] = useState(first);
  const [picked, setPicked] = useState<number | null>(null);
  const [testing, setTesting] = useState(false);
  const [levels, setLevels] = useState<ReadonlyMap<number, number>>(new Map());
  const [message, setMessage] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const show = useApp((s) => s.show);
  const tested = show?.project.fixtures.find((f) => f.id === light);
  const count = show?.project.fixtures.filter((f) => f.profileId === profile.id).length ?? 0;
  const mode = modes[index]!;
  const before = profile.modes[index]!;
  // Another mode has other channels than the light listens to.
  const canTest = !!tested && tested.mode === index;
  const zones = mode.pixels ?? [];

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    return () => send({ type: "setTrial", trial: null });
  }, []);
  useEffect(() => {
    if (light === null) return;
    send({ type: "setTrial", trial: testing && canTest ? { fixture: light, mode, zone: picked === null ? null : picked + 1, levels: [...levels] } : null });
  }, [light, testing, canTest, mode, picked, levels]);

  const change = useMemo(() => (next: (mode: Mode) => Mode) => {
    setMessage(null);
    setModes((all) => all.map((m, i) => (i === index ? next(m) : m)));
  }, [index]);
  const setLevel = useMemo(() => (slot: number, level: number) => {
    setTesting(true);
    setPicked(null);
    setLevels((all) => new Map(all).set(slot, level));
  }, []);
  const pick = (zone: number | null) => { setPicked(zone); setLevels(new Map()); };
  const setCount = (zones: number) => { pick(null); change((m) => setZoneCount(m, Math.min(512, Math.max(0, Math.round(zones))))); };

  const find = () => {
    const found = guess(mode);
    pick(null);
    if (found) change(() => found);
    setMessage(found ? null : "No color or dimmer repeats. Choose the functions of one zone first, then fill in the others.");
  };
  const save = async (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    try {
      const saved = await invoke<FixtureProfile>("library_adjust", { old: profile, new: { ...profile, modes } });
      if (count) send({ type: "adjust", from: profile.id, profile: saved });
      onSaved?.(saved);
      close();
    } catch (reason) {
      setMessage(String(reason));
      setSaving(false);
    }
  };

  // The channels of a zone can be far down in the list.
  const list = useRef<HTMLTableSectionElement>(null);
  useEffect(() => {
    if (picked !== null) list.current?.querySelector(".lit")?.scrollIntoView({ block: "center" });
  }, [picked]);

  const own = useMemo(() => owners(mode), [mode]);
  const names = zones.map((_, i) => labelOf(mode, i)).join("\n");
  return (
    <dialog ref={dialog} className="adjust" onClose={close}>
      <form onSubmit={(e) => void save(e)}>
        <h2>Adjust {profile.manufacturer} {profile.name}</h2>
        <div className="bar">
          <label>
            Mode
            <select value={index} onChange={(e) => { setIndex(Number(e.target.value)); pick(null); }}>
              {modes.map((m, i) => <option key={i} value={i}>{m.name} ({m.channels.length} ch)</option>)}
            </select>
          </label>
          {tested && (
            <label className="check" title={canTest ? "Takes over this light until you close the window" : `${tested.name} is in another mode`}>
              <input type="checkbox" disabled={!canTest} checked={testing && canTest} onChange={(e) => { setTesting(e.target.checked); setLevels(new Map()); }} />Test on {tested.name}
            </label>
          )}
          {testing && canTest && (show?.blackout || show?.grandMaster === 0) && <span className="hint">The light stays dark because {show.blackout ? "blackout is on" : "the grand master is down"}.</span>}
        </div>
        <div className="parts">
          <div className="channels">
            <table>
              <thead><tr><th>Ch</th><th>Function</th><th>Zone</th><th>Name</th>{canTest && <th>Test</th>}</tr></thead>
              <tbody ref={list}>
                {mode.channels.map((channel, slot) => (
                  <Row key={slot} slot={slot} address={canTest ? tested.address + slot : null} channel={channel} before={before} zones={names} first={slot === 0} part={own[slot] !== slot}
                    lit={picked !== null && channel.pixel === picked} level={canTest ? levels.get(slot) ?? 0 : null} change={change} onLevel={setLevel} />
                ))}
              </tbody>
            </table>
          </div>
          <div className="zones">
            <div className="bar">
              <label>Zones<NumberField label="Zones" min={0} max={512} value={zones.length} onChange={setCount} /></label>
              <button type="button" title="Makes a zone of every color or dimmer that comes back" onClick={find}>Find zones</button>
            </div>
            {zones.length > 1 ? (
              <>
                <ZoneMap mode={mode} picked={picked} onPick={(zone) => pick(zone === picked ? null : zone)} onMove={(zone, x, y) => change((m) => editPixel(m, zone, { x, y }))} />
                <Arrange count={zones.length} onChange={(shape, columns) => change((m) => arrange(m, shape, columns))} />
                {picked === null ? <p className="hint">Drag a zone to where it is on the light. Click it to {canTest && testing ? "light it up" : "see its channels"}.</p> : (
                  <label>Name of the zone<TextField label="Name of the zone" value={labelOf(mode, picked)} onChange={(label) => change((m) => editPixel(m, picked, { label }))} /></label>
                )}
              </>
            ) : <p className="hint">This light has no zones. Give it some when parts of it can have their own color or brightness.</p>}
            <Fill key={index} mode={mode} onFill={(from, length, times) => { pick(null); change((m) => repeat(m, from, length, times)); }} />
          </div>
        </div>
        {message && <p className="error" role="alert">{message}</p>}
        <p className="hint">Hertz saves this in your library, for every show. {count > 0 && `${count === 1 ? "The light" : `All ${count} lights`} of this type in this show ${count === 1 ? "changes" : "change"} too.`}</p>
        <footer>
          <button type="button" disabled={modes === profile.modes} onClick={() => { setModes(profile.modes); setMessage(null); pick(null); }}>Start over</button>
          <span />
          <button type="button" onClick={() => dialog.current?.close()}>Cancel</button>
          <button className="primary" disabled={saving || modes === profile.modes}>Save</button>
        </footer>
      </form>
    </dialog>
  );
}

interface RowProps {
  slot: number; address: number | null; channel: Channel; before: Mode; first: boolean;
  /** Names of the zones, one a line. */
  zones: string;
  /** A fine byte, which follows its channel. */
  part: boolean;
  lit: boolean;
  /** Null when there is no light to test on. */
  level: number | null;
  change: (next: (mode: Mode) => Mode) => void;
  onLevel: (slot: number, level: number) => void;
}

/** Only drawn again when its own channel changes, because a light can have hundreds. */
const Row = memo(function Row({ slot, address, channel, before, zones, first, part, lit, level, change, onLevel }: RowProps) {
  const { attribute } = channel;
  const number = slot + 1;
  const other = attribute.startsWith("other");
  const choose = (value: string) => change((mode) => {
    if (value === "fine") return makeFine(mode, slot);
    const old = before.channels[slot]!;
    const wanted = value !== "other" ? value as Attribute : old.attribute.startsWith("other") && !old.fine ? old.attribute : freeOther(mode);
    // A fine byte that gets a function of its own must not take its channel along.
    const free = part ? { ...mode, channels: mode.channels.map((c, i) => (i === slot ? { attribute: "unused" as const, fine: 0, default: 0, pixel: c.pixel } : c)) } : mode;
    return setFunction(free, slot, wanted, before);
  });
  return (
    <tr className={lit ? "lit" : undefined}>
      <td title={address === null ? undefined : `Address ${address}`}>{number}</td>
      <td>
        <select aria-label={`Function of channel ${number}`} value={part ? "fine" : other ? "other" : attribute} onChange={(e) => choose(e.target.value)}>
          <option value="unused">Unused</option>
          {(!first || part) && <option value="fine">Fine, for the channel before</option>}
          {CATEGORIES.map((category) => (
            <optgroup key={category} label={category}>
              {FUNCTIONS.filter((f) => f.category === category).map((f) => <option key={f.attribute} value={f.attribute}>{f.label}</option>)}
              {category === "Other" && <option value="other">Something else</option>}
            </optgroup>
          ))}
        </select>
      </td>
      <td>
        <select aria-label={`Zone of channel ${number}`} disabled={part || !zones} value={channel.pixel === undefined ? 0 : channel.pixel + 1} onChange={(e) => change((m) => setZone(m, slot, Number(e.target.value)))}>
          <option value={0}>Whole light</option>
          {zones && zones.split("\n").map((name, i) => <option key={i} value={i + 1}>{name}</option>)}
        </select>
      </td>
      <td>{!part && <TextField empty label={`Name of channel ${number}`} value={channel.label ?? ""} onChange={(label) => change((m) => ({ ...m, channels: m.channels.map((c, i) => (i === slot ? { ...c, label } : c)) }))} />}</td>
      {level !== null && <td className="test"><input type="range" min={0} max={255} aria-label={`Test channel ${number}`} value={level} onChange={(e) => onLevel(slot, e.target.valueAsNumber)} /><span>{level}</span></td>}
    </tr>
  );
});

function Arrange({ count, onChange }: { count: number; onChange: (shape: Shape, columns: number) => void }) {
  const [columns, setColumns] = useState(Math.ceil(Math.sqrt(count)));
  return (
    <div className="bar">
      {SHAPES.map(([shape, label]) => <button key={shape} type="button" onClick={() => onChange(shape, columns)}>{label}</button>)}
      <label className="check">Columns<NumberField label="Columns in the grid" min={1} max={count} value={columns} onChange={(n) => setColumns(Math.max(1, Math.round(n)))} /></label>
    </div>
  );
}

/** One described zone is enough for a light that repeats it. */
function Fill({ mode, onFill }: { mode: Mode; onFill: (from: number, length: number, times: number) => void }) {
  const total = mode.channels.length;
  const known = mode.channels.findIndex((c) => c.pixel === 0);
  const [from, setFrom] = useState(known < 0 ? 1 : known + 1);
  const [length, setLength] = useState(Math.max(1, mode.channels.filter((c) => c.pixel === 0).length));
  const most = Math.floor((total - from + 1) / length);
  const [times, setTimes] = useState(mode.pixels?.length || most);
  const fits = from >= 1 && length >= 1 && times >= 2 && times <= most;
  const field = (label: string, value: number, set: (value: number) => void) => (
    <label>{label}<input type="number" min={1} max={total} value={value || ""} onChange={(e) => set(Math.round(e.target.valueAsNumber) || 0)} /></label>
  );
  return (
    <fieldset>
      <legend>Describe one zone, fill in the others</legend>
      {field("First channel", from, setFrom)}
      {field("Channels in a zone", length, setLength)}
      {field("Number of zones", times, setTimes)}
      <button type="button" disabled={!fits} title={fits ? undefined : "They do not fit in this mode"} onClick={() => onFill(from - 1, length, times)}>Fill in</button>
    </fieldset>
  );
}

/** The zones as they are on the light. Dragging moves one in half steps. */
function ZoneMap({ mode, picked, onPick, onMove }: { mode: Mode; picked: number | null; onPick: (zone: number) => void; onMove: (zone: number, x: number, y: number) => void }) {
  const zones = mode.pixels!;
  const svg = useRef<SVGSVGElement>(null);
  const [drag, setDrag] = useState<{ zone: number; dx: number; dy: number; moved: boolean; view: number[] } | null>(null);
  const side = (at: "x" | "y", size: "width" | "height") => {
    const low = Math.min(...zones.map((p) => p[at] - (p[size] ?? 1) / 2)) - 0.6;
    return [low, Math.max(...zones.map((p) => p[at] + (p[size] ?? 1) / 2)) + 0.6 - low] as const;
  };
  const [[left, width], [top, height]] = [side("x", "width"), side("y", "height")];
  // It stays still during a drag, or the zone would run away from the pointer.
  const view = drag?.view ?? [left, top, width, height];
  const at = (event: PointerEvent) => {
    const matrix = svg.current?.getScreenCTM()?.inverse();
    return matrix ? new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix) : { x: 0, y: 0 };
  };
  const down = (event: PointerEvent, zone: number) => {
    if (event.button) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    const { x, y } = at(event);
    setDrag({ zone, dx: zones[zone]!.x - x, dy: zones[zone]!.y - y, moved: false, view });
  };
  const move = (event: PointerEvent) => {
    if (!drag) return;
    const { x, y } = at(event);
    const [toX, toY] = [Math.round((x + drag.dx) * 2) / 2, Math.round((y + drag.dy) * 2) / 2];
    const from = zones[drag.zone]!;
    if (!drag.moved && Math.hypot(toX - from.x, toY - from.y) < 0.5) return;
    if (!drag.moved) setDrag({ ...drag, moved: true });
    if (toX !== from.x || toY !== from.y) onMove(drag.zone, toX, toY);
  };
  const up = () => {
    if (drag && !drag.moved) onPick(drag.zone);
    setDrag(null);
  };
  return (
    <svg ref={svg} className="zone-map" viewBox={view.join(" ")} onPointerMove={move} onPointerUp={up} onPointerCancel={() => setDrag(null)}>
      {zones.map((p, i) => (
        <g key={i} role="button" tabIndex={0} aria-label={`Zone ${labelOf(mode, i)}`} aria-pressed={i === picked} onPointerDown={(e) => down(e, i)}
          onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onPick(i); } }}>
          <rect x={p.x - (p.width ?? 1) / 2 + 0.05} y={p.y - (p.height ?? 1) / 2 + 0.05} width={(p.width ?? 1) - 0.1} height={(p.height ?? 1) - 0.1} rx={0.12} />
          <text x={p.x} y={p.y} fontSize={Math.min(0.5, 1.5 / labelOf(mode, i).length)}>{labelOf(mode, i)}</text>
        </g>
      ))}
    </svg>
  );
}
