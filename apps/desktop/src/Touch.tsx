import { Eraser, Moon, OctagonX, Palette, Pencil, Plus, Timer, Waves } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
import { create } from "zustand";
import { LaserSwitch } from "./LaserSwitch";
import { LiveVisuals } from "./LiveVisuals";
import { MappedTo, openMapMenu } from "./MapControl";
import { FOLLOWS, leaderOf } from "./music";
import { stripes } from "./palettes";
import { applyPreset, swatch } from "./Presets";
import { SceneBoard } from "./SceneBoard";
import { addReady, editPalettes } from "./ShowPalettes";
import { StageView } from "./StageView";
import { fadeOutProgrammer, isProgrammerEmpty, send, useApp } from "./store";
import { Fader, isMainButton } from "./TouchFader";
import { TouchPageEditor } from "./TouchPageEditor";
import { perform } from "./touchActions";
import { TouchPageView } from "./TouchPageView";
import type { Action, Command, Preset, Snapshot } from "./types";

/** The page that is open, which stays open while another tab is shown. null is the overview. */
export const useOpenPage = create<{ page: number | null; editing: boolean }>(() => ({ page: null, editing: false }));

/** Large buttons and faders for running the show: an overview that fills itself, and pages the user makes. */
export function Touch() {
  const show = useApp((s) => s.show);
  const open = useOpenPage();
  if (!show) return <main />;
  const pages = show.project.touchPages;
  const page = pages.find((p) => p.id === open.page);
  const { editing } = open;
  const add = () => {
    const id = Math.max(0, ...pages.map((p) => p.id)) + 1;
    send({ type: "saveTouchPage", page: { id: 0, name: `Page ${pages.length + 1}`, items: [] } });
    useOpenPage.setState({ page: id, editing: true });
  };
  return (
    <main className="touch-tab">
      <nav className="board-tabs" aria-label="Touch pages">
        <button aria-pressed={!page} onClick={() => useOpenPage.setState({ page: null, editing: false })}>Overview</button>
        {pages.map((p) => <button key={p.id} aria-pressed={p === page} onClick={() => useOpenPage.setState({ page: p.id })}>{p.name}</button>)}
        <button title="Makes a page where you place your own buttons and faders" onClick={add}><Plus size={13} /> New page</button>
        <span className="space" />
        {/* The overview has its own. A page can not leave it out. */}
        {page && <LaserSwitch className="" size={16} />}
        {(page || !!show.project.scenes.length) && <button aria-pressed={editing} title={page ? "Add, move and remove what is on this page" : "Move scenes and sort them into folders"} onClick={() => useOpenPage.setState({ editing: !editing })}><Pencil size={13} /> {editing ? "Done" : page ? "Edit page" : "Sort scenes"}</button>}
      </nav>
      {!page ? <Overview show={show} editing={editing} /> : editing ? <TouchPageEditor key={page.id} page={page} /> : <TouchPageView page={page} />}
    </main>
  );
}

function Overview({ show, editing }: { show: Snapshot; editing: boolean }) {
  return (
    <div className="touch">
      <Palettes show={show} />
      <LiveVisuals />
      <SceneBoard large editing={editing} />
      <Faders show={show} />
      <div className="touch-stage"><StageView touch /></div>
      <Pads show={show} />
    </div>
  );
}

/** A right-click maps what is inside to a key or MIDI. */
function Mappable({ name, action, children }: { name: string; action: Action; children: ReactNode }) {
  return <div className="touch-control" onContextMenu={(e) => openMapMenu(e, { name, action })}>{children}<MappedTo action={action} /></div>;
}

/** Changes the colors of all scenes at once. */
function Palettes({ show: { palette, project: { palettes } } }: { show: Snapshot }) {
  const button = (id: number, name: string, colours?: [number, number, number][]) => (
    <Mappable key={id} name={name} action={{ type: "palette", palette: id }}>
      <button aria-pressed={(palette ?? 0) === id} onClick={() => perform({ type: "palette", palette: id }, palette === id ? 0 : 1, 0)}>
        <span>{name}</span>{colours && <i className="stripes" style={{ background: stripes(colours) }} />}
      </button>
    </Mappable>
  );
  return (
    <section className="touch-palettes" aria-label="Palettes">
      <h3><Palette size={16} /> Palettes</h3>
      {palettes.length ? <div>{button(0, "Own colors")}{palettes.map((p) => button(p.id, p.name, p.colours))}</div> : <p className="hint">Play all your scenes in blue, red or any other colors, with one press.</p>}
      {palettes.length ? <button className="edit" onClick={editPalettes}><Pencil size={14} /> Edit</button> : <button className="primary" onClick={() => addReady()}>Add ready-made palettes</button>}
    </section>
  );
}

