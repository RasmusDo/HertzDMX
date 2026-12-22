import { Trash2 } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { TextField } from "./fields";
import { shape, words } from "./mappings";
import { send, showError, useApp } from "./store";
import { isFader, levelsOf, lightsOf, nameOf } from "./touchActions";
import { COLUMNS, freePlace, moved, reshaped, resized, ROWS } from "./touchLayout";
import { placeOf, TouchContent } from "./TouchPageView";
import type { Action, Attribute, Snapshot, TouchItem, TouchPage } from "./types";

type Content = TouchItem["content"];
type Drag = { id: number; resize: boolean; startX: number; startY: number };

const HUES = [0, 28, 52, 130, 175, 210, 260, 310];

/** Large enough for a finger, on a screen of any size. */
const sizeOf = (content: Content): [number, number] =>
  content.type === "stage" ? [6, 5] : content.type === "text" ? [3, 1] : isFader(content.action) ? [1, 4] : [2, 1];

const control = (action: Action): Content => ({ type: "control", action, button: "toggle" });

/** The page with everything on it standing still, so that it can be moved without changing the lights. */
export function TouchPageEditor({ page }: { page: TouchPage }) {
  const [picked, setPicked] = useState<number | null>(null);
  /** Shown until the engine has answered. */
  const [draft, setDraft] = useState<TouchItem[] | null>(null);
  const error = useApp((s) => s.error);
  const grid = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  useEffect(() => setDraft(null), [page, error]);
  const items = draft ?? page.items;
  const item = items.find((i) => i.id === picked);

  const save = (next: TouchItem[]) => {
    if (JSON.stringify(next) === JSON.stringify(page.items)) return setDraft(null);
    setDraft(next);
    send({ type: "saveTouchPage", page: { ...page, items: next } });
  };
  const change = (id: number, part: Partial<TouchItem>) => save(items.map((i) => (i.id === id ? { ...i, ...part } : i)));
  const remove = (id: number) => {
    save(items.filter((i) => i.id !== id));
    setPicked(null);
  };
  /** Leaves the list open, because people add several things in a row. */
  const add = (content: Content) => {
    const place = freePlace(items, ...sizeOf(content)) ?? freePlace(items, 1, 1);
    if (!place) return showError("This page is full. Remove something first, or make another page.");
    const id = Math.max(0, ...items.map((i) => i.id)) + 1;
    save([...items, { id, ...place, label: "", hue: null, content }]);
  };

  const down = (event: PointerEvent, id: number, resize: boolean) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { id, resize, startX: event.clientX, startY: event.clientY };
    setPicked(id);
  };
  const dragged = (event: PointerEvent): TouchItem[] => {
    const { id, resize, startX, startY } = drag.current!;
    const box = grid.current!.getBoundingClientRect();
    const dx = Math.round((event.clientX - startX) / (box.width / COLUMNS));
    const dy = Math.round((event.clientY - startY) / (box.height / ROWS));
    const old = page.items.find((i) => i.id === id);
    if (!old || (!dx && !dy)) return page.items;
    return page.items.map((i) => (i === old ? (resize ? resized : moved)(old, dx, dy) : i));
  };
  const move = (event: PointerEvent) => {
    if (drag.current && event.currentTarget.hasPointerCapture(event.pointerId)) setDraft(dragged(event));
  };
  const up = (event: PointerEvent) => {
    if (!drag.current) return;
    const { id } = drag.current;
    const next = dragged(event);
    drag.current = null;
    // The one that was dragged last is on top. Not before the end, because an element that moves in the document lets go of the pointer.
    save(next === page.items ? next : [...next.filter((i) => i.id !== id), ...next.filter((i) => i.id === id)]);
  };
  const key = (event: KeyboardEvent, at: TouchItem) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (step) change(at.id, (event.shiftKey ? resized : moved)(at, step[0]!, step[1]!));
    else if (event.key === "Delete" || event.key === "Backspace") remove(at.id);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <div className="touch-editor">
      <div className="touch-page editing" ref={grid} onPointerDown={() => setPicked(null)}>
        {!items.length && <p className="hint">Choose what to add on the right. Then drag it where you want it.</p>}
        {items.map((i) => (
          <div key={i.id} className={i.id === picked ? "touch-item picked" : "touch-item"} style={placeOf(i)} tabIndex={0} role="group"
            aria-label={`${i.label || (i.content.type === "control" ? nameOf(i.content.action, useApp.getState().show!.project) : i.content.type)}. Arrow keys move it, and with Shift change its size.`}
            onFocus={() => setPicked(i.id)} onKeyDown={(e) => key(e, i)}
            onPointerDown={(e) => down(e, i.id, false)} onPointerMove={move} onPointerUp={up} onPointerCancel={() => { drag.current = null; setDraft(null); }}>
            <div inert><TouchContent item={i} /></div>
            {i.id === picked && <b title="Drag to change the size" onPointerDown={(e) => down(e, i.id, true)} onPointerMove={(e) => { e.stopPropagation(); move(e); }} onPointerUp={(e) => { e.stopPropagation(); up(e); }} />}
          </div>
        ))}
      </div>
      <aside className="panel touch-tools">
        {item ? <Settings item={item} others={items.filter((i) => i !== item)} onChange={(part) => change(item.id, part)} onRemove={() => remove(item.id)} onClose={() => setPicked(null)} /> : <Add onAdd={add} page={page} />}
      </aside>
    </div>
  );
}

