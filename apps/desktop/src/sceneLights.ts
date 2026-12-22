import type { Project, Scene } from "./types";

type Known = { groups: Pick<Project["groups"][number], "id" | "name" | "fixtures">[]; fixtures: { id: number }[] };

/** Every light that at least one step of the scene does something with. */
export function sceneLights(scene: Pick<Scene, "steps">, { groups }: Pick<Known, "groups">): Set<number> {
  const lights = new Set<number>();
  for (const { look } of scene.steps) {
    for (const id of Object.keys(look.values)) lights.add(Number(id));
    for (const { fixtures } of look.presets) fixtures.forEach((id) => lights.add(id));
    for (const effect of look.effects) {
      effect.fixtures.forEach((id) => lights.add(id));
      for (const group of groups) if (effect.groups.includes(group.id)) group.fixtures.forEach((id) => lights.add(id));
    }
  }
  return lights;
}

/** Names lights by their groups where that is short and says it all, such as "Heads, PARs", and counts them otherwise. */
export function lightsText(lights: Set<number>, { groups, fixtures }: Known): string {
  const count = lights.size === 1 ? "1 light" : `${lights.size} lights`;
  if (lights.size > 1 && lights.size === fixtures.length) return "All lights";
  const left = new Set(lights), names: string[] = [];
  const inside = groups.filter((g) => g.fixtures.length && g.fixtures.every((id) => lights.has(id)));
  for (const group of inside.sort((a, b) => b.fixtures.length - a.fixtures.length)) {
    if (!group.fixtures.some((id) => left.has(id))) continue;
    group.fixtures.forEach((id) => left.delete(id));
    names.push(group.name);
  }
  return names.length && names.length < 3 && !left.size ? names.join(", ") : lights.size ? count : "No lights";
}
