import { emit, listen } from "@tauri-apps/api/event";
import { create } from "zustand";

/** The first one is what Hertz starts with. Red and amber are left out, because they mean trouble and warnings. */
export const ACCENTS = [
  ["Green", "#3ddc84"], ["Teal", "#2fd4c6"], ["Blue", "#6aa8ff"], ["Violet", "#a78bfa"], ["Pink", "#f47bb8"], ["Orange", "#ff9a57"], ["White", "#dfe4e6"],
] as const;
const DEFAULT = ACCENTS[0][1];

const HEX = /^#[0-9a-f]{6}$/i;
const partsOf = (hex: string) => [1, 3, 5].map((at) => Number.parseInt(hex.slice(at, at + 2), 16));

/** How light a color looks, from 0 to 1, as WCAG measures contrast. */
export function luminance(hex: string): number {
  const [r, g, b] = partsOf(hex).map((part) => (part <= 10 ? part / 255 / 12.92 : ((part / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** At least 5 times as light as a panel, so that it stands out there and dark text can be read on it. */
const LIGHT_ENOUGH = 0.26;

/** Mixes in white until a dark color can be seen on the dark panels. */
export function readable(hex: string): string {
  let shown = hex;
  for (let white = 0.05; luminance(shown) < LIGHT_ENOUGH; white += 0.05) {
    shown = `#${partsOf(hex).map((part) => Math.round(part + (255 - part) * white).toString(16).padStart(2, "0")).join("")}`;
  }
  return shown;
}

/** The accent belongs to this computer, so it stays out of the project file. */
const STORED = "hertz.accent";
const stored = localStorage.getItem(STORED);

/** The color the user chose. What is shown can be lighter, see `shownAccent`. */
export const useAccent = create<{ accent: string }>(() => ({ accent: stored && HEX.test(stored) ? stored : DEFAULT }));

/** For drawings, which cannot use the color from the style sheet. */
export const shownAccent = () => readable(useAccent.getState().accent);

export function setAccent(accent: string) {
  if (!HEX.test(accent)) return;
  localStorage.setItem(STORED, accent);
  useAccent.setState({ accent });
  // The stage view may be open in its own window.
  void emit("accent", accent);
}

export function startAccent() {
  const show = () => document.documentElement.style.setProperty("--accent", shownAccent());
  show();
  useAccent.subscribe(show);
  void listen<string>("accent", ({ payload }) => {
    if (HEX.test(payload) && payload !== useAccent.getState().accent) useAccent.setState({ accent: payload });
  });
}
