import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { showError, useApp } from "./store";

const { label } = getCurrentWindow();
/** The stage view can have a window of its own, for example on a second screen. */
export const isStageWindow = label === "stage";

export const openStageWindow = () => void invoke("open_stage").catch(showError);

interface Picked { from: string; selection: number[] }

/** Keeps the same lights selected in both windows. The engine already keeps everything else the same. */
export async function shareSelection() {
  let known = "";
  const tell = () => void emit("selection", { from: label, selection: useApp.getState().selection } satisfies Picked).catch(showError);
  await listen<Picked>("selection", ({ payload: { from, selection } }) => {
    if (from === label) return;
    // What came from the other window must not go back to it.
    known = selection.join();
    useApp.setState({ selection });
  });
  useApp.subscribe(({ selection }) => {
    if (selection.join() === known) return;
    known = selection.join();
    tell();
  });
  if (isStageWindow) await emit("stage-opened");
  else await listen("stage-opened", tell);
}
