import type { Fixture } from "../types";
import { clock } from "../timeline";
import type { Part, Plan } from "./types";

const REASONS: Record<Plan["leftOut"][number]["reason"], string> = {
  cannotDim: "cannot be dimmed", laser: "lasers", fog: "smoke and haze", notALight: "not lights",
};

export const count = (number: number, one: string, more = `${one}s`) => `${number} ${number === 1 ? one : more}`;

function list(parts: string[]): string {
  return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}` : parts[0] ?? "";
}

/** What one press of the button adds, such as "24 scenes, 6 groups and 9 presets". */
export function summary(plan: Plan): string {
  const parts: [number, string][] = [[plan.scenes.length, "scene"], [plan.groups, "group"], [plan.presets, "preset"], [plan.palettes, "palette"]];
  return list(parts.filter(([number]) => number).map(([number, name]) => count(number, name)));
}

/** Which lights are not used and why, or nothing when all are. */
export function leftOut(plan: Plan, fixtures: Fixture[]): string {
  const reasons = [...new Set(plan.leftOut.map((l) => l.reason))];
  const parts = reasons.map((reason) => {
    const names = plan.leftOut.filter((l) => l.reason === reason).map((l) => fixtures.find((f) => f.id === l.fixture)?.name ?? "");
    return `${names.length > 3 ? count(names.length, "light") : list(names)} (${REASONS[reason]})`;
  });
  return parts.length ? `Left out: ${list(parts)}.` : "";
}

/** Such as "Part 2, from 0:21 to 0:52, 12 bars". */
export function partName(part: Part, index: number): string {
  const short = (ms: number) => clock(Math.floor(ms / 1000) * 1000).split(".")[0];
  return `Part ${index + 1}, from ${short(part.startMs)} to ${short(part.endMs)}, ${count(part.levels.length, "bar")}`;
}
