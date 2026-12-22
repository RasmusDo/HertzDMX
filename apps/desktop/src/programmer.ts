import { type Control, controlsOf } from "./attributes";
import type { Preset, PresetUse, Snapshot, Values } from "./types";
import { controlsAt, fixtureOf, lightOf, modeOf, zoneOf, zonesOf } from "./zones";

type Programmer = Pick<Snapshot, "programmer" | "programmerPresets"> & { project: { presets: Preset[] } };

/** What the programmer sets on one light or zone, by hand or with presets. A zone has what its light has, until it gets something of its own. */
export function programmed(show: Programmer, id: number): Values {
  const ids = [...new Set([lightOf(id), id])];
  const fromPresets = (uses: PresetUse[]): Values[] => uses.map(({ preset, fixtures }) => {
    const kind = show.project.presets.find((p) => p.id === preset)?.kind;
    if (kind?.type === "look") return Object.assign({}, ...fromPresets(kind.look.presets), ...ids.map((i) => kind.look.values[i]));
    if (kind?.type !== "values" || !ids.some((i) => fixtures.includes(i))) return {};
    return Object.assign({}, kind.values, ...ids.map((i) => kind.own[i]));
  });
  // Later presets win, and values set by hand win over presets.
  return Object.assign({}, ...fromPresets(show.programmerPresets), ...ids.map((i) => show.programmer[i]));
}

/** Where a function of a light or zone stands. */
export interface Level {
  control: Control;
  value: number;
  /** The zones of the light have different values. The value is that of the first one. */
  mixed: boolean;
  /** The programmer sets it. */
  touched: boolean;
}

/** Everything that can be set on a light or zone, with its value now. */
export function levelsAt(show: Programmer & Pick<Snapshot, "project">, id: number): Level[] {
  const { project } = show;
  const own = programmed(show, id);
  const mode = modeOf(project, fixtureOf(project, id));
  const zones = !mode || zoneOf(id) ? [] : zonesOf(project, fixtureOf(project, id))
    .map((zone) => ({ controls: controlsOf(mode, zoneOf(zone)), values: programmed(show, zone) }));
  return controlsAt(project, id).map((control) => {
    const { attribute } = control;
    const inside = zones.flatMap(({ controls, values }) => {
      const found = controls.find((c) => c.attribute === attribute);
      return found ? [{ set: values[attribute], value: values[attribute] ?? found.default }] : [];
    });
    if (inside.every(({ set }) => set === own[attribute])) return { control, value: own[attribute] ?? control.default, mixed: false, touched: attribute in own };
    const { value } = inside[0]!;
    return { control, value, mixed: inside.some((zone) => zone.value !== value), touched: true };
  });
}