function Add({ page, onAdd }: { page: TouchPage; onAdd: (content: Content) => void }) {
  const { scenes, presets, masters, timelines, controls } = useApp((s) => s.show!.project);
  const selection = useApp((s) => s.selection);
  const named = (list: { id: number; name: string }[], action: (id: number) => Action) => list.map(({ id, name }) => [name, action(id)] as const);
  const lists: [string, (readonly [string, Action])[]][] = [
    ["Scenes", named(scenes, (scene) => ({ type: "scene", scene }))],
    ["Presets", named(presets, (preset) => ({ type: "preset", preset, fixtures: [], groups: [] }))],
    ["Timelines", named(timelines, (timeline) => ({ type: "timeline", timeline }))],
    ["Faders", [
      ["Grand master", { type: "grandMaster" }],
      ...named(masters.filter((m) => m.kind.type === "group"), (master) => ({ type: "groupMaster", master })),
      ["Speed", { type: "speed", master: 0 }],
      ...named(masters.filter((m) => m.kind.type === "speed"), (master) => ({ type: "speed", master })),
    ]],
    ["Buttons", [
      ["Blackout", { type: "blackout" }], ["Stop all", { type: "stopAll" }], ["Tap tempo", { type: "tapTempo", master: 0 }], ["Clear", { type: "clearProgrammer" }],
      ["Blind", { type: "blind" }], ["Pause timeline", { type: "pauseTimeline" }], ...named(controls.layers, (layer) => ({ type: "layer", layer })),
    ]],
  ];
  return (
    <>
      <div className="bar">
        <TextField label="Page name" value={page.name} onChange={(name) => send({ type: "saveTouchPage", page: { ...page, name } })} />
        <button title="Undo brings it back" onClick={() => send({ type: "deleteTouchPage", page: page.id })}><Trash2 size={13} /> Delete page</button>
      </div>
      <h3>Add to the page</h3>
      <div className="touch-add">
        <button onClick={() => onAdd({ type: "stage" })}>Stage</button>
        <button onClick={() => onAdd({ type: "text" })}>Text</button>
        <button disabled={!selection.length} title={selection.length ? undefined : "Select lights first, for example on a Stage in the Overview"}
          onClick={() => onAdd(control({ type: "level", fixtures: selection, groups: [], attribute: levelsOf(useApp.getState().show!.project, selection)[0] ?? "dimmer" }))}>
          Fader for selected lights
        </button>
      </div>
      {lists.map(([title, list]) => list.length > 0 && (
        <section key={title}>
          <h3>{title}</h3>
          <div className="touch-add">{list.map(([name, action], i) => <button key={i} onClick={() => onAdd(control(action))}>{name}</button>)}</div>
        </section>
      ))}
    </>
  );
}

/** The other things a button or fader can do with the same scene. */
const SCENE: ["scene" | "nextStep" | "pauseScene" | "sceneLevel", string][] = [["scene", "Start and stop"], ["nextStep", "Next step"], ["pauseScene", "Pause"], ["sceneLevel", "Level"]];