function Pads({ show }: { show: Snapshot }) {
  const none = useApp((s) => !s.selection.length);
  const presets = [...show.project.presets].sort((a, b) => a.page - b.page || a.slot - b.slot);
  const empty = isProgrammerEmpty(show);
  /** Colors and positions need to know which lights they are for. */
  const needsLights = ({ kind }: Preset) => none && kind.type === "values";
  return (
    <section className="touch-presets" aria-label="Presets">
      <div className="bar">
        <h3>Presets</h3>
        {none && presets.some(needsLights) && <span className="hint">Pick lights on the stage first.</span>}
        <span className="space" />
        <button disabled={empty} onClick={() => fadeOutProgrammer()}><Waves size={16} /> Fade out</button>
        <button disabled={empty} onClick={() => send({ type: "clearProgrammer" })}><Eraser size={16} /> Clear</button>
      </div>
      {!presets.length && <p className="hint">Presets you store under Control appear here.</p>}
      <div className="pads">
        {presets.map((preset) => {
          const color = swatch(preset);
          return (
            <Mappable key={preset.id} name={preset.name} action={{ type: "preset", preset: preset.id, fixtures: [], groups: [] }}><button disabled={needsLights(preset)} aria-pressed={show.programmerPresets.some((u) => u.preset === preset.id)}
              style={color ? { "--swatch": color } as CSSProperties : undefined} onClick={() => applyPreset(preset)}>{preset.name}</button></Mappable>
          );
        })}
      </div>
    </section>
  );
}

function Faders({ show }: { show: Snapshot }) {
  const { masters } = show.project;
  const groups = masters.filter((m) => m.kind.type === "group");
  const speeds = masters.filter((m) => m.kind.type === "speed");
  const lit = useApp((s) => ((s.live?.beats.find((b) => b.master === 0)?.beat ?? 0) % 1) < 0.25);
  const bpm = useApp((s) => Math.round((s.live?.beats.find((b) => b.master === 0)?.bpm ?? 120) * 10) / 10);
  const leader = useApp(leaderOf);
  const flash = (master?: number) => ({
    on: { type: "holdMaster", master, value: 1 } satisfies Command,
    off: { type: "holdMaster", master, value: null } satisfies Command,
    held: show.heldMasters[master ?? 0] !== undefined,
  });
  return (
    <aside className="touch-faders" aria-label="Masters">
      <div className="faders">
        <Mappable name="Grand" action={{ type: "grandMaster" }}><Fader label="Grand" value={show.grandMaster} flash={flash()} onChange={(value) => send({ type: "setGrandMaster", value })} /></Mappable>
        {groups.map((m) => (
          <Mappable key={m.id} name={m.name} action={{ type: "groupMaster", master: m.id }}><Fader label={m.name} value={show.groupMasters[m.id] ?? 1} flash={flash(m.id)} onChange={(value) => send({ type: "setGroupMaster", master: m.id, value })} /></Mappable>
        ))}
        {[{ id: 0, name: "Speed" }, ...speeds].map((m) => (
          <Mappable key={`speed ${m.id}`} name={m.name} action={{ type: "speed", master: m.id }}><Fader label={m.name} speed value={show.speeds[m.id] ?? 1} onChange={(value) => send({ type: "setSpeed", master: m.id, value })} /></Mappable>
        ))}
      </div>
      <div className="touch-keys">
        <Mappable name="Tap" action={{ type: "tapTempo", master: 0 }}><button className={lit ? "lit" : ""} disabled={!!leader} title={leader ? FOLLOWS[leader] : undefined} onPointerDown={(e) => { if (isMainButton(e)) send({ type: "tapTempo" }); }}
          onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) send({ type: "tapTempo" }); }}><Timer size={18} />{leader ?? "Tap"} {bpm}</button></Mappable>
        <LaserSwitch className="" size={18} />
        <Mappable name="Blackout" action={{ type: "blackout" }}><button className="stop" aria-pressed={show.blackout} onClick={() => send({ type: "setBlackout", on: !show.blackout })}><Moon size={18} />Blackout</button></Mappable>
        <Mappable name="Stop all" action={{ type: "stopAll" }}><button onClick={() => send({ type: "stopAll" })}><OctagonX size={18} />Stop all</button></Mappable>
      </div>
    </aside>
  );
}
