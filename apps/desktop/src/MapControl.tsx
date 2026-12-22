import { X } from "lucide-react";
import { type MouseEvent, useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { type ContextItem, openContextMenu } from "./ContextMenu";
import { ButtonModeSelect } from "./ControlMapping";
import { learn } from "./keys";
import { LightsOfAction } from "./LightsOfAction";
import { addMapping, brief, called, changeMapping, clashes, controlsFor, needsLights, removeMapping, samePlace } from "./mappings";
import { send, useApp } from "./store";
import { isFader, nameOf } from "./touchActions";
import type { Action, Control, ControlMap, Mapping, Snapshot } from "./types";

/** A button or fader on the screen, which a key or a MIDI control can work too. */
export interface Target { action: Action; name: string; button?: Mapping["button"] }

const useAsked = create<{ target: Target | null }>(() => ({ target: null }));
export const askForControl = (target: Target) => useAsked.setState({ target });

const save = (controls: ControlMap) => send({ type: "setControls", controls });

/** Presets that only select lights work in this window alone, so MIDI cannot reach them. */
export const mayMap = (action: Action, project: Snapshot["project"]) =>
  action.type !== "preset" || project.presets.find((p) => p.id === action.preset)?.kind.type !== "selection";

/** What a right-click on something that can be mapped offers. */
export function mapItems(target: Target): ContextItem[] {
  const { project } = useApp.getState().show!;
  if (!mayMap(target.action, project)) return [];
  const map = project.controls;
  return [
    { label: "Map to a key or MIDI", run: () => askForControl(target) },
    ...controlsFor(map, target.action).map((m) => ({ label: `Remove ${called(m.control)}`, run: () => save(removeMapping(map, m.id)) })),
  ];
}

export function openMapMenu(event: MouseEvent, target: Target) {
  // A long press with a finger also asks for the menu, but there it means holding the button down.
  if ((event.nativeEvent as PointerEvent).pointerType === "touch") return event.preventDefault();
  const items = mapItems(target);
  if (items.length) openContextMenu(event, items);
}

/** The keys and MIDI controls of a button, small in its corner. */
export function MappedTo({ action }: { action: Action }) {
  const map = useApp((s) => s.show!.project.controls);
  const mapped = controlsFor(map, action);
  if (!mapped.length) return null;
  return <kbd className="mapped" title={mapped.map((m) => called(m.control)).join("\n")}>{mapped.map((m) => brief(m.control)).join(" ")}</kbd>;
}

/** Mounted once for the whole window. */
export function MapControl() {
  const target = useAsked((s) => s.target);
  return target && <MapDialog target={target} onClose={() => useAsked.setState({ target: null })} />;
}

function MapDialog({ target, onClose }: { target: Target; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const project = useApp((s) => s.show!.project);
  const status = useApp((s) => s.controls);
  const [action, setAction] = useState(target.action);
  const [waiting, setWaiting] = useState(false);
  /** Heard, but it already does something else. */
  const [taken, setTaken] = useState<Control | null>(null);
  const [added, setAdded] = useState<Control | null>(null);
  const map = project.controls;
  const mapped = controlsFor(map, action);
  const unclear = needsLights(action, project);

  const add = (control: Control, instead: boolean) => {
    const now = useApp.getState().show!.project.controls;
    const gone = instead ? clashes(now, control, action) : [];
    const kept = { ...now, mappings: now.mappings.filter((m) => !gone.includes(m)) };
    // Pressing the same one again changes nothing.
    const known = controlsFor(kept, action).some((m) => m.layer === null && samePlace(m.control, control));
    if (!known || gone.length) save(known ? kept : addMapping(kept, control, action, target.button));
    setTaken(null);
    setAdded(control);
  };
  const wait = () => {
    // Not on a button or a list, which would take some of the keys.
    dialog.current?.focus();
    setTaken(null);
    setAdded(null);
    setWaiting(true);
    learn((control) => {
      setWaiting(false);
      if (clashes(useApp.getState().show!.project.controls, control, action).length) setTaken(control);
      else add(control, false);
    });
  };
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    return () => learn(null);
  }, []);
  useEffect(() => {
    if (!unclear) wait();
    // Waits again when the lights change, because the old wait would map the old ones.
  }, [JSON.stringify(action), unclear]);

  const fader = isFader(action);
  const others = taken ? [...new Set(clashes(map, taken, action).map((m) => (m.action.type === "sceneLevel" ? `the level of ${nameOf(m.action, project)}` : nameOf(m.action, project))))] : [];
  return (
    <dialog ref={dialog} className="map-control" tabIndex={-1} onClose={onClose}>
      <div>
        <h2>Map {target.name}</h2>
        {mapped.map((m) => (
          <div className="bar" key={m.id}>
            <span>{called(m.control)}{m.layer !== null && `, on ${map.layers.find((l) => l.id === m.layer)?.name}`}</span>
            <span className="space" />
            <ButtonModeSelect mapping={m} onChange={(button) => { save(changeMapping(map, m.id, { button })); dialog.current?.focus(); }} />
            <button onClick={() => { save(removeMapping(map, m.id)); setAdded(null); }}><X size={13} /> Remove</button>
          </div>
        ))}
        {action.type === "preset" && needsLights(target.action, project) && <LightsOfAction action={action} fixed onChange={setAction} />}
        <div className={waiting ? "listening waiting" : "listening"} role="status">
          {unclear ? <strong>Choose which lights this is for</strong>
            : taken ? <strong>{called(taken)} is already used for {others.join(" and ")}</strong>
            : added ? <><strong>{called(added)} is mapped to {target.name}</strong><span>Try it now, or choose Done.</span></>
            : status?.learn?.type === "turnBack" ? <strong>Now turn the same knob the other way</strong>
            : <><strong>{fader ? "Move a fader or knob on your MIDI controller" : "Press a button on your MIDI controller"}</strong><span>or press a key on the keyboard</span></>}
          {taken && (
            <div className="bar">
              <button className="primary" onClick={() => add(taken, true)}>Use it here instead</button>
              <button onClick={() => add(taken, false)}>Use it for both</button>
              <button onClick={wait}>Choose another</button>
            </div>
          )}
        </div>
        <footer>
          <span className="hint">{status?.ports.length ? `MIDI: ${status.ports.join(", ")}` : "No MIDI controller is connected."}</span>
          {!waiting && !taken && !unclear && <button onClick={wait}>Map another</button>}
          <button className={added ? "primary" : undefined} onClick={() => dialog.current?.close()}>{added ? "Done" : "Cancel"}</button>
        </footer>
      </div>
    </dialog>
  );
}
