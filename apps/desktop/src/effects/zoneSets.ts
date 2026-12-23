import { controlsOf, gives } from "../attributes";
import type { Fixture, Snapshot } from "../types";
import { countLights, fixtureOf, layoutOf, lightOf, modeOf, nameOfLight, wholeLights, zoneOf, zonesOf } from "../zones";

type Project = Pick<Snapshot["project"], "fixtures" | "groups" | "profiles">;

export type ZoneSet = "all" | "outer" | "inner" | "odd" | "even" | "bar" | "segments";
export const ZONE_SETS: [ZoneSet, string, string][] = [
  ["all", "All", "all zones"], ["outer", "Outer", "outer zones"], ["inner", "Inner", "inner zones"], ["odd", "Every 2nd", "every 2nd zone"], ["even", "The others", "the zones between"],
  ["bar", "Strobe bar", "strobe bar"], ["segments", "Color segments", "color segments"],
];

const WHITES = ["white", "warmWhite", "coldWhite"];
/** A zone this far from the middle is an outer one. In a bar that is half of them. */
const RIM = 0.75;
const HALF = 0.5;

/** The numbers of the zones in a set, from 1. Empty when the light has no such zones, or when they would be all of them. */
export function zonesIn(project: Project, fixture: Fixture | undefined, set: ZoneSet): number[] {
  const mode = modeOf(project, fixture);
  const zones = zonesOf(project, fixture).length ? layoutOf(mode)?.zones ?? [] : [];
  const all = zones.map((_, i) => i + 1);
  if (!mode || set === "all") return all;
  const white = all.filter((n) => { const own = controlsOf(mode, n).filter((c) => gives(c.attribute)); return own.length > 0 && own.every((c) => WHITES.includes(c.attribute)); });
  const barred = white.length > 0 && white.length < all.length;
  if (set === "bar") return barred ? white : [];
  const others = barred ? all.filter((n) => !white.includes(n)) : all;
  if (set === "segments") return barred ? others : [];
  const [across, down] = (["x", "y"] as const).map((side) => Math.max(...others.map((n) => Math.abs(zones[n - 1]![side])), 1e-6)) as [number, number];
  const round = Math.max(...others.map((n) => Math.hypot(zones[n - 1]!.x, zones[n - 1]!.y)));
  const row = Math.min(across, down) < Math.max(across, down) * 0.1;
  const rim = (n: number) => { const { x, y } = zones[n - 1]!; return row ? Math.hypot(x, y) / round > HALF : Math.max(Math.abs(x) / across, Math.abs(y) / down, Math.hypot(x, y) / round) > RIM; };
  const found = others.filter((n, i) => (set === "outer" ? rim(n) : set === "inner" ? !rim(n) : i % 2 === (set === "odd" ? 0 : 1)));
  return found.length < others.length ? found : [];
}

/** These zones of the lights. A light without such zones is left out, and all zones are the whole light. */
export function pickZones(project: Project, lights: number[], set: ZoneSet): number[] {
  const whole = wholeLights(lights);
  if (set === "all") return whole;
  return whole.flatMap((id) => { const fixture = fixtureOf(project, id); const ids = zonesOf(project, fixture); return zonesIn(project, fixture, set).map((n) => ids[n - 1]!); });
}

/** Which set these zones are, or null for any other choice. */
export function setOf(project: Project, lights: number[]): ZoneSet | null {
  if (!lights.some(zoneOf)) return "all";
  const own = [...lights].sort((a, b) => a - b).join();
  return ZONE_SETS.map(([set]) => set).find((set) => set !== "all" && pickZones(project, lights, set).sort((a, b) => a - b).join() === own) ?? null;
}

/** Whether some of these lights have such zones. */
export const hasSet = (project: Project, lights: number[], set: ZoneSet) => pickZones(project, lights, set).length > 0;
export const hasZones = (project: Project, lights: number[]) => lights.some((id) => zonesOf(project, fixtureOf(project, id)).length > 0);

/** A short name for a track, such as "Bars", "Bar 1 to 4" or "Washes, outer zones". */
export function nameTrack(project: Project, lights: number[]): string {
  const whole = wholeLights(lights).filter((id) => fixtureOf(project, id));
  if (!whole.length) return "No lights";
  const zones = lights.some(zoneOf) ? ZONE_SETS.find(([set]) => set === setOf(project, lights))?.[2] ?? `${lights.filter(zoneOf).length} zones` : "";
  const end = zones && `, ${zones}`;
  if (whole.length === 1) return nameOfLight(project, whole[0]!) + end;
  const same = (ids: number[]) => ids.length === whole.length && ids.every((id) => whole.includes(id));
  const group = project.groups.find((g) => same(g.fixtures.map(lightOf)) && !g.fixtures.some(zoneOf));
  if (group) return group.name + end;
  if (whole.length === project.fixtures.length) return `All lights${end}`;
  const names = new Set(whole.map((id) => fixtureOf(project, id)!.name.replace(/\s*\d+$/, "")));
  const [name] = names;
  return (names.size === 1 && name ? `${name}, ${whole.length}` : countLights(whole)) + end;
}
