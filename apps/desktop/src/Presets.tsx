import { Pencil, Plus, Trash2 } from "lucide-react";
import { type CSSProperties, useState } from "react";
import { controlsOf, type Category } from "./attributes";
import { openContextMenu } from "./ContextMenu";
import { TextField, TimeField } from "./fields";
import { isProgrammerEmpty, select, send, useApp } from "./store";
import type { Attribute, Preset, Snapshot } from "./types";

const SLOTS = 48;
type Content = "Color" | "Position" | "Beam" | "All values" | "Full look" | "Selection";
const CONTENTS: [Content, string][] = [
  ["Color", "Only colors, for the selected lights"],
  ["Position", "Only pan and tilt, for the selected lights"],
  ["Beam", "Zoom, gobo, prism and the like, for the selected lights"],
  ["All values", "Every value of the selected lights"],
  ["Full look", "Everything in the programmer, with its lights and effects"],
  ["Selection", "Which lights are selected, and their order"],
];

const attributesIn = (show: Snapshot, category: Category): Attribute[] =>
  [...new Set(show.project.profiles.flatMap((p) => p.modes.flatMap((mode) => controlsOf(mode))).filter((c) => c.category === category).map((c) => c.attribute))];

/** What a preset looks like in the grid, for presets that hold a color. */
export function swatch({ kind }: Preset): string | undefined {
  if (kind.type !== "values") return undefined;
  const { red, green, blue, cyan, magenta, yellow } = kind.values;
  const parts = [red ?? (cyan === undefined ? undefined : 1 - cyan), green ?? (magenta === undefined ? undefined : 1 - magenta),
    blue ?? (yellow === undefined ? undefined : 1 - yellow)];
  if (parts.every((part) => part === undefined)) return undefined;
  return `rgb(${parts.map((part) => Math.round((part ?? 0) * 255)).join(" ")})`;
}

const NAMES: Record<Preset["kind"]["type"], string> = { selection: "Selection", values: "Values", look: "Look" };

/** Picks the lights of a selection. Any other preset goes to the selected lights. */
export function applyPreset({ id, kind }: Preset) {
  const { show, selection } = useApp.getState();
  if (kind.type !== "selection") return send({ type: "usePreset", preset: id, fixtures: selection });
  const groups = show?.project.groups.filter((g) => kind.groups.includes(g.id)) ?? [];
  select([...new Set([...kind.fixtures, ...groups.flatMap((g) => g.fixtures)])]);
}

