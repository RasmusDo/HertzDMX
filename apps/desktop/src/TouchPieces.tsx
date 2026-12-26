import { ArrowLeft, AudioLines, Clapperboard, LayoutDashboard, type LucideIcon, MousePointerClick, Paintbrush, Palette, Pencil, SlidersVertical, Theater, Type } from "lucide-react";
import { type CSSProperties, type PointerEvent, type ReactNode, useRef, useState } from "react";
import { words } from "./mappings";
import { stripes } from "./palettes";
import { swatch } from "./Presets";
import { sceneFolders } from "./sceneOrder";
import { addReady, editPalettes } from "./ShowPalettes";
import { useApp } from "./store";
import { levelsOf } from "./touchActions";
import { control, type Piece, scenePieces, type Start, STARTS } from "./touchStarts";
import type { Action } from "./types";
import { countLights } from "./zones";

type Place = (piece: Piece, x: number, y: number, drop: boolean) => void;

/** Everything that can stand on a page. A press puts it in a free place, and dragging puts it where it is let go. */
export function TouchPieces({ onAdd, onDrag, children }: { onAdd: (pieces: Piece[]) => void; onDrag: Place; children: ReactNode }) {
  const project = useApp((s) => s.show!.project);
  const selection = useApp((s) => s.selection);
  const [open, setOpen] = useState<string | null>(null);
  const { scenes, presets, masters, timelines, palettes, controls } = project;
  const one = (label: string, action: Action): Entry => ({ label, piece: { content: control(action), hue: null } });
  const names = new Map(scenes.map((s) => [s.id, s.name]));
  const speeds = masters.filter((m) => m.kind.type === "speed"), groups = masters.filter((m) => m.kind.type === "group");
  const kinds: { name: string; icon: LucideIcon; text: string; lists: { title: string; entries: Entry[] }[]; empty?: string }[] = [
    { name: "Scenes", icon: Clapperboard, text: "Start and stop a scene", empty: "Scenes you make under Control appear here.", lists: sceneFolders(scenes).map(([title]) => ({
      title, entries: scenePieces(scenes, title).map((piece) => ({ piece, label: piece.content.type === "control" && piece.content.action.type === "scene" ? names.get(piece.content.action.scene)! : "" })),
    })) },
    { name: "Faders", icon: SlidersVertical, text: "Brightness, speed and more", lists: [
      { title: "", entries: [one("Grand master", { type: "grandMaster" }), ...groups.map((m) => one(m.name, { type: "groupMaster", master: m.id })),
        one("Speed", { type: "speed", master: 0 }), ...speeds.map((m) => one(m.name, { type: "speed", master: m.id }))] },
      { title: selection.length ? `For the ${countLights(selection)} selected` : "Select lights to get faders for them", entries: levelsOf(project, selection).slice(0, 12)
        .map((attribute) => one(words(attribute), { type: "level", fixtures: selection, groups: [], attribute })) },
    ] },
    { name: "Palettes", icon: Palette, text: "Change the colors of all scenes", empty: "A palette button shows all scenes in the colors of the palette.", lists: [{ title: "", entries: palettes.length ? [
      one("Own colors", { type: "palette", palette: 0 }), ...palettes.map((p) => ({ ...one(p.name, { type: "palette", palette: p.id }), stripes: stripes(p.colours) }))] : [] }] },
    { name: "Presets", icon: Paintbrush, text: "Colors and positions", empty: "Presets you store under Control appear here.", lists: [{ title: "", entries: [...presets].sort((a, b) => a.page - b.page || a.slot - b.slot)
      .map((p) => ({ ...one(p.name, { type: "preset", preset: p.id, fixtures: [], groups: [] }), swatch: swatch(p) })) }] },
    { name: "Buttons", icon: MousePointerClick, text: "Live visuals, tempo, blackout", lists: [{ title: "", entries: [
      one("Live visuals", { type: "visuals" }), one("Tap tempo", { type: "tapTempo", master: 0 }), one("Blackout", { type: "blackout" }), one("Stop all", { type: "stopAll" }), one("Clear", { type: "clearProgrammer" }),
      one("Blind", { type: "blind" }), one("Pause timeline", { type: "pauseTimeline" }), ...controls.layers.map((l) => one(l.name, { type: "layer", layer: l.id })),
    ] }] },
    { name: "Timelines", icon: AudioLines, text: "Shows along music", empty: "Timelines you make under Control appear here.", lists: [{ title: "", entries: timelines.map((t) => one(t.name, { type: "timeline", timeline: t.id })) }] },
  ];
  const kind = kinds.find((k) => k.name === open);
  if (kind) {
    return (
      <>
        <div className="bar"><button onClick={() => setOpen(null)}><ArrowLeft size={14} /> Back</button><h3>{kind.name}</h3></div>
        {kind.empty && !kind.lists.some((l) => l.entries.length) ? <p className="hint">{kind.empty}</p> : <p className="hint">Drag one onto the page, or press it.</p>}
        {kind.name === "Palettes" && <div className="bar">
          {!palettes.length && <button className="primary" onClick={() => addReady()}>Add ready-made palettes</button>}
          <button onClick={editPalettes}><Pencil size={14} /> {palettes.length ? "Edit palettes" : "Make your own"}</button>
        </div>}
        {kind.lists.map(({ title, entries }) => (
          <section key={title}>
            <div className="bar">
              <h3>{title || (kind.lists.length > 1 && kind.name === "Scenes" ? "No folder" : "")}</h3><span className="space" />
              {entries.length > 1 && kind.name !== "Faders" && kind.name !== "Buttons" && <button onClick={() => onAdd(entries.map((e) => e.piece))}>Add all {entries.length}</button>}
            </div>
            <div className="touch-add">{entries.map((entry, i) => <PieceButton key={i} entry={entry} onAdd={onAdd} onDrag={onDrag} />)}</div>
          </section>
        ))}
      </>
    );
  }
  const stage: Entry = { label: "Stage view", piece: { content: { type: "stage" }, hue: null } }, text: Entry = { label: "Text", piece: { content: { type: "text" }, hue: null } };
  return (
    <>
      <h3>Add to this page</h3>
      <div className="touch-kinds">
        <PieceButton entry={stage} onAdd={onAdd} onDrag={onDrag}><Theater size={24} /><strong>Stage view</strong><small>See your lights live, and pick them</small></PieceButton>
        {kinds.map(({ name, icon: Icon, text }) => <button key={name} onClick={() => setOpen(name)}><Icon size={24} /><strong>{name}</strong><small>{text}</small></button>)}
        <PieceButton entry={text} onAdd={onAdd} onDrag={onDrag}><Type size={24} /><strong>Text</strong><small>A heading or a note</small></PieceButton>
      </div>
      {children}
    </>
  );
}

