import { type Block, type Inline, parse } from "./markdown";

/**
 * Every page is a file in `pages`, so that a change to a feature can correct its page too. What stands on the screen
 * is written in **bold**, exactly as it stands there. The tests check that it is still in the app, and that links lead somewhere.
 */
const sources = import.meta.glob<string>("./pages/*.md", { query: "?raw", import: "default", eager: true });

export const SECTIONS: [name: string, pages: string[]][] = [
  ["Start here", ["first-show", "window"]],
  ["Setup", ["lights", "addresses", "stage", "output"]],
  ["Build a show", ["functions", "presets", "scenes", "effects", "masters", "autoscript", "timeline", "agents"]],
  ["Run a show", ["touch", "microphone", "mapping", "dj", "lasers"]],
  ["More", ["projects", "shortcuts", "problems", "untested"]],
];

export interface Page { id: string; title: string; blocks: Block[]; text: string }

const plain = (content: Inline[]) => content.map((part) => part.text).join("");
const textOf = (block: Block) => ("items" in block ? block.items.map(plain).join(" ") : plain(block.content));

export const PAGES: Page[] = Object.entries(sources).map(([path, source]) => {
  const { title, blocks } = parse(source);
  return { id: path.replace(/^.*\/|\.md$/g, ""), title, blocks, text: blocks.map(textOf).join(" ") };
});
export const pageOf = (id: string | null) => PAGES.find((page) => page.id === id);

export interface Found { page: Page; excerpt: string }

const AROUND = 45;

/** Pages with every word, those with a word in their title first. */
export function search(query: string, pages = SECTIONS.flatMap(([, ids]) => ids.flatMap((id) => pageOf(id) ?? []))): Found[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const inTitle = ({ title }: Page) => words.some((word) => title.toLowerCase().includes(word));
  return pages
    .filter(({ title, text }) => words.every((word) => `${title} ${text}`.toLowerCase().includes(word)))
    .sort((a, b) => Number(inTitle(b)) - Number(inTitle(a)))
    .map((page) => ({ page, excerpt: excerptOf(page.text, words) }));
}

/** The words around the first match, or the start of the page. */
function excerptOf(text: string, words: string[]): string {
  const lower = text.toLowerCase();
  const at = Math.max(0, Math.min(...words.map((word) => lower.indexOf(word)).filter((i) => i >= 0), text.length));
  const middle = at === text.length ? 0 : at;
  const from = middle < AROUND ? 0 : text.indexOf(" ", middle - AROUND) + 1;
  const end = text.indexOf(" ", middle + AROUND);
  return `${from ? "… " : ""}${text.slice(from, end < 0 ? undefined : end)}${end < 0 ? "" : " …"}`;
}
