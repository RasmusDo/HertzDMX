import { controlsOf } from "./attributes";
import type { Fixture, Mode, Snapshot } from "./types";

// The drawing side of crates/hertz-model/src/zone.rs. A zone is part of one light, such as a segment of
// a bar. Its ID has the number of the light in the low 16 bits and its own number, from 1, above them.

type Project = Pick<Snapshot["project"], "fixtures" | "profiles">;

/** What is in no zone. The engine keeps values under this number, but nobody can select it. */
const REST = 0xffff;

export const zoneId = (light: number, zone: number) => ((zone << 16) | light) >>> 0;
/** The light that a zone is part of. A light stays itself. */
export const lightOf = (id: number) => id & 0xffff;
/** From 1, or 0 for a whole light. */
export const zoneOf = (id: number) => id >>> 16;

/** Each light once, for everything that only a whole light can do. */
export const wholeLights = (ids: number[]) => [...new Set(ids.map(lightOf))];

/** True if these have the light or zone, or the whole light that it is part of. */
export const covers = (ids: number[], id: number) => ids.includes(id) || ids.includes(lightOf(id));
/** True if both have something in common. */
export const touch = (a: number[], b: number[]) => a.some((id) => covers(b, id)) || b.some((id) => covers(a, id));

/** Without repeats, and without zones of lights that are there as a whole. */
export function without(ids: number[]): number[] {
  const all = new Set(ids);
  return [...all].filter((id) => !zoneOf(id) || !all.has(lightOf(id)));
}

/** From the middle of a light at its normal size, where 1 is the distance between two lights. Sizes are halves. */
export interface Box { x: number; y: number; width: number; height: number }
/** `lit` is false for a zone that gives no light of its own, such as a part that only turns. */
export interface Layout { width: number; height: number; zones: (Box & { label: string; lit: boolean })[] }

const layouts = new WeakMap<Mode, Layout>();

/** Where the zones of a light are, and the body around them. */
export function layoutOf(mode: Mode | undefined): Layout | undefined {
  const { pixels = [] } = mode ?? {};
  if (!mode || pixels.length < 2) return undefined;
  const known = layouts.get(mode);
  if (known) return known;
  const reach = (side: (pixel: (typeof pixels)[number]) => [middle: number, size: number]) => {
    const ends = pixels.map(side);
    return [Math.min(...ends.map(([at, size]) => at - size / 2)), Math.max(...ends.map(([at, size]) => at + size / 2))] as const;
  };
  const [left, right] = reach((p) => [p.x, p.width ?? 1]);
  const [top, bottom] = reach((p) => [p.y, p.height ?? 1]);
  const [across, down] = [right - left, bottom - top];
  // A bar is wide, and a square is no larger than a round light.
  const ratio = Math.min(across, down) / Math.max(across, down);
  const long = 0.45 - 0.13 * ratio;
  const short = Math.max(0.13, long * ratio);
  const [width, height] = across >= down ? [long, short] : [short, long];
  const zones = pixels.map((p, i) => ({
    label: p.label, lit: controlsOf(mode, i + 1).some((c) => c.attribute === "dimmer"),
    x: ((p.x - (left + right) / 2) * 2 * width) / across, y: ((p.y - (top + bottom) / 2) * 2 * height) / down,
    width: ((p.width ?? 1) * width) / across, height: ((p.height ?? 1) * height) / down,
  }));
  const layout = { width, height, zones };
  layouts.set(mode, layout);
  return layout;
}

export const modeOf = ({ profiles }: Pick<Project, "profiles">, fixture: Pick<Fixture, "profileId" | "mode"> | undefined) =>
  profiles.find((p) => p.id === fixture?.profileId)?.modes[fixture?.mode ?? 0];

/** The IDs of all zones of a light. A laser has none, because its limits are for all of it. */
export function zonesOf(project: Pick<Project, "profiles">, fixture: Fixture | undefined): number[] {
  const layout = fixture && !fixture.limits ? layoutOf(modeOf(project, fixture)) : undefined;
  return layout?.zones.map((_, i) => zoneId(fixture!.id, i + 1)) ?? [];
}

/** The light with this ID, or the light that this zone is part of. Nothing for a zone that the light does not have now. */
export function fixtureOf(project: Project, id: number): Fixture | undefined {
  const fixture = project.fixtures.find((f) => f.id === lightOf(id));
  return zoneOf(id) && !zonesOf(project, fixture).includes(id) ? undefined : fixture;
}

export interface Place { id: number; x: number; y: number }

/** Where a light or zone is on the stage. */
export function placeOf(project: Project, id: number): Place | undefined {
  const fixture = fixtureOf(project, id);
  if (!fixture) return undefined;
  const { x, y, size } = fixture;
  const zone = zoneOf(id) ? layoutOf(modeOf(project, fixture))!.zones[zoneOf(id) - 1]! : { x: 0, y: 0 };
  return { id, x: x + zone.x * size, y: y + zone.y * size };
}

/** The places of the lights and zones that are there, in their order. */
export const placesOf = (project: Project, ids: number[]) => ids.flatMap((id) => placeOf(project, id) ?? []);

/** Everything that can be set on a light or zone. */
export function controlsAt(project: Project, id: number) {
  const mode = modeOf(project, fixtureOf(project, id));
  return mode ? controlsOf(mode, zoneOf(id)) : [];
}

export function nameOfLight(project: Project, id: number): string {
  const fixture = fixtureOf(project, id);
  if (!fixture) return "a removed light";
  const zone = zoneOf(id);
  return zone ? `${fixture.name}, ${layoutOf(modeOf(project, fixture))!.zones[zone - 1]!.label || `zone ${zone}`}` : fixture.name;
}

const count = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** As in "4 lights", "6 zones of 2 lights" or "1 light and 6 zones". */
export function countLights(ids: number[]): string {
  const zones = ids.filter(zoneOf);
  const lights = count(ids.length - zones.length, "light");
  if (!zones.length) return lights;
  if (zones.length < ids.length) return `${lights} and ${count(zones.length, "zone")}`;
  const parts = wholeLights(zones).length;
  return parts > 1 ? `${count(zones.length, "zone")} of ${count(parts, "light")}` : count(zones.length, "zone");
}

/** The lights and zones that these IDs stand for, in the order of the lights. A light with all of its zones is a whole light. */
export function tidy(project: Project, ids: Iterable<number>): number[] {
  const found = new Map<number, Set<number>>();
  for (const id of ids) found.set(lightOf(id), (found.get(lightOf(id)) ?? new Set()).add(id));
  return project.fixtures.flatMap((fixture) => {
    const own = found.get(fixture.id);
    if (!own) return [];
    const zones = zonesOf(project, fixture);
    const some = zones.filter((id) => own.has(id));
    if (own.has(fixture.id) || (some.length > 0 && some.length === zones.length)) return [fixture.id];
    return some.length || !own.has(zoneId(fixture.id, REST)) ? some : [fixture.id];
  });
}

/** All zones of these lights one by one, or back to whole lights if there are zones already. */
export function swapZones(project: Project, ids: number[]): number[] {
  if (ids.some(zoneOf)) return wholeLights(ids);
  return ids.flatMap((id) => {
    const zones = zonesOf(project, fixtureOf(project, id));
    return zones.length ? zones : [id];
  });
}
