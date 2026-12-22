import { type DockviewApi, DockviewReact, type DockviewReadyEvent, type DockviewTheme } from "dockview-react";
import "dockview-react/dist/styles/dockview.css";
import { AddFixtures } from "./AddFixtures";
import { Autoscript } from "./autoscript/Autoscript";
import { ControlMapping } from "./ControlMapping";
import { Effects } from "./Effects";
import { Functions } from "./Functions";
import { Masters } from "./Masters";
import { PatchList } from "./PatchList";
import { Presets } from "./Presets";
import { Properties } from "./Properties";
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
  stage: StageView,
  functions: Functions,
  controls: ControlMapping,
  scenes: SceneList,
  scene: SceneSteps,
  effects: Effects,
  presets: Presets,
  masters: Masters,
  timeline: TimelinePanel,
  autoscript: Autoscript,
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
  scenes: "Scene list",
  scene: "Scene",
  effects: "Effects",
  presets: "Presets",
  masters: "Masters",
  timeline: "Timeline",
  autoscript: "Autoscript",
};

export type LayoutName = "Patch" | "Scenes" | "Timeline" | "Stage" | "Controls";
export const LAYOUTS: LayoutName[] = ["Patch", "Scenes", "Timeline", "Stage", "Controls"];

const STORAGE = "hertz.workspace";
const theme: DockviewTheme = { name: "hertz", className: "dockview-theme-hertz", colorScheme: "dark", gap: 4 };
let api: DockviewApi | null = null;

type Position = Parameters<DockviewApi["addPanel"]>[0]["position"];

function add(id: PanelId, position?: Position, size?: { initialWidth?: number; initialHeight?: number }) {
  return api!.addPanel({ id, component: id, title: PANELS[id], position, ...size });
}

export function applyLayout(name: LayoutName) {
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
  } else if (name === "Scenes") {
    add("effects");
    add("stage", { referencePanel: "effects", direction: "below" }, { initialHeight: 290 });
    add("functions", { referencePanel: "stage", direction: "right" }, { initialWidth: width * 0.58 });
    add("scenes", { referencePanel: "effects", direction: "right" }, { initialWidth: width * 0.55 });
    add("scene", { referencePanel: "scenes", direction: "right" }, { initialWidth: width * 0.39 });
    add("presets", { referencePanel: "effects", direction: "within" });
    add("masters", { referencePanel: "scene", direction: "within" });
    api.getPanel("effects")?.api.setActive();
    api.getPanel("scene")?.api.setActive();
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
type OwnLayouts = Record<string, ReturnType<DockviewApi["toJSON"]>>;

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
  if (api) localStorage.setItem(OWN, JSON.stringify({ ...ownLayouts(), [name]: api.toJSON() }));
}

export function deleteLayout(name: string) {
  const { [name]: _, ...rest } = ownLayouts();
  localStorage.setItem(OWN, JSON.stringify(rest));
}

export function openLayout(name: string) {
  const layout = ownLayouts()[name];
  if (!api || !layout) return;
  try {
    api.fromJSON(layout);
  } catch {
    // Saved by a version with other panels.
    applyLayout("Patch");
    throw new Error(`The layout ${name} does not fit this version of Hertz.`);
  }
}

/** Shows a panel, putting it back if it was closed. */
export function showPanel(id: PanelId) {
  (api?.getPanel(id) ?? add(id)).api.setActive();
}

function ready(event: DockviewReadyEvent) {
  api = event.api;
  try {
    // The arrangement belongs to this computer's screen, so it stays out of the project file.
    api.fromJSON(JSON.parse(localStorage.getItem(STORAGE) ?? ""));
  } catch {
    applyLayout("Patch");
  }
  api.onDidLayoutChange(() => {
    localStorage.setItem(STORAGE, JSON.stringify(event.api.toJSON()));
  });
}

export const Workspace = () => <DockviewReact className="workspace" theme={theme} components={components} onReady={ready} />;
