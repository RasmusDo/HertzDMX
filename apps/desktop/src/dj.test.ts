import { expect, test } from "vitest";
import { beatFrom, duration, glide, phraseHue, trackName } from "./dj";

test("a position in a track is shown in minutes and seconds", () => {
  expect([0, 999, 36_244, 187_000, 3_725_000].map(duration)).toEqual(["0:00", "0:00", "0:36", "3:07", "62:05"]);
});

test("a track without a title is shown by its number", () => {
  const track = { id: 1967, title: "", artist: "", phrase: null, version: null, problem: null };
  expect(trackName(track)).toBe("Track 1967");
  expect(trackName({ ...track, title: "Blue" })).toBe("Blue");
  expect(trackName({ ...track, title: "Blue", artist: "Ada" })).toBe("Blue - Ada");
});

test("the position glides over late messages and follows a jump at once", () => {
  // Every message is 40 ms late.
  let shown = 10_000;
  for (let i = 0; i < 60; i++) {
    const next = glide(shown, 10_000 + (i + 1) * 16 - 40, 16, 1);
    expect(next).toBeGreaterThan(shown);
    shown = next;
  }
  expect(shown).toBeCloseTo(10_920, -1);
  expect(glide(shown, 60_000, 16, 1)).toBe(60_000);
  expect(glide(5000, 5000, 16, 0)).toBe(5000);
});

test("numbered phrases share a color", () => {
  expect(phraseHue("Verse 1")).toBe(phraseHue("Verse 6"));
  expect(phraseHue("Chorus")).not.toBe(phraseHue("Up"));
});

test("finds the first beat in view", () => {
  const beats: [number, number][] = [[25, 1], [525, 2], [1025, 3]];
  expect([0, 25, 26, 1025, 2000].map((ms) => beatFrom(beats, ms))).toEqual([0, 0, 1, 2, 3]);
});
