import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { create } from "zustand";
import { createQueue } from "./queue";
import type { ControlStatus, FixtureProfile, LiveFrame, Snapshot } from "./types";

interface AppState {
  show: Snapshot | null;
  live: LiveFrame | null;
  library: FixtureProfile[];
  controls: ControlStatus | null;
  /** In the order the fixtures were picked. */
  selection: number[];
  path: string | null;
  error: string | null;
}

export const useApp = create<AppState>(() => ({
  show: null, live: null, library: [], controls: null, selection: [], path: null, error: null,
}));

const set = useApp.setState;

export const showError = (error: unknown) => set({ error: String(error) });
export const select = (selection: number[]) => set({ selection });
export const send = createQueue((command) => invoke("apply", { command }), showError);

let gesture = Date.now();
/** Every change made with the same number becomes one undo step. */
export const newGesture = () => ++gesture;

function receive(show: Snapshot) {
  const ids = new Set(show.project.fixtures.map((f) => f.id));
  set(({ selection }) => ({ show, selection: selection.filter((id) => ids.has(id)) }));
}

export async function start() {
  await listen<Snapshot>("show-changed", (event) => receive(event.payload));
  await listen<LiveFrame>("live-frame", (event) => set({ live: event.payload }));
  await listen<ControlStatus>("control-changed", (event) => set({ controls: event.payload }));
  set({ controls: await invoke<ControlStatus>("control_status") });
  set({ library: await invoke<FixtureProfile[]>("fixture_library") });
  receive(await invoke<Snapshot>("snapshot"));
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
