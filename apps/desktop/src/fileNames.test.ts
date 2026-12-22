import { expect, test } from "vitest";

test("no two files have names that Windows and macOS take for the same one", () => {
  // Imports leave out the ending, so "Stage.tsx" and "stage.ts" get mixed up as well.
  const names = Object.keys(import.meta.glob("./**/*.{ts,tsx}")).map((path) => path.replace(/\.tsx?$/, "").toLowerCase());
  expect(names.filter((name, i) => names.indexOf(name) !== i)).toEqual([]);
});
