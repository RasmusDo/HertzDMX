import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { create } from "zustand";
import { createQueue } from "./queue";
import type { ControlStatus, EffectTemplate, FixtureProfile, LiveFrame, ShowUpdate, Snapshot } from "./types";

interface AppState {
  show: Snapshot | null;
  live: LiveFrame | null;
  library: FixtureProfile[];
  templates: EffectTemplate[];
  controls: ControlStatus | null;
  /** In the order the fixtures were picked. */
  selection: number[];
  /** The scene open in the Scene panel. */
  scene: number | null;
  path: string | null;
  error: string | null;
}

export const useApp = create<AppState>(() => ({
  show: null, live: null, library: [], templates: [], controls: null, selection: [], scene: null, path: null, error: null,
}));

const set = useApp.setState;

export const showError = (error: unknown) => set({ error: String(error) });
export const select = (selection: number[]) => set({ selection });
export const send = createQueue((command) => invoke("apply", { command }), showError);

export const isProgrammerEmpty = (show: Snapshot) =>
  !Object.keys(show.programmer).length && !show.programmerPresets.length && !show.programmerEffects.length;

let gesture = Date.now();
/** Every change made with the same number becomes one undo step. */
export const newGesture = () => ++gesture;

function receive(update: ShowUpdate) {
  const project = update.project ?? useApp.getState().show?.project;
  // Only before the first complete show, which is on its way.
  if (!project) return;
  const show = { ...update, project };
  const ids = new Set(show.project.fixtures.map((f) => f.id));
  set((old) => {
    const { scenes } = show.project;
    const known = new Set(old.show?.project.scenes.map((s) => s.id));
    const added = old.show && scenes.length === known.size + 1 ? scenes.find((s) => !known.has(s.id)) : undefined;
    // A new scene opens right away. A removed one closes.
    const scene = added?.id ?? (scenes.some((s) => s.id === old.scene) ? old.scene : null);
    return { show, scene, selection: old.selection.filter((id) => ids.has(id)) };
  });
}

export async function start() {
  await listen<ShowUpdate>("show-changed", (event) => receive(event.payload));
  await listen<LiveFrame>("live-frame", (event) => set({ live: event.payload }));
  await listen<ControlStatus>("control-changed", (event) => set({ controls: event.payload }));
  set({ controls: await invoke<ControlStatus>("control_status") });
  set({ library: await invoke<FixtureProfile[]>("fixture_library"), templates: await invoke<EffectTemplate[]>("effect_templates") });
  const first = await invoke<ShowUpdate>("snapshot");
  // A complete show that already arrived is newer than this one.
  if (!useApp.getState().show) receive(first);
  await getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await mayDiscard())) event.preventDefault();
  });
}

const filters = [{ name: "Hertz project", extensions: ["hertz"] }];

async function mayDiscard() {
  if (!useApp.getState().show?.unsaved) return true;
  return ask("Your changes since the last save will be lost.", {
    title: "Discard unsaved changes?", kind: "warning", okLabel: "Discard", cancelLabel: "Keep editing",
  });
}

async function attempt(action: () => Promise<void>) {
  try {
    await action();
  } catch (error) {
    showError(error);
  }
}

export const newProject = () => attempt(async () => {
  if (!(await mayDiscard())) return;
  await invoke("new_project");
  set({ path: null, selection: [] });
});

export const openProject = () => attempt(async () => {
  if (!(await mayDiscard())) return;
  const path = await open({ filters });
  if (!path) return;
  await invoke("open_project", { path });
  set({ path, selection: [] });
});

export const saveProject = (askWhere = false) => attempt(async () => {
  const current = useApp.getState().path;
  const path = askWhere || !current ? await save({ filters, defaultPath: current ?? "Show.hertz" }) : current;
  if (!path) return;
  await invoke("save_project", { path });
  set({ path });
});
