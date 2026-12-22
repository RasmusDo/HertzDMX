import { Plus, Trash2 } from "lucide-react";
import { type ReactNode, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { NumberField, TextField } from "./fields";
import { send, useApp } from "./store";
import type { Master } from "./types";

/** Scales light, effect speed or tempo for part of the show. */
export function Masters() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const live = useApp((s) => s.live?.beats);
  if (!show) return null;
  const { masters } = show.project;
  const of = (type: Master["kind"]["type"]) => masters.filter((m) => m.kind.type === type);
  const add = (name: string, kind: Master["kind"]) => send({ type: "saveMaster", master: { id: 0, name: `${name} ${of(kind.type).length + 1}`, kind } });
  const held = (id: number) => show.heldMasters[id] !== undefined;
  return (
    <div className="panel masters">
      <Title text="Group masters" action="Add" disabled={!selection.length} title="Makes a master for the selected lights"
        onAdd={() => add("Master", { type: "group", fixtures: selection, groups: [] })} />
      {!of("group").length && <p className="hint">Select lights, then add a master that dims only them.</p>}
      {of("group").map((m) => (
        <Row key={m.id} master={m}>
          <Slider label={m.name} max={1} value={show.groupMasters[m.id] ?? 1} text={(v) => `${Math.round(v * 100)}%`}
            onChange={(value) => send({ type: "setGroupMaster", master: m.id, value })} />
          <button title="Full while you hold it" aria-pressed={held(m.id)}
            onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); send({ type: "holdMaster", master: m.id, value: 1 }); }}
            onLostPointerCapture={() => send({ type: "holdMaster", master: m.id, value: null })}>Flash</button>
        </Row>
      ))}

      <Title text="Speed of effects and scenes" action="Add" title="Makes a speed that chosen effects and scenes follow" onAdd={() => add("Speed", { type: "speed" })} />
      {[null, ...of("speed")].map((m) => (
        <Row key={m?.id ?? 0} master={m} name="Main speed">
          <Slider label={m?.name ?? "Main speed"} max={10} value={show.speeds[m?.id ?? 0] ?? 1} text={(v) => `${Math.round(v * 100) / 100}x`}
            onChange={(value) => send({ type: "setSpeed", master: m?.id ?? 0, value })} />
          <button title="Normal speed" onClick={() => send({ type: "setSpeed", master: m?.id ?? 0, value: 1 })}>1x</button>
        </Row>
      ))}

      <Title text="Tempo" action="Add" title="Makes a tempo that chosen effects and scenes follow" onAdd={() => add("Tempo", { type: "beat" })} />
      {[null, ...of("beat")].map((m) => {
        const master = m?.id ?? 0;
        const beat = live?.find((b) => b.master === master);
        return (
          <Row key={master} master={m} name="Main tempo">
            <NumberField label="Beats per minute" value={Math.round((beat?.bpm ?? 120) * 10) / 10} min={1} max={360} onChange={(bpm) => send({ type: "setTempo", master, bpm })} />
            <div className="joined">
              <button className={((beat?.beat ?? 0) % 1) < 0.25 ? "lit" : ""} title="Press on each beat" onPointerDown={() => send({ type: "tapTempo", master })}
                onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) send({ type: "tapTempo", master }); }}>Tap</button>
              <button title="Makes this moment the start of a beat" onPointerDown={() => send({ type: "syncBeat", master })}
                onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) send({ type: "syncBeat", master }); }}>Sync</button>
              <button title="Half the tempo" onClick={() => send({ type: "scaleTempo", master, factor: 0.5 })}>÷2</button>
              <button title="Double the tempo" onClick={() => send({ type: "scaleTempo", master, factor: 2 })}>×2</button>
            </div>
          </Row>
        );
      })}
    </div>
  );
}

function Title({ text, action, title, disabled, onAdd }: { text: string; action: string; title: string; disabled?: boolean; onAdd: () => void }) {
  return <div className="bar"><h3>{text}</h3><span className="space" /><button disabled={disabled} title={title} onClick={onAdd}><Plus size={12} /> {action}</button></div>;
}

function Row({ master, name, children }: { master: Master | null; name?: string; children: ReactNode }) {
  return (
    <div className="master-row" onContextMenu={(e) => {
      if (master) openContextMenu(e, [{ label: "Delete", danger: true, run: () => send({ type: "deleteMaster", master: master.id }) }]);
    }}>
      {master ? <TextField label="Name" value={master.name} onChange={(text) => send({ type: "saveMaster", master: { ...master, name: text } })} /> : <span>{name}</span>}
      {children}
      {master && <button aria-label={`Delete ${master.name}`} title="Delete" onClick={() => send({ type: "deleteMaster", master: master.id })}><Trash2 size={12} /></button>}
    </div>
  );
}

function Slider({ label, value, max, text, onChange }: { label: string; value: number; max: number; text: (value: number) => string; onChange: (value: number) => void }) {
  // While dragging, the slider follows the hand instead of waiting for the engine to answer.
  const [dragged, setDragged] = useState<number | null>(null);
  const shown = dragged ?? value;
  const drop = () => setDragged(null);
  return (
    <>
      <input type="range" aria-label={label} min={0} max={max} step={max / 200} value={shown}
        onChange={(e) => { setDragged(e.target.valueAsNumber); onChange(e.target.valueAsNumber); }} onPointerUp={drop} onKeyUp={drop} onBlur={drop} />
      <output>{text(shown)}</output>
    </>
  );
}

/** Lets an effect or scene follow another master than the main one. */
export function MasterChoice({ type, value, onChange }: { type: "speed" | "beat"; value: number | null; onChange: (master: number | null) => void }) {
  const masters = useApp((s) => s.show?.project.masters)?.filter((m) => m.kind.type === type);
  if (!masters?.length) return null;
  const label = type === "speed" ? "Speed" : "Tempo";
  return (
    <label className="bar">
      {label}
      <select value={value ?? ""} onChange={(e) => onChange(e.target.value ? Number(e.target.value) : null)}>
        <option value="">Main</option>
        {masters.map((m) => <option key={m.id} value={m.id}>{m.name}</option>)}
      </select>
    </label>
  );
}
