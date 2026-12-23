import { type DockviewApi, DockviewReact, type DockviewReadyEvent, type DockviewTheme } from "dockview-react";
import { useEffect } from "react";
import { create } from "zustand";
import "dockview-react/dist/styles/dockview.css";
import { AddFixtures } from "./AddFixtures";
import { Autoscript } from "./autoscript/Autoscript";
import { ControlMapping } from "./ControlMapping";
import { DjDecks } from "./DjDecks";
import { BlockSettings } from "./effects/BlockSettings";
import { Library } from "./effects/Library";
import { Effects } from "./Effects";
import { Functions } from "./Functions";
import { Masters } from "./Masters";
import { PatchList } from "./PatchList";
import { Presets } from "./Presets";
import { Properties } from "./Properties";
import { SceneBoard } from "./SceneBoard";
import { SceneList } from "./SceneList";
import { SceneSteps } from "./SceneSteps";
import { StageView } from "./StageView";
import { TimelinePanel } from "./TimelinePanel";
import { UniverseGrid } from "./UniverseGrid";

const components = {
  universe: UniverseGrid,
  patchlist: PatchList,
  add: AddFixtures,
  properties: Properties,
  stage: () => <StageView />,
  functions: Functions,
  controls: ControlMapping,
  board: () => <SceneBoard />,
  scenes: SceneList,
  scene: SceneSteps,
  effects: Effects,
  library: Library,
  block: BlockSettings,
  presets: Presets,
  masters: Masters,
  timeline: TimelinePanel,
  autoscript: Autoscript,
  decks: DjDecks,
};
export type PanelId = keyof typeof components;

export const PANELS: Record<PanelId, string> = {
  universe: "DMX universe",
  patchlist: "Patchlist",
  add: "Add fixtures",
  properties: "Properties",
  stage: "Stageview",
  functions: "Functions",
  controls: "Control mapping",
  board: "Scene buttons",
  scenes: "Scene list",
  scene: "Scene",
  effects: "Effects",
  library: "Effect library",
  block: "Block settings",
  presets: "Presets",
  masters: "Masters",
  timeline: "Timeline",
  autoscript: "Autoscript",
  decks: "DJ decks",
};

/** The pages along the top. Touch has no panels to move. */
export type Tab = "setup" | "control" | "touch";
export const TABS: [Tab, string, string][] = [
  ["setup", "Setup", "Add lights, set their addresses and place them"],
  ["control", "Control", "Build and play scenes, effects and timelines"],
  ["touch", "Touch", "Large buttons and faders for running the show"],
];

/** Which tab each built-in layout belongs to. The first one of a tab is where it starts. */
export const LAYOUTS = { Patch: "setup", Controls: "setup", Effects: "control", Scenes: "control", Timeline: "control", Stage: "control" } as const satisfies Record<string, Tab>;
export type LayoutName = keyof typeof LAYOUTS;
export const layoutsOf = (tab: Tab) => (Object.keys(LAYOUTS) as LayoutName[]).filter((name) => LAYOUTS[name] === tab);
export const isBuiltIn = (name: unknown): name is LayoutName => typeof name === "string" && Object.hasOwn(LAYOUTS, name);

type Arrangement = ReturnType<DockviewApi["toJSON"]>;
/** Panels about the lights themselves rather than about what they do. */
const SETUP: string[] = ["universe", "add", "controls"] satisfies PanelId[];
const homeOf = (id: string): Tab => (SETUP.includes(id) || id === "patchlist" || id === "properties" ? "setup" : "control");
/** The tab for an arrangement from before there were tabs. */
export const tabFor = (panels: string[]): Tab => (panels.some((id) => SETUP.includes(id)) ? "setup" : "control");

/** Older versions kept a single arrangement here. It stays, and becomes the first one of the tab it fits. */
const BEFORE_TABS = "hertz.workspace";
const LAST_TAB = "hertz.tab";
const storage = (tab: Tab) => `hertz.workspace.${tab}`;

const lastTab = localStorage.getItem(LAST_TAB);
export const useTab = create<{ tab: Tab }>(() => ({ tab: TABS.find(([id]) => id === lastTab)?.[0] ?? "setup" }));
export function openTab(tab: Tab) {
  if (tab === useTab.getState().tab) return;
  // Each tab makes its panels anew.
  api = null;
  localStorage.setItem(LAST_TAB, tab);
  useTab.setState({ tab });
}

