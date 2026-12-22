import { expect, test, vi } from "vitest";

vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {} });
const { ACCENTS, luminance, readable } = await import("./accent");

const contrast = (a: string, b: string) => {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (light + 0.05) / (dark + 0.05);
};
/** --panel and --on-accent in styles.css. */
const [PANEL, ON_ACCENT] = ["#191b1d", "#06130c"];

test("ready-made accents are shown as they are", () => {
  for (const [, color] of ACCENTS) expect(readable(color)).toBe(color);
});

test("every accent can be seen on a panel and has readable text on it", () => {
  for (const color of [...ACCENTS.map(([, c]) => c), "#000000", "#0000ff", "#7a0000", "#103010", "#ffffff"]) {
    expect(contrast(readable(color), PANEL)).toBeGreaterThan(4.5);
    expect(contrast(readable(color), ON_ACCENT)).toBeGreaterThan(4.5);
  }
});

test("a dark color keeps its hue when it is lightened", () => {
  const [r, g, b] = [1, 3, 5].map((at) => Number.parseInt(readable("#0000ff").slice(at, at + 2), 16)) as [number, number, number];
  expect(r).toBe(g);
  expect(b).toBe(255);
});
