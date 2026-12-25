import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { create } from "zustand";
import { createQueue } from "./queue";
import type { Category } from "./attributes";
import { contentsOf } from "./contents";
import type { AgentStatus, Attribute, Backup, ControlStatus, EffectTemplate, FixtureProfile, LiveFrame, Look, MicrophoneStatus, Planned, Scene, ShowUpdate, Snapshot, SoundStatus, StepPlace, SyncStatus } from "./types";
import { fixtureOf, without, zoneOf } from "./zones";

/** Channels that the user corrects, on a light in the show or in the library. */
export interface Adjusting {
  profile: FixtureProfile;
  mode: number;
  /** A light in the show to try the changes on. */
  light: number | null;
  onSaved?: (profile: FixtureProfile) => void;
}

interface AppState {
  show: Snapshot | null;
  live: LiveFrame | null;
  templates: EffectTemplate[];
  controls: ControlStatus | null;
  /** Lights and zones, in the order they were picked. */
  selection: number[];
  /** The scene open in the Scene panel. */
  scene: number | null;
  /** The functions to save as a scene, while the user gives it a name. */
  saving: Category[] | null;
  /** The scene that was just made or changed, until its message is closed. */
  saved: { scene: number; changed: boolean } | null;
  /** The type of light whose channels the user adjusts. */
  adjusting: Adjusting | null;
  /** The step that was taken into the programmer to change it. */
  changing: StepPlace | null;
  /** The scene that gets the programmer as its next step. */
  adding: number | null;
  /** The scene under the pointer. The stage shows its lights. */
  pointed: number | null;
  /** When each light of the open effect has its turn, for the stage. */
  order: Map<number, number> | null;
  /** The step whose effects the Effects panel shows, and the effect to open. Without one it shows the programmer. */
  editing: { place: StepPlace; effect: number | null } | null;
  /** The timeline open in the Timeline panel. Empty shows the first one. */
  timeline: number | null;
  sound: SoundStatus;
  dj: SyncStatus;
  microphone: MicrophoneStatus;
  agents: AgentStatus;
  /** Lights about to be added or moved, for the universe panel. */
  planned: Planned[];
  path: string | null;
  /** Unsaved work from before Hertz last closed, until the user has decided about it. */
  recovered: Backup | null;
  error: string | null;
}

export const useApp = create<AppState>(() => ({
  show: null, live: null, templates: [], controls: null, selection: [], scene: null, saving: null, saved: null, adjusting: null, changing: null, adding: null, pointed: null, order: null, editing: null, timeline: null, sound: { device: null, error: null },
  dj: { state: "off", message: "", advice: null, following: null, decks: [] }, microphone: { device: null, error: null }, agents: { on: false, error: null, done: [] }, planned: [], path: null, recovered: null, error: null,
}));

const set = useApp.setState;

export const showError = (error: unknown) => set({ error: String(error) });
export const select = (selection: number[]) => set({ selection: without(selection) });
/** Deletes the selected lights. A zone is only a part of one, so it never takes its light along. */
export function deleteSelected() {
  const { selection } = useApp.getState();
  const lights = selection.filter((id) => !zoneOf(id));
  if (lights.length) send({ type: "unpatch", fixtures: lights });
  else if (selection.length) showError("A zone is part of its light. Select the whole light to delete it.");
}
export const send = createQueue((command) => invoke("apply", { command }), showError);

export const isProgrammerEmpty = (show: Snapshot) =>
  !Object.keys(show.programmer).length && !show.programmerPresets.length && !show.programmerEffects.length;

export const SNEAK_MS = 2000;
/** What is in the programmer, as if it were a step. */
export const programmerLook = (show: Snapshot): Look => ({ values: show.programmer, presets: show.programmerPresets, effects: show.programmerEffects });

/** Asks for the name of a new scene, with everything in the programmer. */
export function startSaving() {
  const { show } = useApp.getState();
  if (show && !isProgrammerEmpty(show)) set({ saving: contentsOf(show.project, [programmerLook(show)]).categories });
}

let savingScene = false;
/** Makes a scene of the programmer, which goes on running as that scene. Without attributes it holds everything. */
export function saveAsScene(name: string, folder: string, attributes: Attribute[]) {
  savingScene = true;
  set({ saving: null });
  send({ type: "createScene", name, folder, attributes, start: true });
}

/** Takes a step into the programmer to change it. */
export function changeStep(place: StepPlace) {
  const { show, live } = useApp.getState();
  const look = show && stepAt(show, place)?.look;
  if (!look) return;
  // The Effects panel then shows what was loaded.
  set({ editing: null, saved: null, saving: null, adding: null, changing: place, selection: contentsOf(show.project, [look]).lights });
  send({ type: "loadStep", ...place });
  // Otherwise the old look would show wherever something is taken out of it.
  if (live?.scenes.some((s) => s.scene === place.scene)) send({ type: "stop", scene: place.scene });
}

export function saveChanges() {
  const { changing } = useApp.getState();
  if (!changing) return;
  send({ type: "storeStep", ...changing, merge: false, start: true });
  set({ changing: null, saved: { scene: changing.scene, changed: true } });
}

/** Takes the last step of a scene into the programmer, to make the next one from it. */
export function startNextStep({ id, steps }: Scene) {
  changeStep({ scene: id, step: steps.at(-1)!.id });
  set({ changing: null, adding: id });
}

export function addNextStep(scene: number) {
  send({ type: "addStep", scene, start: true });
  set({ adding: null, saved: { scene, changed: true } });
}

/** Slowly lets go of the selected lights, or of everything when no light is selected. */
export const fadeOutProgrammer = () => send({ type: "releaseProgrammer", fixtures: useApp.getState().selection, fade: { unit: "ms", value: SNEAK_MS } });

