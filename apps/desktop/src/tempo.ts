import { invoke } from "@tauri-apps/api/core";
import { attempt, send, showError } from "./store";
import { beatMs, BEATS_PER_BAR } from "./timeline";
import type { Clip, Timeline } from "./types";

/** What Hertz heard in a sound file. Mirrors `Beat` in crates/hertz-audio. */
export interface Beat { bpm: number; firstMs: number }
export type Tempo = Pick<Timeline, "bpm" | "firstBeatMs">;

const [SLOWEST, FASTEST] = [1, 360];
/** A bar can begin this long before the timeline does, because the first hit of a song is often cut a little. */
const CUT_OFF = 50;

/** The same bars, counted from the first one on the timeline. */
function fromStart({ bpm, firstBeatMs }: Tempo): Tempo {
  const bar = BEATS_PER_BAR * beatMs(bpm);
  return { bpm, firstBeatMs: firstBeatMs - Math.floor((firstBeatMs + CUT_OFF) / bar) * bar };
}

/** The grid that fits a clip with this beat. */
export const tempoOf = (clip: Clip, beat: Beat) => fromStart({ bpm: beat.bpm, firstBeatMs: clip.startMs - clip.offsetMs + beat.firstMs });

export const faster = ({ bpm, firstBeatMs }: Tempo, times: number) =>
  fromStart({ bpm: Math.min(FASTEST, Math.max(SLOWEST, bpm * times)), firstBeatMs });

/** Every bar begins one beat later, for when the beat is right and the bar is not. */
export const beatLater = ({ bpm, firstBeatMs }: Tempo) => fromStart({ bpm, firstBeatMs: firstBeatMs + beatMs(bpm) });

export const hearBeat = (media: string) => invoke<Beat | null>("find_tempo", { media });

export function setTempo(timeline: Timeline, tempo: Tempo) {
  const { id, name, loop, fadeOut } = timeline;
  send({ type: "setTimelineSettings", timeline: id, settings: { name, loop, fadeOut, ...tempo } });
}

/** Listens to one sound on the timeline, the first one unless another is given. */
export const findTempo = (timeline: Timeline, clip?: Clip) => attempt(async () => {
  const sounds = timeline.clips.filter((c) => c.content.type === "audio").sort((a, b) => a.startMs - b.startMs);
  const sound = clip?.content.type === "audio" ? clip : sounds[0];
  if (sound?.content.type !== "audio") return showError("Add a sound file to this timeline first.");
  const beat = await hearBeat(sound.content.media);
  if (!beat) return showError("Hertz hears no steady beat in this sound. Set the tempo by hand, or tap along.");
  setTempo(timeline, tempoOf(sound, beat));
});
