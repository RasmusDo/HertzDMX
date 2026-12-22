import { useApp } from "./store";
import type { Action } from "./types";
import { countLights } from "./zones";

/** Chooses the lights of a preset or a level. `fixed` when they must be known before it is pressed. */
export function LightsOfAction({ action, fixed, onChange }: { action: Action & { type: "level" | "preset" }; fixed?: boolean; onChange: (action: Action) => void }) {
  const selection = useApp((s) => s.selection);
  const groups = useApp((s) => s.show!.project.groups);
  const kind = useApp((s) => (action.type === "preset" ? s.show!.project.presets.find((p) => p.id === action.preset)?.kind.type : "values"));
  if (kind !== "values") return null;
  const count = action.fixtures.length;
  const value = action.groups.length === 1 && !count ? `group ${action.groups[0]}` : count || action.groups.length ? "own" : "selected";
  return (
    <label>For
      <select value={value} onChange={(e) => {
        const [what, id] = e.target.value.split(" ");
        if (what === "group") onChange({ ...action, fixtures: [], groups: [Number(id)] });
        else if (what === "selected") onChange({ ...action, fixtures: [], groups: [] });
        else if (what === "now") onChange({ ...action, fixtures: selection, groups: [] });
      }}>
        {action.type === "preset" && <option value="selected" disabled={fixed}>{fixed ? "Choose the lights" : "Lights selected when it is pressed"}</option>}
        {value === "own" && <option value="own">{countLights(action.fixtures)}</option>}
        {groups.map((g) => <option key={g.id} value={`group ${g.id}`}>Group {g.name}</option>)}
        <option value="now" disabled={!selection.length}>The {countLights(selection)} selected now</option>
      </select>
    </label>
  );
}
