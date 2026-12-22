import { type Category, categoryOf } from "./attributes";
import type { Attribute, Effect, Look, Scene, Snapshot } from "./types";

type Project = Pick<Snapshot["project"], "fixtures" | "groups" | "presets">;

const ORDER: Category[] = ["Dimmer", "Color", "Position", "Beam", "Other"];

const attributesOf = ({ kind }: Effect): Attribute[] =>
  kind.type === "colour" ? ["red"] : kind.type === "position" ? ["pan"] : kind.curves.map((c) => c.attribute);

/** Which lights the looks control, and what of them. Presets count with what they hold. `only` leaves out all other functions. */
export function contentsOf(project: Project, looks: Look[], only?: Category[]): { lights: number[]; categories: Category[] } {
  const lights = new Set<number>();
  const categories = new Set<Category>();
  const add = (ids: number[], every: Attribute[]) => {
    const attributes = only ? every.filter((a) => only.includes(categoryOf(a))) : every;
    if (!attributes.length) return;
    ids.forEach((id) => lights.add(id));
    attributes.forEach((a) => categories.add(categoryOf(a)));
  };
  const visit = (look: Look) => {
    for (const [id, values] of Object.entries(look.values)) add([Number(id)], Object.keys(values) as Attribute[]);
    for (const effect of look.effects) {
      add([...effect.fixtures, ...effect.groups.flatMap((id) => project.groups.find((g) => g.id === id)?.fixtures ?? [])], attributesOf(effect));
    }
    for (const { preset, fixtures } of look.presets) {
      const kind = project.presets.find((p) => p.id === preset)?.kind;
      if (kind?.type === "look") visit(kind.look);
      if (kind?.type === "values") for (const id of fixtures) add([id], Object.keys({ ...kind.values, ...kind.own[id] }) as Attribute[]);
    }
  };
  looks.forEach(visit);
  const patched = project.fixtures.map((f) => f.id).filter((id) => lights.has(id));
  return { lights: patched, categories: ORDER.filter((c) => categories.has(c)) };
}

/** Names the groups when they are exactly these lights, as in "Heads and PARs, 12 lights". */
export function nameLights(project: Pick<Project, "groups">, lights: number[]): string {
  const count = `${lights.length} ${lights.length === 1 ? "light" : "lights"}`;
  const left = new Set(lights);
  const named: string[] = [];
  // Large groups first, so that a group of all heads comes before its halves.
  for (const group of project.groups.toSorted((a, b) => b.fixtures.length - a.fixtures.length)) {
    if (!group.fixtures.length || !group.fixtures.every((id) => left.has(id))) continue;
    named.push(group.name);
    group.fixtures.forEach((id) => left.delete(id));
  }
  return named.length && named.length < 4 && !left.size ? `${list(named)}, ${count}` : count;
}

/** Which lights any step of a scene controls, in words. */
export const sceneLights = (project: Project, { steps }: Pick<Scene, "steps">) => nameLights(project, contentsOf(project, steps.map((s) => s.look)).lights);

export const list = (words: string[]) => (words.length > 1 ? `${words.slice(0, -1).join(", ")} and ${words.at(-1)}` : words.join(""));