interface Entry { label: string; piece: Piece; swatch?: string; stripes?: string }

function PieceButton({ entry: { label, piece, swatch, stripes }, onAdd, onDrag, children }: { entry: Entry; onAdd: (pieces: Piece[]) => void; onDrag: Place; children?: ReactNode }) {
  const from = useRef<{ x: number; y: number; far: boolean } | null>(null);
  const move = (event: PointerEvent) => {
    const start = from.current;
    if (!start) return;
    start.far ||= Math.hypot(event.clientX - start.x, event.clientY - start.y) > 8;
    if (start.far) onDrag(piece, event.clientX, event.clientY, false);
  };
  const up = (event: PointerEvent) => {
    if (from.current?.far) onDrag(piece, event.clientX, event.clientY, true);
  };
  const style = { ...(piece.hue !== null && { "--hue": piece.hue }), ...(swatch && { "--swatch": swatch }) } as CSSProperties;
  return (
    <button className="piece" style={style}
      onPointerDown={(e) => { if (e.button === 0) { e.currentTarget.setPointerCapture(e.pointerId); from.current = { x: e.clientX, y: e.clientY, far: false }; } }}
      onPointerMove={move} onPointerUp={up} onPointerCancel={() => { if (from.current?.far) onDrag(piece, -1, -1, true); from.current = null; }}
      onClick={() => { if (!from.current?.far) onAdd([piece]); from.current = null; }}>
      {children ?? label}{stripes && <i className="stripes" style={{ background: stripes }} />}
    </button>
  );
}

/** What an empty page shows, so that nobody has to begin with nothing. */
export function TouchStarts({ editing, onStart }: { editing: boolean; onStart: (start: Start) => void }) {
  return (
    <div className="touch-starts">
      <h2><LayoutDashboard size={22} /> Start with a ready-made page</h2>
      <div>
        {STARTS.map(([start, title, text]) => (
          <button key={start} onClick={() => onStart(start)}><i className={start} aria-hidden="true"><b /><b /><b /></i><strong>{title}</strong><small>{text}</small></button>
        ))}
      </div>
      <p className="hint">You can change everything on it afterwards. {editing ? "Or drag things here from the right, one by one." : "Or press Edit page to add things one by one."}</p>
    </div>
  );
}
