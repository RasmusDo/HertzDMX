import { AudioLines, Cable, CirclePlus, Clapperboard, Eraser, EyeOff, Grid3x3, Keyboard, LayoutDashboard, Lightbulb, type LucideIcon, Moon, OctagonX, Redo2, Save, SlidersVertical, Sparkles, Spline, Undo2, Waves } from "lucide-react";
import { useEffect, useState } from "react";
import { AgentsDialog } from "./AgentsDialog";
import { AccentDialog } from "./AccentDialog";
import { AboutDialog } from "./AboutDialog";
import { AdjustDialog } from "./AdjustDialog";
import { BackupsDialog, RecoveryDialog } from "./Backups";
import { ContextMenu } from "./ContextMenu";
import { STATES } from "./dj";
import { DjDialog } from "./DjDialog";
import { ErrorBar } from "./ErrorBar";
import { Help, openHelp, toggleHelp, useHelpOpen } from "./help/Help";
import { forwardKeys, isTaken, stopLearning } from "./keys";
import { LaserSwitch } from "./LaserSwitch";
import { MapControl } from "./MapControl";
import { PalettesDialog, PaletteTool } from "./ShowPalettes";
import { Menu } from "./Menu";
import { MicrophoneDialog, openMicrophone } from "./MicrophoneDialog";
import { FOLLOWS, leaderOf } from "./music";
import { OutputDialog } from "./OutputDialog";
import { summarize } from "./outputs";
import { SaveBar } from "./SaveBar";
import { attempt, deleteSelected, fadeOutProgrammer, fileName, isProgrammerEmpty, newProject, openProject, saveProject, select, send, SNEAK_MS, startSaving, useApp } from "./store";
import { Touch } from "./Touch";
import type { Snapshot } from "./types";
import { LayoutsDialog } from "./LayoutsDialog";
import { openStageWindow } from "./windows";
import { applyLayout, LAYOUTS, type LayoutName, layoutsOf, openLayout, openTab, ownLayouts, PANELS, type PanelId, showPanel, TABS, useTab, Workspace } from "./workspace";
import { countLights, zoneOf } from "./zones";

const selectAll = () => select(useApp.getState().show?.project.fixtures.map((f) => f.id) ?? []);

/** What each built-in layout is for. */
const LAYOUT_TOOLS: Record<LayoutName, [LucideIcon, string]> = {
  Effects: [Spline, "Layout for giving lights effects and saving them as scenes"],
  Patch: [Grid3x3, "Layout for adding and addressing lights"],
  Controls: [Keyboard, "Layout for MIDI and keyboard mappings"],
  Scenes: [Clapperboard, "Layout for building scenes and effects"],
  Timeline: [AudioLines, "Layout for scenes along music"],
  Stage: [LayoutDashboard, "Layout with a large stage view"],
};
const MOD = navigator.userAgent.includes("Mac") ? "Cmd+" : "Ctrl+";

/** Only here does Delete mean the selected lights. After a click in the scene list, for example, it must not touch the patch. */
const SHOWS_LIGHTS = ".dv-content-container .stage, .patch-list, .universe";

function useShortcuts() {
  useEffect(() => {
    let atLights = false;
    // The key goes to the panel around the lights, or to the whole window.
    const onPress = (event: PointerEvent) => { atLights = !!(event.target as Element).closest(SHOWS_LIGHTS); };
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const typing = target.matches("input:not([type=range]), select, textarea");
      const { selection } = useApp.getState();
      if (document.querySelector("dialog[open]")) return;
      if (event.ctrlKey || event.metaKey) {
        const key = event.key.toLowerCase();
        if (key === "s") void saveProject(event.shiftKey);
        else if (key === "o") void openProject();
        else if (key === "n") void newProject();
        else if (TABS[Number(key) - 1]) openTab(TABS[Number(key) - 1]![0]);
        else if (typing) return;
        else if (key === "y" || (key === "z" && event.shiftKey)) send({ type: "redo" });
        else if (key === "z") send({ type: "undo" });
        else if (key === "a") selectAll();
        else return;
        event.preventDefault();
      } else if (event.key === "F1" && !isTaken(event.code)) {
        toggleHelp();
        event.preventDefault();
      } else if (event.key === "Escape" && stopLearning()) {
        event.preventDefault();
      } else if (!typing && event.key === "Escape") {
        select([]);
      } else if (!typing && event.key === "Delete" && selection.length && (target.closest(SHOWS_LIGHTS) || (atLights && target.querySelector(SHOWS_LIGHTS)))) {
        deleteSelected();
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onPress, true);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onPress, true);
    };
  }, []);
}

