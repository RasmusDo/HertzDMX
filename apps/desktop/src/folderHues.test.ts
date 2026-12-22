import { expect, test } from "vitest";
import { folderHues } from "./folderHues";

test("a new folder leaves the colors of the others alone", () => {
  const scenes = [{ id: 1, folder: "Songs" }, { id: 2, folder: "" }, { id: 3, folder: "Looks" }, { id: 4, folder: "Songs" }];
  const before = folderHues(scenes);
  const after = folderHues([{ id: 5, folder: "Colors" }, ...scenes]);
  for (const folder of ["Songs", "Looks", ""]) expect(after.get(folder)).toBe(before.get(folder));
  expect(new Set(after.values()).size).toBe(4);
});
