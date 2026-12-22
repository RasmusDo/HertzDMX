import { invoke } from "@tauri-apps/api/core";
import { Plus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { learn } from "./keys";
import { actionFrom, actionValue, addLayer, addMapping, changeMapping, describe, removeLayer, removeMapping, shape, words } from "./mappings";
import { send, showError, useApp } from "./store";
import { nameOf } from "./touchActions";
import type { Attribute, Control, ControlMap, Mapping } from "./types";

const save = (controls: ControlMap) => send({ type: "setControls", controls });

function usePorts() {
  const [ports, setPorts] = useState<Record<string, string>>({});
  useEffect(() => {
    invoke<{ ports: Record<string, string> }>("control_settings").then((s) => setPorts(s.ports)).catch(showError);
  }, []);
  const choose = (device: string, port: string) => {
    const next = { ...ports };
    if (port) next[device] = port;
    else delete next[device];
    setPorts(next);
    invoke("set_control_settings", { settings: { ports: next } }).catch(showError);
  };
  return [ports, choose] as const;
}

function Level({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    const number = Number(typed);
    if (typed?.trim() && Number.isFinite(number)) onChange(Math.min(100, Math.max(0, number)) / 100);
    setTyped(null);
  };
  return (
    <input className="percent" inputMode="numeric" aria-label={label} title={`${label}, in percent`} value={typed ?? Math.round(value * 100)}
      onFocus={(e) => e.target.select()} onChange={(e) => setTyped(e.target.value)} onBlur={commit}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />
  );
}

/** Only for a button that works something with a state. */
export function ButtonModeSelect({ mapping: { control, action, button }, onChange }: { mapping: Mapping; onChange: (button: Mapping["button"]) => void }) {
  if ((control.type === "midi" && control.kind.type !== "button") || shape(action) === "trigger") return null;
  return (
    <select aria-label="Button" value={button} onChange={(e) => onChange(e.target.value as Mapping["button"])}>
      <option value="toggle">Press on, press off</option>
      <option value="hold">On while held</option>
    </select>
  );
}

function Row({ map, mapping }: { map: ControlMap; mapping: Mapping }) {
  const project = useApp((s) => s.show!.project);
  const selection = useApp((s) => s.selection);
  const { action, control } = mapping;
  const change = (part: Partial<Mapping>) => save(changeMapping(map, mapping.id, part));

  const targets = action.type === "level" ? action.fixtures : selection;
  const attributes: Attribute[] = [...new Set(project.fixtures.filter((f) => targets.includes(f.id)).flatMap((f) =>
    project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode]?.channels.map((c) => c.attribute) ?? [],
  ))].filter((a) => a !== "unused");
  if (action.type === "level" && !attributes.includes(action.attribute)) attributes.push(action.attribute);

  const hasLevel = shape(action) === "level";
  const value = actionValue(action);
  const names = targets.map((id) => project.fixtures.find((f) => f.id === id)?.name ?? "a removed light").join(", ");

  return (
    <tr onContextMenu={(e) => openContextMenu(e, [{ label: "Delete", danger: true, run: () => save(removeMapping(map, mapping.id)) }])}>
      <td>{describe(control)}</td>
      <td>
        <select aria-label="Action" value={value}
          onChange={(e) => change({ action: actionFrom(e.target.value, selection, attributes[0] ?? "dimmer") })}>
          <option value="blackout">Blackout</option>
          <option value="grandMaster">Grand master</option>
          <option value="level" disabled={action.type !== "level" && !selection.length}>Level of the selected lights</option>
          <option value="clearProgrammer">Clear programmer</option>
          <option value="blind">Blind</option>
          <option value="undo">Undo</option>
          <option value="redo">Redo</option>
          <optgroup label="Tempo and speed">
            <option value="tapTempo 0">Tap tempo</option>
            <option value="syncBeat 0">Sync to the beat</option>
            <option value="doubleTempo 0">Double tempo</option>
            <option value="halfTempo 0">Half tempo</option>
            <option value="speed 0">Effect speed</option>
          </optgroup>
          <optgroup label="Scenes">
            <option value="stopAll">Stop all scenes and timelines</option>
            {project.scenes.flatMap((s) => [
              <option key={`scene ${s.id}`} value={`scene ${s.id}`}>Start {s.name}</option>,
              <option key={`nextStep ${s.id}`} value={`nextStep ${s.id}`}>Next step in {s.name}</option>,
              <option key={`pauseScene ${s.id}`} value={`pauseScene ${s.id}`}>Pause {s.name}</option>,
              <option key={`sceneLevel ${s.id}`} value={`sceneLevel ${s.id}`}>Level of {s.name}</option>,
            ])}
          </optgroup>
          {project.timelines.length > 0 && (
            <optgroup label="Timelines">
              <option value="pauseTimeline">Pause the timeline</option>
              {project.timelines.map((t) => <option key={t.id} value={`timeline ${t.id}`}>Start {t.name}</option>)}
            </optgroup>
          )}
          {(project.palettes.length > 0 || action.type === "palette") && (
            <optgroup label="Palettes">
              {project.palettes.map((p) => <option key={p.id} value={`palette ${p.id}`}>Colors of {p.name}</option>)}
              <option value="palette 0">Own colors of the scenes</option>
            </optgroup>
          )}
          {map.layers.length > 0 && (
            <optgroup label="Layers">
              {map.layers.map((l) => <option key={l.id} value={`layer ${l.id}`}>Switch {l.name}</option>)}
            </optgroup>
          )}
          {(action.type === "preset" || action.type === "groupMaster" || ("master" in action && action.master !== 0)) && (
            <option value={value}>{"preset" in action || action.type === "groupMaster" ? `${words(action.type)} ${nameOf(action, project)}` : nameOf(action, project)}</option>
          )}
        </select>
        {action.type === "level" && (
          <>
            <select aria-label="Function" value={action.attribute} onChange={(e) => change({ action: { ...action, attribute: e.target.value as Attribute } })}>
              {attributes.map((a) => <option key={a} value={a}>{words(a)}</option>)}
            </select>
            <span title={names}>{targets.length} {targets.length === 1 ? "light" : "lights"}</span>
            <button disabled={!selection.length} onClick={() => change({ action: { ...action, fixtures: selection, groups: [] } })}>Use selection</button>
          </>
        )}
      </td>
      <td>
        <select aria-label="Layer" value={mapping.layer ?? ""} onChange={(e) => change({ layer: e.target.value ? Number(e.target.value) : null })}>
          <option value="">Always</option>
          {map.layers.map((l) => <option key={l.id} value={l.id}>{l.name}</option>)}
        </select>
      </td>
      <td>
        <ButtonModeSelect mapping={mapping} onChange={(button) => change({ button })} />
        {hasLevel && (
          <>
            <Level label="Lowest level" value={mapping.low} onChange={(low) => change({ low })} />
            to
            <Level label="Highest level" value={mapping.high} onChange={(high) => change({ high })} />%
          </>
        )}
        {hasLevel && control.type === "midi" && control.kind.type === "fader" && (
          <label className="check" title="The fader does nothing until it reaches the current level, so lights never jump">
            <input type="checkbox" checked={mapping.pickup} onChange={(e) => change({ pickup: e.target.checked })} />Pick up
          </label>
        )}
        {control.type === "midi" && (
          <label className="check" title="Shows the state on the controller, with a light or a motor fader">
            <input type="checkbox" checked={mapping.feedback !== null}
              onChange={(e) => change({ feedback: e.target.checked ? { off: 0, on: 127, blink: false } : null })} />Feedback
          </label>
        )}
      </td>
      <td><button aria-label="Delete mapping" title="Delete" onClick={() => save(removeMapping(map, mapping.id))}><Trash2 size={13} /></button></td>
    </tr>
  );
}