function Tool({ icon: Icon, label, onClick, disabled, pressed, title }: {
  icon: LucideIcon; label: string; onClick: () => void; disabled?: boolean; pressed?: boolean; title?: string;
}) {
  return (
    <button className="tool" disabled={disabled} aria-pressed={pressed} title={title} onClick={onClick}>
      <Icon size={18} />{label}
    </button>
  );
}

function TopBar({ onOutputs, onDj, onAgents, onBackups, onAccent, onAbout, onLayouts }: { onOutputs: () => void; onDj: () => void; onAgents: () => void; onBackups: () => void; onAccent: () => void; onAbout: () => void; onLayouts: () => void }) {
  const show = useApp((s) => s.show);
  const path = useApp((s) => s.path);
  const selection = useApp((s) => s.selection);
  const tab = useTab((s) => s.tab);
  return (
    <header className="top-bar">
      <div className="menu-row">
        <Menu label="File" items={[
          { label: "New", shortcut: `${MOD}N`, run: () => void newProject() },
          { label: "Open", shortcut: `${MOD}O`, run: () => void openProject() },
          { label: "Save", shortcut: `${MOD}S`, run: () => void saveProject() },
          { label: "Save as", shortcut: `${MOD}Shift+S`, run: () => void saveProject(true) },
          { label: "Restore a backup", run: onBackups },
          { label: "DMX output settings", run: onOutputs },
          { label: "DJ sync settings", run: onDj },
          { label: "Microphone settings", run: openMicrophone },
          { label: "AI agents", run: onAgents },
          { label: "Accent color", run: onAccent },
        ]} />
        <Menu label="Edit" items={[
          { label: "Undo", shortcut: `${MOD}Z`, disabled: !show?.canUndo, run: () => send({ type: "undo" }) },
          { label: "Redo", shortcut: `${MOD}Y`, disabled: !show?.canRedo, run: () => send({ type: "redo" }) },
          { label: "Select all lights", shortcut: `${MOD}A`, run: selectAll },
          { label: show?.lowlight ? "Highlight without dimming the others" : "Highlight and dim the others", run: () => send({ type: "setLowlight", on: !show?.lowlight }) },
          { label: "Delete selected lights", shortcut: "Delete", disabled: !selection.length, run: deleteSelected },
        ]} />
        <Menu label="Layout" items={[
          ...(Object.keys(LAYOUTS) as LayoutName[]).map((name) => ({ label: name, run: () => applyLayout(name) })),
          ...Object.keys(ownLayouts()).map((name) => ({ label: name, run: () => void attempt(async () => openLayout(name)) })),
          { label: "Save or delete layouts", disabled: tab === "touch", run: onLayouts },
        ]} />
        <Menu label="Window" items={[
          ...(Object.keys(PANELS) as PanelId[]).map((id) => ({ label: PANELS[id], run: () => showPanel(id) })),
          { label: "Stageview in its own window", run: openStageWindow },
        ]} />
        <Menu label="Help" items={[
          { label: "Help topics", shortcut: "F1", run: () => openHelp() },
          { label: "Your first show", run: () => openHelp("first-show") },
          { label: "Keyboard shortcuts", run: () => openHelp("shortcuts") },
          { label: "When something does not work", run: () => openHelp("problems") },
          { label: "About Hertz", run: onAbout },
        ]} />
        <span className="project-name">{fileName(path)}{show?.unsaved && " (unsaved)"}</span>
      </div>
      <div className="tab-row">
        <nav className="tabs" aria-label="Tabs">
          {TABS.map(([id, label, title], i) => (
            <button key={id} aria-current={tab === id ? "page" : undefined} title={`${title} (${MOD}${i + 1})`} onClick={() => openTab(id)}>{label}</button>
          ))}
        </nav>
        <span className="space" />
        {show && tab !== "touch" && <Live show={show} onDj={onDj} />}
      </div>
    </header>
  );
}