let gesture = Date.now();
/** Every change made with the same number becomes one undo step. */
export const newGesture = () => ++gesture;

/** A new scene or timeline opens right away. A removed one closes. */
function stillOpen(open: number | null, before: { id: number }[] | undefined, now: { id: number }[]) {
  const added = before && now.length === before.length + 1 ? now.find((item) => !before.some((b) => b.id === item.id)) : undefined;
  return added?.id ?? (now.some((item) => item.id === open) ? open : null);
}

export const stepAt = (show: Snapshot, { scene, step }: StepPlace) => show.project.scenes.find((s) => s.id === scene)?.steps.find((s) => s.id === step);

function receive(update: ShowUpdate) {
  const project = update.project ?? useApp.getState().show?.project;
  // Only before the first complete show, which is on its way.
  if (!project) return;
  const show = { ...update, project };
  set((old) => {
    const before = old.show?.project;
    const scene = stillOpen(old.scene, before?.scenes, show.project.scenes);
    const timeline = stillOpen(old.timeline, before?.timelines, show.project.timelines);
    let saved = show.project.scenes.some((s) => s.id === old.saved?.scene) ? old.saved : null;
    if (savingScene && before && show.project.scenes.length > before.scenes.length) {
      savingScene = false;
      saved = scene === null ? null : { scene, changed: false };
    }
    const [wasEmpty, empty] = [!old.show || isProgrammerEmpty(old.show), isProgrammerEmpty(show)];
    // New work matters more than a message about the last scene.
    if (wasEmpty && !empty) saved = null;
    const changing = old.changing && stepAt(show, old.changing) && (wasEmpty || !empty) ? old.changing : null;
    const adding = show.project.scenes.some((s) => s.id === old.adding) && (wasEmpty || !empty) ? old.adding : null;
    const editing = old.editing && stepAt(show, old.editing.place) ? old.editing : null;
    return { show, scene, saved, saving: empty ? null : old.saving, changing, adding, editing, timeline, selection: before === show.project ? old.selection : old.selection.filter((id) => fixtureOf(show.project, id)) };
  });
}

export async function start() {
  await listen<ShowUpdate>("show-changed", (event) => receive(event.payload));
  await listen<LiveFrame>("live-frame", (event) => set({ live: event.payload }));
  await listen<ControlStatus>("control-changed", (event) => set({ controls: event.payload }));
  await listen<SoundStatus>("sound-changed", (event) => set({ sound: event.payload }));
  await listen<SyncStatus>("dj-changed", (event) => set({ dj: event.payload }));
  // A page with only buttons has no other place to say why the lights do not react.
  await listen<MicrophoneStatus>("microphone-changed", ({ payload }) => set({ microphone: payload, ...(payload.error && { error: payload.error }) }));
  await listen<AgentStatus>("agents-changed", (event) => set({ agents: event.payload }));
  set({ agents: await invoke<AgentStatus>("agent_status") });
  set({ controls: await invoke<ControlStatus>("control_status"), sound: await invoke<SoundStatus>("sound_status"), dj: await invoke<SyncStatus>("dj_status"), microphone: await invoke<MicrophoneStatus>("microphone_status") });
  set({ templates: await invoke<EffectTemplate[]>("effect_templates") });
  const first = await invoke<ShowUpdate>("snapshot");
  // A complete show that already arrived is newer than this one.
  if (!useApp.getState().show) receive(first);
  // The rest is about the project file, which belongs to the main window.
  if (getCurrentWindow().label !== "main") return;
  await listen<string>("backup-failed", (event) => showError(`Hertz could not back up your work. Save it yourself. ${event.payload}`));
  set(await invoke<ProjectStatus>("project_status"));
  const problems = await invoke<string[]>("library_problems");
  if (problems.length) showError(problems.join(" "));
  await getCurrentWindow().onCloseRequested(async (event) => {
    if (await mayDiscard()) await invoke("discard_changes").catch(showError);
    else event.preventDefault();
  });
}

type ProjectStatus = Pick<AppState, "path" | "recovered">;

/** Works for paths from both Windows and macOS. */
export const fileName = (path: string | null) => path?.split(/[\\/]/).at(-1) ?? "Untitled";

const filters = [{ name: "Hertz project", extensions: ["hertz"] }];

async function mayDiscard() {
  if (!useApp.getState().show?.unsaved) return true;
  return ask("Your project file will not have the changes since the last save. A copy stays under File, Restore a backup.", {
    title: "Discard unsaved changes?", kind: "warning", okLabel: "Discard", cancelLabel: "Keep editing",
  });
}

export async function attempt(action: () => Promise<void>) {
  try {
    await action();
  } catch (error) {
    showError(error);
  }
}

export const newProject = () => attempt(async () => {
  if (!(await mayDiscard())) return;
  await invoke("new_project");
  set({ path: null, selection: [], editing: null });
});

export const openProject = () => attempt(async () => {
  if (!(await mayDiscard())) return;
  const path = await open({ filters });
  if (!path) return;
  await showOpened(await invoke<string[]>("open_project", { path }));
});

/** After a project or a backup was opened. */
export async function showOpened(missing: string[]) {
  set({ selection: [], editing: null, ...(await invoke<ProjectStatus>("project_status")) });
  if (missing.length) showError(`This audio is missing and will be silent: ${missing.join(", ")}`);
}

export const saveProject = (askWhere = false) => attempt(async () => {
  const current = useApp.getState().path;
  const path = askWhere || !current ? await save({ filters, defaultPath: current ?? "Show.hertz" }) : current;
  if (!path) return;
  await invoke("save_project", { path });
  set({ path });
});