export function Presets() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const [page, setPage] = useState(0);
  const [content, setContent] = useState<Content>("Color");
  const [editing, setEditing] = useState(false);
  const [picked, setPicked] = useState<number | null>(null);
  if (!show) return null;
  const { presets, presetFade } = show.project;
  const pages = Math.max(page, ...presets.map((p) => p.page)) + 1;
  const open = editing ? presets.find((p) => p.id === picked) : undefined;
  const nothing = content === "Selection" ? !selection.length : isProgrammerEmpty(show);

  const record = (preset: Preset, what: Content) => {
    if (what === "Selection") {
      send({ type: "savePreset", preset: { ...preset, kind: { type: "selection", fixtures: selection, groups: [] } } });
      return;
    }
    const attributes = what === "Color" || what === "Position" || what === "Beam" ? attributesIn(show, what) : [];
    const kind: Preset["kind"] = what === "Full look"
      ? { type: "look", look: { values: {}, presets: [], effects: [] } }
      : { type: "values", values: {}, own: {} };
    send({ type: "recordPreset", preset: { ...preset, kind }, fixtures: what === "Full look" ? [] : selection, attributes });
  };
  const store = (slot: number) => {
    const count = presets.filter((p) => p.name.startsWith(content)).length;
    record({ id: 0, name: `${content} ${count + 1}`, page, slot, fade: null, kind: { type: "selection", fixtures: [], groups: [] } }, content);
  };
  const use = (preset: Preset) => (editing ? setPicked(preset.id) : applyPreset(preset));
  const update = (preset: Preset) => {
    if (preset.kind.type !== "values") return record(preset, preset.kind.type === "look" ? "Full look" : "Selection");
    // Keeps to what the preset already sets, so that a color stays only a color.
    const attributes = [...new Set([preset.kind.values, ...Object.values(preset.kind.own)].flatMap((v) => Object.keys(v) as Attribute[]))];
    send({ type: "recordPreset", preset, fixtures: selection, attributes });
  };

  return (
    <div className="panel presets">
      <div className="bar">
        {Array.from({ length: pages }, (_, i) => <button key={i} aria-pressed={page === i} onClick={() => setPage(i)}>Page {i + 1}</button>)}
        <button aria-label="New page" title="New page" onClick={() => setPage(pages)}><Plus size={12} /></button>
        <span className="space" />
        <label className="bar" title="What an empty slot stores when you press it">
          Store
          <select value={content} onChange={(e) => setContent(e.target.value as Content)}>
            {CONTENTS.map(([name, title]) => <option key={name} title={title}>{name}</option>)}
          </select>
        </label>
        <span className="hint">Fade</span>
        <TimeField label="Preset fade" value={presetFade} onChange={(fade) => send({ type: "setPresetFade", fade })} />
        <button aria-pressed={editing} title="Press a preset to rename, move or change it" onClick={() => { setEditing(!editing); setPicked(null); }}><Pencil size={12} /> Edit</button>
      </div>
      {!editing && nothing && !presets.some((p) => p.page === page) && <p className="hint">Set some lights, then press an empty slot to store them.</p>}
      {editing && !open && <p className="hint">Press a preset to change it.</p>}
      {open && (
        <div className="bar effect">
          <TextField label="Preset name" value={open.name} onChange={(name) => send({ type: "savePreset", preset: { ...open, name } })} />
          <label className="check" title="Uses its own fade instead of the one at the top">
            <input type="checkbox" checked={open.fade !== null}
              onChange={(e) => send({ type: "savePreset", preset: { ...open, fade: e.target.checked ? presetFade : null } })} />Own fade
          </label>
          {open.fade && <TimeField label="Fade" value={open.fade} onChange={(fade) => send({ type: "savePreset", preset: { ...open, fade } })} />}
          <button disabled={open.kind.type === "selection" ? !selection.length : isProgrammerEmpty(show)}
            title={open.kind.type === "selection" ? "Replaces it with the selected lights" : "Replaces it with the programmer. Scenes that use it change too."}
            onClick={() => update(open)}>Update</button>
          <button onClick={() => { send({ type: "deletePreset", preset: open.id }); setPicked(null); }}><Trash2 size={12} /> Delete</button>
          <span className="hint">Drag presets to move them.</span>
        </div>
      )}
      <div className="slots">
        {Array.from({ length: SLOTS }, (_, slot) => {
          const preset = presets.find((p) => p.page === page && p.slot === slot);
          const drop = {
            onDragOver: (e: React.DragEvent) => { if (editing) e.preventDefault(); },
            onDrop: (e: React.DragEvent) => {
              e.preventDefault();
              const moved = presets.find((p) => p.id === Number(e.dataTransfer.getData("text/plain")));
              if (moved && !preset) send({ type: "savePreset", preset: { ...moved, page, slot } });
            },
          };
          if (!preset) {
            return (
              <button key={slot} className="free" disabled={nothing && !editing} aria-label={`Store in slot ${slot + 1}`}
                title={nothing ? undefined : `Stores here: ${content.toLowerCase()}`} onClick={() => { if (!editing) store(slot); }} {...drop}>
                {!editing && !nothing && <Plus size={13} />}
              </button>
            );
          }
          const color = swatch(preset);
          const active = show.programmerPresets.some((u) => u.preset === preset.id);
          return (
            <button key={slot} aria-pressed={active || open?.id === preset.id} draggable={editing} style={color ? { "--swatch": color } as CSSProperties : undefined}
              onDragStart={(e) => { e.dataTransfer.setData("text/plain", String(preset.id)); setPicked(preset.id); }}
              onContextMenu={(e) => openContextMenu(e, [
                { label: "Rename and edit", run: () => { setEditing(true); setPicked(preset.id); } },
                { label: preset.kind.type === "selection" ? "Replace with selected lights" : "Replace with the programmer",
                  disabled: preset.kind.type === "selection" ? !selection.length : isProgrammerEmpty(show), run: () => update(preset) },
                null,
                { label: "Delete", danger: true, run: () => { send({ type: "deletePreset", preset: preset.id }); setPicked(null); } },
              ])}
              onClick={() => use(preset)} {...drop}>
              <span>{preset.name}</span><small>{NAMES[preset.kind.type]}</small>
            </button>
          );
        })}
      </div>
    </div>
  );
}
