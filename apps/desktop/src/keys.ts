import { invoke } from "@tauri-apps/api/core";
import { showError, useApp } from "./store";

/** These already have a job in the window itself. */
const RESERVED = ["Escape", "Delete"];

export function mayPress(event: Pick<KeyboardEvent, "code" | "repeat" | "ctrlKey" | "metaKey" | "altKey">, typing: boolean, dialog: boolean) {
  return !RESERVED.includes(event.code) && !event.repeat && !typing && !dialog && !event.ctrlKey && !event.metaKey && !event.altKey;
}

const isLearning = () => {
  const learn = useApp.getState().controls?.learn;
  return learn?.type === "waiting" || learn?.type === "turnBack";
};

export const learn = (on: boolean) => void invoke("learn_control", { on }).catch(showError);

/** Returns true when there was something to stop. */
export function stopLearning() {
  if (!isLearning()) return false;
  learn(false);
  return true;
}

/** Sends key presses to the mappings. Returns a function that stops it. */
export function forwardKeys() {
  const key = (code: string, pressed: boolean) => void invoke("control_key", { code, pressed }).catch(showError);
  const release = () => void invoke("release_keys").catch(showError);
  const down = (event: KeyboardEvent) => {
    // macOS never reports the release of a key while Cmd is held.
    if (event.key === "Meta") release();
    const target = event.target as HTMLElement;
    const typing = target.matches("input:not([type=range]), select, textarea");
    if (!mayPress(event, typing, document.querySelector("dialog[open]") !== null)) return;
    // A mapped or learned key must not also press the focused button or scroll the page.
    const mapped = useApp.getState().show?.project.controls.mappings.some((m) => m.control.type === "key" && m.control.code === event.code);
    if (mapped || isLearning()) event.preventDefault();
    key(event.code, true);
  };
  const up = (event: KeyboardEvent) => key(event.code, false);
  window.addEventListener("keydown", down);
  window.addEventListener("keyup", up);
  window.addEventListener("blur", release);
  return () => {
    window.removeEventListener("keydown", down);
    window.removeEventListener("keyup", up);
    window.removeEventListener("blur", release);
    release();
  };
}
