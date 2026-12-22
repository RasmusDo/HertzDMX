import type { Preset, PresetUse, Snapshot, Values } from "./types";

type Programmer = Pick<Snapshot, "programmer" | "programmerPresets"> & { project: { presets: Preset[] } };

/** What the programmer sets on one light, by hand or with presets. */
export function programmed(show: Programmer, fixture: number): Values {
  const fromPresets = (uses: PresetUse[]): Values[] => uses.map(({ preset: id, fixtures }) => {
    const kind = show.project.presets.find((p) => p.id === id)?.kind;
    if (kind?.type === "look") return Object.assign({}, ...fromPresets(kind.look.presets), kind.look.values[fixture]);
    if (kind?.type !== "values" || !fixtures.includes(fixture)) return {};
    return { ...kind.values, ...kind.own[fixture] };
  });
  // Later presets win, and values set by hand win over presets.
  return Object.assign({}, ...fromPresets(show.programmerPresets), show.programmer[fixture]);
}
