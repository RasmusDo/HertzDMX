import { expect, test } from "vitest";
import app from "../App.tsx?raw";
import workspace from "../workspace.tsx?raw";
import { type Inline, inline, parse } from "./markdown";
import { PAGES, search, SECTIONS } from "./topics";

const sources = import.meta.glob<string>(["../**/*.{ts,tsx}", "!./**", "!../**/*.test.ts"], { query: "?raw", import: "default", eager: true });
const code = Object.values(sources).join("\n");
/** As a word of its own, so that "Save" is not found in "SaveScene". */
const inApp = (label: string) => new RegExp(`(?<![A-Za-z])${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![A-Za-z])`).test(code);

const partsOf = (page: (typeof PAGES)[number]): Inline[] => page.blocks.flatMap((block) => ("items" in block ? block.items.flat() : block.content));

test("reads steps, lists, notes and lines that go on", () => {
  const { title, blocks } = parse("# Title\n\nOne\ntwo **Save**.\n\n1. First\n   goes on\n2. Second\n\n> Take\n> care\n\n- `F1`\n\n- Own list");
  expect(title).toBe("Title");
  expect(blocks).toEqual([
    { type: "paragraph", content: [{ type: "text", text: "One two " }, { type: "label", text: "Save" }, { type: "text", text: "." }] },
    { type: "steps", items: [[{ type: "text", text: "First goes on" }], [{ type: "text", text: "Second" }]] },
    { type: "note", content: [{ type: "text", text: "Take care" }] },
    { type: "list", items: [[{ type: "key", text: "F1" }]] },
    { type: "list", items: [[{ type: "text", text: "Own list" }]] },
  ]);
  expect(inline("[Stage](panel:stage)")).toEqual([{ type: "link", text: "Stage", to: "panel:stage" }]);
});

test("every page is in the list of topics once", () => {
  expect(SECTIONS.flatMap(([, ids]) => ids).sort()).toEqual(PAGES.map((page) => page.id).sort());
  for (const page of PAGES) expect(page.title, page.id).not.toBe("");
});

test("links lead somewhere", () => {
  const names = (start: string) => workspace.slice(workspace.indexOf(start), workspace.indexOf("};", workspace.indexOf(start)));
  const known: Record<string, (what: string) => boolean> = {
    help: (what) => PAGES.some((page) => page.id === what),
    panel: (what) => names("export const PANELS").includes(` ${what}: "`),
    tab: (what) => workspace.includes(`["${what}", "`),
    layout: (what) => names("export const LAYOUTS").includes(` ${what}: "`),
    dialog: (what) => new RegExp(`dialogs=\\{\\{.*\\b${what}:`).test(app),
  };
  for (const page of PAGES) {
    for (const part of partsOf(page)) {
      if (part.type !== "link") continue;
      const [where = "", what = ""] = part.to.split(":");
      expect(known[where]?.(what), `${page.id}: ${part.to}`).toBe(true);
    }
  }
});

// Fails when a button gets another name. Correct the page in `pages` then.
test("buttons in bold are in the app", () => {
  const missing = PAGES.flatMap((page) => partsOf(page).flatMap((part) => (part.type === "label" ? part.text.split(" > ") : []))
    .filter((label) => !inApp(label)).map((label) => `${page.id}: ${label}`));
  expect(missing).toEqual([]);
});

test("search finds pages by all words, titles first", () => {
  expect(search("laser")[0]!.page.id).toBe("lasers");
  expect(search("midi knob").map((found) => found.page.id)).toContain("mapping");
  expect(search("midi knob")[0]!.excerpt.toLowerCase()).toMatch(/midi|knob/);
  expect(search("zebra")).toEqual([]);
  expect(search(" ")).toEqual([]);
});
