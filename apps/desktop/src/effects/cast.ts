import type { Attribute, Effect, EffectKind, Snapshot } from "../types";
import { controlsOf, gives } from "../attributes";
import { fixtureOf, layoutOf, lightOf, modeOf, type Place, placeOf, zoneOf, zonesOf } from "../zones";
import { seenPattern, steps } from "./pattern";
import { members } from "./shapes";

type Project = Pick<Snapshot["project"], "fixtures" | "groups" | "profiles">;

/** What takes a step of its own in an effect, and how far apart they are. */
export interface Cast { units: Place[]; closeness: number }

/** Whether an effect does something on a light or zone that has these functions. */
function moves(kind: EffectKind, has: (attribute: Attribute) => boolean, light: boolean): boolean {
  if (kind.type === "colour") return light;
  return kind.type === "curve" ? kind.curves.some((c) => has(c.attribute)) : has("pan") || has("tilt");
}

/** The lights of an effect in its order, or their zones when every zone takes a step. The same as `Project::cast` in hertz-model. */
export function castOf(project: Project, effect: Pick<Effect, "fixtures" | "groups" | "zones" | "kind">): Cast {
  const units = new Map<number, Place>();
  let closeness = 1;
  const add = (id: number) => { if (!units.has(id)) units.set(id, placeOf(project, id)!); };
  for (const id of members(effect, project.groups)) {
    const fixture = fixtureOf(project, id);
    if (!fixture) continue;
    const zones = effect.zones ? zonesOf(project, fixture) : [];
    if (!zones.length) {
      add(fixture.id);
      continue;
    }
    const mode = modeOf(project, fixture)!;
    const sides = layoutOf(mode)!.zones.flatMap((z) => [z.width, z.height]);
    closeness = Math.min(closeness, 2 * Math.min(...sides) * fixture.size);
    if (zoneOf(id)) {
      add(id);
      continue;
    }
    zones.filter((_, i) => {
      const controls = controlsOf(mode, i + 1);
      return moves(effect.kind, (a) => controls.some((c) => c.attribute === a), controls.some((c) => gives(c.attribute)));
    }).forEach(add);
    // Without any zone that the effect can move, the light takes one step as a whole.
    if (![...units.keys()].some((unit) => lightOf(unit) === fixture.id)) add(fixture.id);
  }
  return { units: [...units.values()], closeness };
}

/** When each light or zone of an effect has its turn, as the user sees it. */
export function turnsOf(project: Project, effect: Effect): { units: Place[]; at: number[]; total: number } {
  const { units, closeness } = castOf(project, effect);
  return { units, ...steps(seenPattern(effect), units, closeness) };
}

/** Whether it matters if the zones take steps of their own. */
export const hasZones = (project: Project, effect: Effect) => members(effect, project.groups).some((id) => zonesOf(project, fixtureOf(project, id)).length > 0);
