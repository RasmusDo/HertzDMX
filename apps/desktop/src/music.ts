import type { LiveFrame, MusicPart, SoundLook, SyncStatus } from "./types";

export const PARTS: Record<MusicPart, string> = { quiet: "No music", calm: "Calm", groove: "Groove", build: "Build-up", drop: "Drop" };

/** What the lights do with the music. */
export const LOOKS: Record<SoundLook, string> = {
  rest: "Waiting for music", waves: "Slow waves", pulse: "Pulse", sides: "Side to side", run: "Chase", meter: "Bass meter", rise: "Rising", burst: "Full power",
};

/** What sets the main tempo. null while the user does. */
export function leaderOf({ dj, live }: { dj: Pick<SyncStatus, "state">; live: Pick<LiveFrame, "musicBpm"> | null }): "DJ" | "Mic" | null {
  if (dj.state === "following") return "DJ";
  return live?.musicBpm ? "Mic" : null;
}

export const FOLLOWS = { DJ: "The tempo follows the DJ", Mic: "The tempo follows the music that the microphone hears" };
