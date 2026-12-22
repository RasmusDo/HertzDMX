import type { MouseEvent } from "react";
import { select, useApp } from "./store";

const pad = (n: number) => String(n).padStart(3, "0");

export function PatchList() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  if (!show?.project.fixtures.length) return <p className="panel hint">No lights yet. Add one in the Add fixtures tab.</p>;
  const { fixtures, profiles } = show.project;

  const pick = (event: MouseEvent, id: number) => {
    const last = selection.at(-1);
    if (event.shiftKey && last !== undefined) {
      const from = fixtures.findIndex((f) => f.id === last);
      const to = fixtures.findIndex((f) => f.id === id);
      const range = fixtures.slice(Math.min(from, to), Math.max(from, to) + 1).map((f) => f.id);
      if (from > to) range.reverse();
      select([...new Set([...selection, ...range])]);
    } else if (event.ctrlKey || event.metaKey) {
      select(selection.includes(id) ? selection.filter((i) => i !== id) : [...selection, id]);
    } else {
      select([id]);
    }
  };

  return (
    <table className="patch-list">
      <thead><tr><th>ID</th><th>Name</th><th>Address</th><th>Mode</th></tr></thead>
      <tbody>
        {fixtures.map((f) => {
          const mode = profiles.find((p) => p.id === f.profileId)?.modes[f.mode];
          const channels = mode?.channels.length ?? 1;
          const conflict = show.conflicts.includes(f.id);
          return (
            <tr key={f.id} className={selection.includes(f.id) ? "selected" : ""} onClick={(e) => pick(e, f.id)}>
              <td>{f.id}</td>
              <td><button aria-pressed={selection.includes(f.id)}>{f.name}</button></td>
              <td className={conflict ? "conflict" : ""} title={conflict ? "Shares channels with another fixture" : undefined}>
                {f.universe}.{pad(f.address)}{channels > 1 && ` to ${pad(f.address + channels - 1)}`}
              </td>
              <td>{mode?.name}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
