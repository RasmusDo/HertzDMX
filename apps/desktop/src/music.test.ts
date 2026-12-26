import { expect, test } from "vitest";
import { leaderOf } from "./music";

test("a DJ leads before the microphone", () => {
  const heard = { musicBpm: 126 };
  expect(leaderOf({ dj: { state: "following" }, live: heard })).toBe("DJ");
  expect(leaderOf({ dj: { state: "searching" }, live: heard })).toBe("Mic");
  expect(leaderOf({ dj: { state: "off" }, live: { musicBpm: null } })).toBeNull();
  expect(leaderOf({ dj: { state: "off" }, live: null })).toBeNull();
});