function LayerName({ name, onChange }: { name: string; onChange: (name: string) => void }) {
  const [typed, setTyped] = useState(name);
  useEffect(() => setTyped(name), [name]);
  return (
    <input aria-label="Layer name" value={typed} onChange={(e) => setTyped(e.target.value)}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
      onBlur={() => { if (typed.trim() && typed !== name) onChange(typed.trim()); else setTyped(name); }} />
  );
}

export function ControlMapping() {
  const map = useApp((s) => s.show?.project.controls);
  const status = useApp((s) => s.controls);
  const [ports, choosePort] = usePorts();
  const step = status?.learn;

  // A learned control becomes a mapping right away. The action is chosen in its row.
  const add = (control: Control) => save(addMapping(useApp.getState().show!.project.controls, control));

  if (!map) return null;
  const learning = step?.type === "waiting" || step?.type === "turnBack";
  return (
    <div className="panel controls">
      <div className="bar">
        <button className="primary" onClick={(e) => { e.currentTarget.blur(); learn(learning ? null : add); }}>
          {learning ? "Cancel" : "Add mapping"}
        </button>
        <span className="hint" role="status">
          {step?.type === "waiting" && "Press a key or button, or move a fader or knob. Escape cancels."}
          {step?.type === "turnBack" && "Now turn the same knob the other way."}
        </span>
      </div>
      {map.mappings.length > 0 ? (
        <table>
          <thead><tr><th>Control</th><th>Action</th><th>Layer</th><th>Options</th><th /></tr></thead>
          <tbody>{map.mappings.map((m) => <Row key={m.id} map={map} mapping={m} />)}</tbody>
        </table>
      ) : (
        <p className="hint">No mappings yet. Choose Add mapping, then touch the key or control you want to use.</p>
      )}

      <h3>Layers</h3>
      <p className="hint">A layer lets the same control do another job while the layer is on.</p>
      {map.layers.map((l) => (
        <div className="bar" key={l.id} onContextMenu={(e) => openContextMenu(e, [{ label: "Delete layer and its mappings", danger: true, run: () => save(removeLayer(map, l.id)) }])}>
          <LayerName name={l.name} onChange={(name) => save({ ...map, layers: map.layers.map((o) => (o.id === l.id ? { ...o, name } : o)) })} />
          <button aria-pressed={status?.layers.includes(l.id)}
            onClick={() => void invoke("set_control_layer", { layer: l.id, on: !status?.layers.includes(l.id) }).catch(showError)}>
            {status?.layers.includes(l.id) ? "On" : "Off"}
          </button>
          <button aria-label={`Delete ${l.name}`} title="Delete the layer and its mappings" onClick={() => save(removeLayer(map, l.id))}><Trash2 size={13} /></button>
        </div>
      ))}
      <div className="bar"><button onClick={() => save(addLayer(map))}><Plus size={13} /> Add layer</button></div>

      <h3>MIDI controllers</h3>
      {!status?.devices.length && (
        <p className="hint">{status?.ports.length ? `Connected: ${status.ports.join(", ")}` : "No MIDI controller is connected."}</p>
      )}
      {status?.devices.map((d) => (
        <div className="bar" key={d.device}>
          <span>{d.device}</span>
          <select aria-label={`Port for ${d.device}`} value={ports[d.device] ?? ""} onChange={(e) => choosePort(d.device, e.target.value)}>
            <option value="">Find by name</option>
            {[...new Set([...status.ports, ...(ports[d.device] ? [ports[d.device]!] : [])])].map((p) => <option key={p}>{p}</option>)}
          </select>
          <span className={d.port && !d.error ? "hint" : "error"}>{d.error ?? (d.port ? `Connected to ${d.port}` : "Not connected")}</span>
        </div>
      ))}
    </div>
  );
}
