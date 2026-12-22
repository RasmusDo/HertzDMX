import { Plus } from "lucide-react";
import { useState } from "react";
import { openContextMenu } from "../ContextMenu";
import { send, useApp } from "../store";
import type { Palette } from "../types";
import { type Rgb, toHex } from "./shapes";

const NONE: Palette[] = [];
export const usePalettes = () => useApp((s) => s.show?.project.palettes ?? NONE);

const codes = (colours: Rgb[]) => colours.map(toHex).join();

/** Saved lists of colors. Pressing one uses it in the open effect. */
export function Palettes({ colours, onUse }: { colours: Rgb[]; onUse: (colours: Rgb[]) => void }) {
  const palettes = usePalettes();
  /** The palette that is getting a name, with id 0 for a new one. */
  const [naming, setNaming] = useState<Palette | null>(null);
  const save = () => {
    if (naming?.name.trim()) send({ type: "savePalette", palette: { ...naming, name: naming.name.trim() } });
    setNaming(null);
  };
  const field = naming && (
    <input key="name" autoFocus aria-label="Palette name" placeholder="Palette name" value={naming.name} onFocus={(e) => e.target.select()}
      onChange={(e) => setNaming({ ...naming, name: e.target.value })} onBlur={save}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.stopPropagation(); setNaming(null); } }} />
  );
  return (
    <section className="palettes">
      <div className="bar">
        <h3>Palettes</h3>
        <span className="space" />
        {naming?.id === 0 ? field : (
          <button title="Saves the colors of this effect, to use them in others" onClick={() => setNaming({ id: 0, name: `Palette ${palettes.length + 1}`, colours })}><Plus size={14} /> Save these colors</button>
        )}
      </div>
      {!palettes.length && !naming && <p className="hint">Save the colors of this effect to use them again in other effects. Right-click a palette to rename or delete it.</p>}
      <div className="saved">
        {palettes.map((p) => (naming?.id === p.id ? field : (
          <button key={p.id} aria-pressed={codes(p.colours) === codes(colours)} onClick={() => onUse(p.colours)}
            onKeyDown={(e) => { if (e.key === "Delete") send({ type: "deletePalette", palette: p.id }); }}
            onContextMenu={(e) => openContextMenu(e, [
              { label: "Rename", run: () => setNaming(p) },
              { label: "Replace with the colors of this effect", run: () => send({ type: "savePalette", palette: { ...p, colours } }) },
              null,
              { label: "Delete", shortcut: "Del", danger: true, run: () => send({ type: "deletePalette", palette: p.id }) },
            ])}>
            <i>{p.colours.map((c, i) => <b key={i} style={{ background: toHex(c) }} />)}</i><span>{p.name}</span>
          </button>
        )))}
      </div>
    </section>
  );
}
