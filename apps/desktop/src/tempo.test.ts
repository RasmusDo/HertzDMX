import { expect, test } from "vitest";
import { beatLater, faster, tempoOf } from "./tempo";
import type { Clip } from "./types";

const clip = (startMs: number, offsetMs: number) => ({ startMs, offsetMs }) as Clip;

test("the grid follows the sound wherever the clip is", () => {
  expect(tempoOf(clip(0, 0), { bpm: 120, firstMs: 300 })).toEqual({ bpm: 120, firstBeatMs: 300 });
  expect(tempoOf(clip(5000, 0), { bpm: 120, firstMs: 300 })).toEqual({ bpm: 120, firstBeatMs: 1300 });
  expect(tempoOf(clip(0, 1000), { bpm: 120, firstMs: 300 })).toEqual({ bpm: 120, firstBeatMs: 1300 });
  // A first hit that is cut off is still the first bar.
  expect(tempoOf(clip(0, 0), { bpm: 120, firstMs: -10 })).toEqual({ bpm: 120, firstBeatMs: -10 });
});

test("a tempo that was heard wrong is quick to correct", () => {
  expect(faster({ bpm: 90, firstBeatMs: 100 }, 2)).toEqual({ bpm: 180, firstBeatMs: 100 });
  expect(faster({ bpm: 60, firstBeatMs: 3100 }, 2)).toEqual({ bpm: 120, firstBeatMs: 1100 });
  expect(faster({ bpm: 300, firstBeatMs: 0 }, 2).bpm).toBe(360);
  let tempo = { bpm: 120, firstBeatMs: 100 };
  tempo = beatLater(tempo);
  expect(tempo.firstBeatMs).toBe(600);
  for (let i = 0; i < 3; i++) tempo = beatLater(tempo);
  expect(tempo.firstBeatMs).toBe(100);
});
