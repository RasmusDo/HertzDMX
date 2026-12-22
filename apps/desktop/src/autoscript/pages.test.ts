import { expect, test } from "vitest";
import type { TouchPage } from "../types";
import { pagesFor } from "./pages";
import type { Function, Made } from "./types";

const made = (from: number, count: number, folder: string, one: Function | null): Made[] =>
  Array.from({ length: count }, (_, i) => ({ scene: from + i, name: `Look ${i}`, folder, energy: null, function: one }));
const scenesOn = (page: TouchPage) => page.items.flatMap(({ content }) => (content.type === "control" && content.action.type === "scene" ? [content.action.scene] : []));

test("a new page gets a button for every look", () => {
  const [page, ...more] = pagesFor(made(5, 10, "Auto", null), "new", [], [{ id: 1, folder: "" }]);
  expect(more).toEqual([]);
  expect(page).toMatchObject({ id: 0, name: "Autoscript" });
  expect(scenesOn(page!)).toEqual([5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
  expect(pagesFor(made(5, 10, "Auto", null), "none", [], [])).toEqual([]);
});

test("strobes run while they are held, under the name of their lights", () => {
  const looks = [...made(1, 1, "Beams", "movement"), ...made(2, 1, "Beams", "strobe")];
  const [page] = pagesFor(looks, "new", [], []);
  expect(page!.items[0]).toMatchObject({ content: { type: "text" }, label: "Beams" });
  expect(page!.items.slice(1).map(({ content }) => content.type === "control" && content.button)).toEqual(["toggle", "hold"]);
});

test("a full page goes on to new ones", () => {
  const old = pagesFor(made(1, 70, "Auto", null), "new", [], []).map((page) => ({ ...page, id: 3 }));
  const scenes = made(1, 70, "Auto", null).map(({ scene, folder }) => ({ id: scene, folder }));
  const pages = pagesFor(made(101, 100, "Loops", null), 3, old, scenes);
  expect(pages.map(({ id, name }) => [id, name])).toEqual([[3, "Autoscript"], [0, "Autoscript 2"], [0, "Autoscript 3"]]);
  expect(pages[0]!.items.slice(0, 70)).toEqual(old[0]!.items);
  expect(pages.flatMap(scenesOn).filter((scene) => scene > 100)).toEqual(Array.from({ length: 100 }, (_, i) => 101 + i));
});

test("palettes come first, and only once on a page", () => {
  const palettesOn = (page: TouchPage) => page.items.flatMap(({ content }) => (content.type === "control" && content.action.type === "palette" ? [content.action.palette] : []));
  const [page] = pagesFor(made(1, 3, "Auto", null), "new", [], [], [4, 2]);
  expect(palettesOn(page!)).toEqual([0, 4, 2]);
  const [more] = pagesFor(made(4, 3, "Auto 2", null), 7, [{ ...page!, id: 7 }], [], [2, 5]);
  expect(palettesOn(more!)).toEqual([0, 4, 2, 5]);
});