function Settings({ item, others, onChange, onRemove, onClose }: { item: TouchItem; others: TouchItem[]; onChange: (part: Partial<TouchItem>) => void; onRemove: () => void; onClose: () => void }) {
  const project = useApp((s) => s.show!.project);
  const selection = useApp((s) => s.selection);
  const { content, label, hue } = item;
  const action = content.type === "control" ? content.action : null;
  const set = (next: Action) => {
    // A fader and a button need different shapes.
    const turned = action && isFader(action) !== isFader(next);
    const place = turned ? reshaped(item, others, ...sizeOf(control(next))) : {};
    onChange({ ...place, content: { type: "control", action: next, button: content.type === "control" ? content.button : "toggle" } });
  };
  return (
    <>
      <div className="bar"><h3>{action ? nameOf(action, project) : words(content.type)}</h3><span className="space" /><button onClick={onClose}>Close</button></div>
      {content.type !== "stage" && <label>Label<TextField empty label="Label" placeholder={action ? nameOf(action, project) : "Text"} value={label} onChange={(text) => onChange({ label: text })} /></label>}
      {content.type !== "stage" && (
        <div className="touch-hues" role="group" aria-label="Color">
          <button aria-pressed={hue === null} aria-label="Normal color" title="Normal color" onClick={() => onChange({ hue: null })} />
          {HUES.map((h) => <button key={h} style={{ "--hue": h } as CSSProperties} aria-pressed={hue === h} aria-label={`Color ${h}`} onClick={() => onChange({ hue: h })} />)}
        </div>
      )}
      {action && "scene" in action && (
        <label>What it does
          <select value={action.type} onChange={(e) => set({ type: e.target.value as "scene", scene: action.scene })}>
            {SCENE.map(([type, text]) => <option key={type} value={type}>{text}</option>)}
          </select>
        </label>
      )}
      {action?.type === "level" && (
        <label>What it sets
          <select value={action.attribute} onChange={(e) => set({ ...action, attribute: e.target.value as Attribute })}>
            {[...new Set([action.attribute, ...levelsOf(project, lightsOf(action, { show: { project } as Snapshot, selection }))])].map((a) => <option key={a} value={a}>{words(a)}</option>)}
          </select>
        </label>
      )}
      {(action?.type === "level" || action?.type === "preset") && <Lights action={action} onChange={set} />}
      {action && shape(action) === "switch" && content.type === "control" && (
        <label>Button
          <select value={content.button} onChange={(e) => onChange({ content: { ...content, button: e.target.value as "toggle" } })}>
            <option value="toggle">Press on, press off</option>
            <option value="hold">On while held</option>
          </select>
        </label>
      )}
      <button onClick={onRemove}><Trash2 size={13} /> Remove</button>
      <p className="hint">Drag it to move it, and its corner to change the size. Items may overlap: the one you dragged last is on top.</p>
    </>
  );
}

function Lights({ action, onChange }: { action: Action & { type: "level" | "preset" }; onChange: (action: Action) => void }) {
  const selection = useApp((s) => s.selection);
  const groups = useApp((s) => s.show!.project.groups);
  const kind = useApp((s) => (action.type === "preset" ? s.show!.project.presets.find((p) => p.id === action.preset)?.kind.type : "values"));
  if (kind !== "values") return null;
  const count = action.fixtures.length;
  const value = action.groups.length === 1 && !count ? `group ${action.groups[0]}` : count || action.groups.length ? "own" : "selected";
  return (
    <label>For
      <select value={value} onChange={(e) => {
        const [what, id] = e.target.value.split(" ");
        if (what === "group") onChange({ ...action, fixtures: [], groups: [Number(id)] });
        else if (what === "selected") onChange({ ...action, fixtures: [], groups: [] });
        else if (what === "now") onChange({ ...action, fixtures: selection, groups: [] });
      }}>
        {action.type === "preset" && <option value="selected">Lights selected when it is pressed</option>}
        {value === "own" && <option value="own">{count === 1 ? "1 light" : `${count} lights`}</option>}
        {groups.map((g) => <option key={g.id} value={`group ${g.id}`}>Group {g.name}</option>)}
        <option value="now" disabled={!selection.length}>The {selection.length} lights selected now</option>
      </select>
    </label>
  );
}