const theme: DockviewTheme = { name: "hertz", className: "dockview-theme-hertz", colorScheme: "dark", gap: 4 };
let api: DockviewApi | null = null;

type Position = Parameters<DockviewApi["addPanel"]>[0]["position"];

function add(id: PanelId, position?: Position, size?: { initialWidth?: number; initialHeight?: number }) {
  return api!.addPanel({ id, component: id, title: PANELS[id], position, ...size });
}

/** Opens a built-in layout in its tab. */
export function applyLayout(name: LayoutName) {
  arrange(LAYOUTS[name], name);
}

/** Arranges a tab, which may not be open yet. */
function arrange(tab: Tab, layout: LayoutName | Arrangement) {
  localStorage.setItem(storage(tab), JSON.stringify(layout));
  if (useTab.getState().tab === tab) restore(tab);
  else openTab(tab);
}

function build(name: LayoutName) {
  if (!api) return;
  api.clear();
  const { width, height } = api;
  // Stageview and Functions stay along the bottom, the work area above them changes.
  if (name === "Patch") {
    add("universe");
    add("stage", { referencePanel: "universe", direction: "below" }, { initialHeight: 290 });
    add("functions", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.58 });
    add("patchlist", { referencePanel: "universe", direction: "right" }, { initialWidth: width * 0.5 });
    add("properties", { referencePanel: "patchlist", direction: "right" }, { initialWidth: 300 });
    add("add", { referencePanel: "properties", direction: "within" });
  } else if (name === "Effects") {
    // Select lights in the middle, take effects from the left, arrange them on the beats below and change them on the right.
    add("stage");
    add("effects", { referencePanel: "stage", direction: "below" }, { initialHeight: Math.max(300, height * 0.47) });
    add("library", { referencePanel: "stage", direction: "left" }, { initialWidth: Math.min(300, width * 0.22) });
    add("block", { referencePanel: "stage", direction: "right" }, { initialWidth: Math.min(380, width * 0.27) });
    for (const id of ["board", "scenes", "autoscript"] as const) add(id, { referencePanel: "effects", direction: "within" });
    for (const id of ["functions", "presets", "scene", "masters"] as const) add(id, { referencePanel: "block", direction: "within" });
    for (const id of ["effects", "block"] as const) api.getPanel(id)?.api.setActive();
  } else if (name === "Scenes") {
    add("board");
    add("stage", { referencePanel: "board", direction: "below" }, { initialHeight: Math.min(330, height / 2) });
    add("functions", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.58 });
    add("scene", { referencePanel: "board", direction: "right" }, { initialWidth: width * 0.45 });
    add("scenes", { referencePanel: "board", direction: "within" });
    add("autoscript", { referencePanel: "board", direction: "within" });
    add("effects", { referencePanel: "scene", direction: "within" });
    add("presets", { referencePanel: "scene", direction: "within" });
    add("masters", { referencePanel: "functions", direction: "within" });
    for (const id of ["board", "scene", "functions"] as const) api.getPanel(id)?.api.setActive();
  } else if (name === "Timeline") {
    add("timeline");
    add("stage", { referencePanel: "timeline", direction: "below" }, { initialHeight: Math.min(290, height / 2) });
    add("scenes", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.6 });
    add("scene", { referencePanel: "scenes", direction: "right" }, { initialWidth: width * 0.4 });
  } else if (name === "Controls") {
    add("controls");
    add("stage", { referencePanel: "controls", direction: "below" }, { initialHeight: 290 });
    add("functions", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.58 });
  } else {
    add("stage");
    add("functions", { referencePanel: "stage", direction: "below" }, { initialHeight: Math.min(290, height / 2) });
    add("presets", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.42 });
    add("masters", { referencePanel: "presets", direction: "within" });
    add("patchlist", { referencePanel: "presets", direction: "within" });
    add("properties", { referencePanel: "presets", direction: "within" });
    api.getPanel("presets")?.api.setActive();
  }
}

const OWN = "hertz.layouts";
/** Layouts from before there were tabs have no tab. */
type OwnLayouts = Record<string, Arrangement & { tab?: Tab }>;

/** Layouts saved on this computer, by name. */
export function ownLayouts(): OwnLayouts {
  try {
    return JSON.parse(localStorage.getItem(OWN) ?? "{}") as OwnLayouts;
  } catch {
    return {};
  }
}

