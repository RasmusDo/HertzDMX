import { expect, test } from "vitest";
import { folderHues } from "./folderHues";

const names = ["Songs", "Looks", "Colors", "Positions", "Intro", "Outro", "Heads", "Bars"];
const scenes = names.map((folder) => ({ folder }));

test("folders keep their color when they are moved", () => {
  const hues = folderHues(scenes);
  expect([...folderHues([...scenes].reverse())].sort()).toEqual([...hues].sort());
});

test("folders have different colors while there are enough", () => {
  const hues = folderHues(scenes);
  expect(new Set(names.map((name) => hues.get(name))).size).toBe(8);
  expect(folderHues([...scenes, { folder: "One more" }]).get("One more")).toBeDefined();
});