/** What has to stay in reach on every tab. The Touch page has its own, larger ones. */
function Live({ show, onDj }: { show: Snapshot; onDj: () => void }) {
  return (
    <div className="live">
      <Tempo onDj={onDj} />
      <label className="master" title="Grand master">
        <SlidersVertical size={15} />
        <input type="range" aria-label="Grand master" min={0} max={1} step={0.01} value={show.grandMaster}
          onChange={(e) => send({ type: "setGrandMaster", value: e.target.valueAsNumber })} />
        <output>{Math.round(show.grandMaster * 100)}%</output>
      </label>
      <PaletteTool />
      <div className="joined">
        <LaserSwitch className="tool" size={18} />
        <Tool icon={Moon} label="Blackout" pressed={show.blackout} onClick={() => send({ type: "setBlackout", on: !show.blackout })} />
        <Tool icon={OctagonX} label="Stop all" title="Stops every running scene and timeline, and turns lasers off" onClick={() => send({ type: "stopAll" })} />
      </div>
    </div>
  );
}

function Toolbar({ onOutputs }: { onOutputs: () => void }) {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  const tab = useTab((s) => s.tab);
  if (!show) return <div className="toolbar" />;
  const highlighting = show.highlight.length > 0;
  return (
    <div className="toolbar">
      <div className="joined" role="group" aria-label="Project">
        <Tool icon={Save} label="Save" onClick={() => void saveProject()} />
        <Tool icon={Undo2} label="Undo" disabled={!show.canUndo} onClick={() => send({ type: "undo" })} />
        <Tool icon={Redo2} label="Redo" disabled={!show.canRedo} onClick={() => send({ type: "redo" })} />
      </div>
      <div className="joined" role="group" aria-label="Programmer">
        <Tool icon={Eraser} label="Clear" title="Clears the programmer at once" disabled={isProgrammerEmpty(show)} onClick={() => send({ type: "clearProgrammer" })} />
        <Tool icon={Waves} label="Fade out" disabled={isProgrammerEmpty(show)}
          title={`Clears the ${selection.length ? "selected lights" : "programmer"} over ${SNEAK_MS / 1000} seconds`}
          onClick={fadeOutProgrammer} />
        <Tool icon={EyeOff} label="Blind" pressed={show.blind} title="Lets you build a look without showing it on the lights"
          onClick={() => send({ type: "setBlind", on: !show.blind })} />
        <Tool icon={Lightbulb} label="Highlight" pressed={highlighting} disabled={!highlighting && !selection.length}
          title="Shows the selected lights at full white, without changing the show"
          onClick={() => send({ type: "setHighlight", fixtures: highlighting ? [] : selection })} />
        <Tool icon={CirclePlus} label="Quick scene" title="Stores the programmer as a new scene" disabled={isProgrammerEmpty(show)}
          onClick={startSaving} />
      </div>
      <div className="joined" role="group" aria-label="Layouts">
        {layoutsOf(tab).map((name) => {
          const [icon, title] = LAYOUT_TOOLS[name];
          return <Tool key={name} icon={icon} label={name} title={title} onClick={() => applyLayout(name)} />;
        })}
      </div>
      <div className="joined" role="group" aria-label="Tools">
        <Tool icon={Sparkles} label="Autoscript" title="Makes scenes and effects from your lights and where they stand on the stage" onClick={() => showPanel("autoscript")} />
        <Tool icon={Cable} label="DMX output" onClick={onOutputs} />
      </div>
    </div>
  );
}

function Tempo({ onDj }: { onDj: () => void }) {
  const dj = useApp((s) => s.dj.state);
  const deck = useApp((s) => s.dj.following);
  const message = useApp((s) => s.dj.message);
  const leader = useApp(leaderOf);
  const bpm = useApp((s) => Math.round((s.live?.beats.find((b) => b.master === 0)?.bpm ?? 120) * 10) / 10);
  const lit = useApp((s) => ((s.live?.beats.find((b) => b.master === 0)?.beat ?? 0) % 1) < 0.25);
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    const number = Number(typed?.replace(",", "."));
    if (typed?.trim() && number >= 1 && number <= 360) send({ type: "setTempo", bpm: number });
    setTyped(null);
  };
  return (
    <div className="tempo">
      {leader === "Mic" && <button className="status sending" title={FOLLOWS.Mic} aria-label="Microphone" onClick={openMicrophone}><i /><span>Mic</span></button>}
      <button className={`status ${STATES[dj]}`} aria-label="DJ sync" title={message || "Follow the beat of a DJ"} onClick={onDj}><i /><span>{leader === "DJ" ? `Deck ${deck}` : "DJ sync"}</span></button>
      <label title={leader ? FOLLOWS[leader] : "Tempo in beats per minute"}>
        <input inputMode="decimal" aria-label="Tempo" disabled={!!leader} value={typed ?? bpm} onFocus={(e) => e.target.select()}
          onChange={(e) => setTyped(e.target.value)} onBlur={commit} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />
        BPM
      </label>
      <button className={lit ? "lit" : ""} disabled={!!leader} title="Press on each beat to set the tempo" onPointerDown={() => send({ type: "tapTempo" })}
        onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) send({ type: "tapTempo" }); }}>Tap</button>
    </div>
  );
}