/** Saves how the panels are arranged now. The same name replaces the layout. */
export function saveLayout(name: string) {
  if (api) localStorage.setItem(OWN, JSON.stringify({ ...ownLayouts(), [name]: { ...api.toJSON(), tab: useTab.getState().tab } }));
}

export function deleteLayout(name: string) {
  const { [name]: _, ...rest } = ownLayouts();
  localStorage.setItem(OWN, JSON.stringify(rest));
}

export function openLayout(name: string) {
  const layout = ownLayouts()[name];
  if (!layout) return;
  // Saved by a version with other panels.
  if (!Object.values(layout.panels).every((panel) => (panel.contentComponent ?? "") in components)) {
    throw new Error(`The layout ${name} does not fit this version of Hertz.`);
  }
  const { tab, ...arrangement } = layout;
  arrange(tab ?? tabFor(Object.keys(layout.panels)), arrangement);
}

/** A panel to show as soon as its tab is open. */
let wanted: PanelId | null = null;

/** Shows a panel, putting it back if it was closed. */
export function showPanel(id: PanelId) {
  if (api) {
    // Autoscript needs room, and every built-in layout starts with its largest panel. The waveforms need width.
    const beside = id === "autoscript" ? api.panels[0] : id === "decks" ? api.getPanel("functions") : undefined;
    return (api.getPanel(id) ?? add(id, beside && { referencePanel: beside, direction: "within" })).api.setActive();
  }
  // The Touch page is open.
  wanted = id;
  openTab(homeOf(id));
}

export const isOpen = (id: PanelId) => !!api?.getPanel(id);
/** Brings a panel to the front if it is there, and leaves the focus where it is. */
export function activatePanel(id: PanelId) {
  const panel = api?.getPanel(id);
  if (panel && !panel.api.isVisible) panel.api.setActive();
}

const read = (key: string): unknown => {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null");
  } catch {
    return null;
  }
};

/** The single arrangement of older versions, if it fits this tab. */
function beforeTabs(tab: Tab) {
  const before = read(BEFORE_TABS) as Arrangement | null;
  return before?.panels && tabFor(Object.keys(before.panels)) === tab ? before : null;
}

/** Set once the layout for effects with the timeline was shown. */
const SAW_EFFECTS = "hertz.workspace.effects.timeline";
const EARLIER = "My earlier layout";

/** Opens the layout for effects the first time. What the user had before becomes a layout of its own. */
function introduceEffects(tab: Tab) {
  if (tab !== "control" || localStorage.getItem(SAW_EFFECTS)) return;
  localStorage.setItem(SAW_EFFECTS, "yes");
  const saved = (read(storage(tab)) ?? beforeTabs(tab)) as Arrangement | string | null;
  if (!saved) return;
  if (typeof saved === "object") {
    const name = EARLIER in ownLayouts() ? `${EARLIER} 2` : EARLIER;
    localStorage.setItem(OWN, JSON.stringify({ ...ownLayouts(), [name]: { ...saved, tab } }));
  }
  localStorage.setItem(storage(tab), JSON.stringify("Effects" satisfies LayoutName));
}

/** Puts the panels of a tab back where they were. The arrangement belongs to this computer's screen, so it stays out of the project file. */
function restore(tab: Tab) {
  introduceEffects(tab);
  const saved = read(storage(tab));
  const first = layoutsOf(tab)[0]!;
  if (isBuiltIn(saved)) return build(saved);
  const arrangement = (saved ?? beforeTabs(tab)) as Arrangement | null;
  if (!arrangement) return build(first);
  try {
    api!.fromJSON(arrangement);
  } catch {
    build(first);
  }
}

function ready(tab: Tab, event: DockviewReadyEvent) {
  api = event.api;
  restore(tab);
  if (wanted) showPanel(wanted);
  api.onDidLayoutChange(() => {
    // Closing a tab also takes its panels apart, which is not a change to keep.
    if (event.api === api && useTab.getState().tab === tab) localStorage.setItem(storage(tab), JSON.stringify(event.api.toJSON()));
  });
}

export function Workspace({ tab }: { tab: Tab }) {
  useEffect(() => { wanted = null; }, []);
  // Shift and drag makes a panel float. It stays inside the work area, or its handle could end up under the bars or above the window.
  return <DockviewReact className="workspace" theme={theme} components={components} floatingGroupBounds="boundedWithinViewport" onReady={(event) => ready(tab, event)} />;
}
