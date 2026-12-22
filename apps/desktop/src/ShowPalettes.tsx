import { Palette as Icon, Plus, Trash2, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { create } from "zustand";
import { openContextMenu } from "./ContextMenu";
import { usePalettes } from "./effects/Palettes";
import { fromHex, type Rgb, toHex } from "./effects/shapes";
import { TextField } from "./fields";
import { READY, stripes } from "./palettes";
import { newGesture, send, useApp } from "./store";
import type { Palette } from "./types";

const useEditing = create<{ open: boolean }>(() => ({ open: false }));
export const editPalettes = () => useEditing.setState({ open: true });

/** One step back takes them all away again. */
export function addReady(ready: readonly Omit<Palette, "id">[] = READY) {
  const gesture = newGesture();
  for (const palette of ready) send({ type: "savePalette", palette: { ...palette, id: 0 }, gesture });
}

/** Shows which palette is on, on every tab, because scenes do not have their own colors then. */
export function PaletteTool() {
  const palettes = usePalettes();
  const on = useApp((s) => s.show?.palette ?? null);
  const palette = palettes.find((p) => p.id === on);
  const choose = (id: number | null) => () => send({ type: "usePalette", palette: id });
  return (
    <button className="tool palette-tool" aria-pressed={!!palette} title={palette ? `Scenes play in the colors of ${palette.name}. Press to change it.` : "Shows all scenes in the colors of a palette"}
      onClick={(e) => openContextMenu(e, [
        { label: "Own colors of the scenes", shortcut: palette ? undefined : "On", run: choose(null) },
        ...(palettes.length ? [null] : []),
        ...palettes.map((p) => ({ label: p.name, shortcut: p === palette ? "On" : undefined, run: choose(p.id) })),
        null,
        { label: palettes.length ? "Edit palettes" : "Make palettes", run: editPalettes },
      ])}>
      <Icon size={18} /><span>{palette?.name ?? "Palette"}</span>
      {palette && <i className="stripes" style={{ background: stripes(palette.colours) }} />}
    </button>
  );
}

/** Mounted once for the whole window. */
export function PalettesDialog() {
  return useEditing((s) => s.open) && <Dialog onClose={() => useEditing.setState({ open: false })} />;
}

function Dialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const palettes = usePalettes();
  const on = useApp((s) => s.show?.palette ?? null);
  useEffect(() => { if (!dialog.current?.open) dialog.current?.showModal(); }, []);
  const left = READY.filter((ready) => !palettes.some((p) => p.name === ready.name));
  return (
    <dialog ref={dialog} className="show-palettes" onClose={onClose}>
      <div>
        <h2>Palettes</h2>
        <p className="hint">Turn one on, and all scenes play in its colors. The first color replaces the main color of a scene, the second one the next, and so on. White light stays white.</p>
        {!!palettes.length && (
          <ul>
            {palettes.map((p) => (
              <li key={p.id}>
                <button aria-pressed={p.id === on} title={p.id === on ? "Gives scenes their own colors back" : "Shows it on the lights"} onClick={() => send({ type: "usePalette", palette: p.id === on ? null : p.id })}>{p.id === on ? "On" : "Turn on"}</button>
                <TextField label="Palette name" value={p.name} onChange={(name) => send({ type: "savePalette", palette: { ...p, name } })} />
                <Colours palette={p} />
                <button aria-label={`Delete ${p.name}`} title="Delete it, and its buttons. Undo brings them back." onClick={() => send({ type: "deletePalette", palette: p.id })}><Trash2 size={14} /></button>
              </li>
            ))}
          </ul>
        )}
        {!!left.length && (
          <section>
            <div className="bar"><h3>Ready-made</h3><span className="space" />{left.length > 1 && <button onClick={() => addReady(left)}>Add all {left.length}</button>}</div>
            <div className="ready">
              {left.map((ready) => <button key={ready.name} title={`Adds ${ready.name}`} onClick={() => addReady([ready])}><Plus size={13} /> {ready.name}<i className="stripes" style={{ background: stripes(ready.colours) }} /></button>)}
            </div>
          </section>
        )}
        <footer>
          <button onClick={() => addReady([{ name: `Palette ${palettes.length + 1}`, colours: [[0, 0, 1], [0, 1, 1]] }])}><Plus size={14} /> New palette</button>
          <span />
          <button className="primary" onClick={() => dialog.current?.close()}>Done</button>
        </footer>
      </div>
    </dialog>
  );
}

function Colours({ palette }: { palette: Palette }) {
  const { colours } = palette;
  /** One for each time a color is chosen, however much it changes meanwhile. */
  const gesture = useRef(0);
  const begin = () => { gesture.current = newGesture(); };
  const save = (next: Rgb[], one?: number) => send({ type: "savePalette", palette: { ...palette, colours: next }, gesture: one });
  return (
    <div className="colours">
      {colours.map((colour, i) => (
        <span key={i}>
          <input type="color" aria-label={`Color ${i + 1} of ${palette.name}`} title={i ? `Color ${i + 1}` : "The main color"} value={toHex(colour)} onFocus={begin} onClick={begin}
            onChange={(e) => save(colours.map((c, at) => (at === i ? fromHex(e.target.value) : c)), gesture.current)} />
          {colours.length > 1 && <button aria-label={`Remove color ${i + 1} of ${palette.name}`} title="Remove this color" onClick={() => save(colours.filter((_, at) => at !== i))}><X size={11} /></button>}
        </span>
      ))}
      {colours.length < 8 && <button aria-label={`Add a color to ${palette.name}`} title="Add a color" onClick={() => save([...colours, [1, 1, 1]])}><Plus size={13} /></button>}
    </div>
  );
}