function StatusBar({ onOutputs, onAgents }: { onOutputs: () => void; onAgents: () => void }) {
  const agents = useApp((s) => s.agents);
  // Read as text so the bar redraws only when the status changes, not on every frame.
  const output = useApp((s) => summarize(s.live?.outputs ?? []).text);
  const outputState = useApp((s) => summarize(s.live?.outputs ?? []).state);
  const lights = useApp((s) => s.show?.project.fixtures.length ?? 0);
  const selected = useApp((s) => (s.selection.some(zoneOf) ? countLights(s.selection) : s.selection.length));
  const [time, setTime] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => setTime(new Date()), 5000);
    return () => clearInterval(timer);
  }, []);
  return (
    <footer className="status-bar">
      <button className={`status ${outputState ?? ""}`} title={output} onClick={onOutputs}>
        <i /><span>{output}</span>
      </button>
      {(agents.on || agents.error) && (
        <button className={`status ${agents.error ? "error" : "sending"}`} title={agents.error ?? "AI agents can change this project"} onClick={onAgents}>
          <i /><span>{agents.done[0] ? `AI agents: ${agents.done[0].what}` : "AI agents"}</span>
        </button>
      )}
      <span className="space" />
      <span>{lights} {lights === 1 ? "light" : "lights"}, {selected} selected</span>
      <time>{time.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</time>
    </footer>
  );
}

export function App() {
  useShortcuts();
  useEffect(forwardKeys, []);
  const [outputsOpen, setOutputsOpen] = useState(false);
  const adjusting = useApp((s) => s.adjusting);
  const [accentOpen, setAccentOpen] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [backupsOpen, setBackupsOpen] = useState(false);
  const [layoutsOpen, setLayoutsOpen] = useState(false);
  const [djOpen, setDjOpen] = useState(false);
  const [agentsOpen, setAgentsOpen] = useState(false);
  const openAgents = () => setAgentsOpen(true);
  const openOutputs = () => setOutputsOpen(true);
  const openDj = () => setDjOpen(true);
  const tab = useTab((s) => s.tab);
  const helpOpen = useHelpOpen();
  return (
    <div className="app">
      <TopBar onOutputs={openOutputs} onDj={openDj} onAgents={openAgents} onBackups={() => setBackupsOpen(true)} onAccent={() => setAccentOpen(true)} onAbout={() => setAboutOpen(true)} onLayouts={() => setLayoutsOpen(true)} />
      {tab !== "touch" && <Toolbar onOutputs={openOutputs} />}
      <ErrorBar />
      <div className="beside-help">
        {tab === "touch" ? <Touch /> : <Workspace key={tab} tab={tab} />}
        {helpOpen && <Help dialogs={{ output: openOutputs, dj: openDj, microphone: openMicrophone, agents: openAgents, backups: () => setBackupsOpen(true), layouts: () => setLayoutsOpen(true) }} />}
      </div>
      <SaveBar />
      <StatusBar onOutputs={openOutputs} onAgents={openAgents} />
      <ContextMenu />
      <MapControl />
      <PalettesDialog />
      <MicrophoneDialog />
      <RecoveryDialog />
      {backupsOpen && <BackupsDialog onClose={() => setBackupsOpen(false)} />}
      {layoutsOpen && <LayoutsDialog onClose={() => setLayoutsOpen(false)} />}
      {accentOpen && <AccentDialog onClose={() => setAccentOpen(false)} />}
      {aboutOpen && <AboutDialog onClose={() => setAboutOpen(false)} />}
      {djOpen && <DjDialog onClose={() => setDjOpen(false)} />}
      {agentsOpen && <AgentsDialog onClose={() => setAgentsOpen(false)} />}
      {adjusting && <AdjustDialog key={adjusting.profile.id} {...adjusting} />}
      {outputsOpen && <OutputDialog onClose={() => setOutputsOpen(false)} />}
    </div>
  );
}
