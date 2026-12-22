import type { DeckTrack, SyncStatus } from "./types";

/** The color of the status dot for each state. */
export const STATES: Record<SyncStatus["state"], string> = {
  off: "", searching: "warning", waiting: "", following: "sending", error: "error",
};

/** Minutes and seconds, such as 3:07. */
export function duration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

export const trackName = (track: DeckTrack) => [track.title, track.artist].filter(Boolean).join(" - ") || `Track ${track.id}`;

/** Slices per second of the detailed waveform. */
export const DETAIL = 150;
/** Further off than this, the DJ jumped to another place. */
const JUMP_MS = 250;
/** How long it takes to correct most of a small difference. */
const SETTLE_MS = 300;

/** Moves the shown position on by `passed` milliseconds. Messages come a little early or late, so it glides to the `target` instead of shaking. */
export function glide(shown: number, target: number, passed: number, speed: number) {
  const next = shown + passed * speed;
  const off = target - next;
  return Math.abs(off) > JUMP_MS ? target : next + off * Math.min(1, passed / SETTLE_MS);
}

/** The hue of a part of the track. Numbered ones such as "Verse 2" share the color of their kind. */
export function phraseHue(name: string) {
  const hues: Record<string, number> = { Intro: 0, Up: 280, Down: 25, Verse: 215, Bridge: 50, Chorus: 130, Outro: 185 };
  return hues[name.split(" ")[0]!] ?? 215;
}

/** The first beat at or after `ms`, as its place in the list. */
export function beatFrom(beats: [number, number][], ms: number) {
  let [low, high] = [0, beats.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (beats[middle]![0] < ms) low = middle + 1;
    else high = middle;
  }
  return low;
}
