import type { SyncStatus } from "./types";

/** The color of the status dot for each state. */
export const STATES: Record<SyncStatus["state"], string> = {
  off: "", searching: "warning", waiting: "", following: "sending", error: "error",
};

/** Minutes and seconds, such as 3:07. */
export function duration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
