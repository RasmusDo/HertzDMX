import { Fragment, type MouseEvent, useState } from "react";
import { byFolder, FolderButton, useClosed } from "./fields";
import { openContextMenu } from "./ContextMenu";
import { hueOf } from "./lightColor";
import { lightMenu } from "./lightMenu";
import { select, useApp } from "./store";
import type { Fixture } from "./types";
import { lightOf, wholeLights } from "./zones";

const pad = (n: number) => String(n).padStart(3, "0");
type Column = "ID" | "Name" | "Address" | "Mode";

const compare: Record<Column, (a: Fixture, b: Fixture) => number> = {
  ID: (a, b) => a.id - b.id,
  Name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }),
  Address: (a, b) => a.universe - b.universe || a.address - b.address,
  Mode: (a, b) => a.profileId.localeCompare(b.profileId) || a.mode - b.mode,
};

export function PatchList() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  /** Lights with a selected zone count too. */
  const picked = wholeLights(selection);
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<{ column: Column; down: boolean }>({ column: "ID", down: false });
  const { isClosed, toggle } = useClosed();
  if (!show?.project.fixtures.length) return <p className="panel hint">No lights yet. Add one in the Add fixtures tab.</p>;
  const { profiles } = show.project;
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const folders = byFolder(show.project.fixtures
    .filter((f) => {
      const profile = profiles.find((p) => p.id === f.profileId);
      const text = `${f.id} ${f.name} ${f.folder} ${f.universe}.${pad(f.address)} ${profile?.manufacturer} ${profile?.name}`.toLowerCase();
      return words.every((word) => text.includes(word));
    })
    .sort((a, b) => compare[sort.column](a, b) * (sort.down ? -1 : 1)), (f) => f.folder);
  // As listed, which is the order that a shift-click follows.
  const fixtures = folders.flatMap(([folder, inside]) => (isClosed(folder) ? [] : inside));

  const choose = (event: MouseEvent, id: number) => {
    const last = picked.at(-1);
    const from = fixtures.findIndex((f) => f.id === last);
    if (event.shiftKey && from >= 0) {
      const to = fixtures.findIndex((f) => f.id === id);
      const range = fixtures.slice(Math.min(from, to), Math.max(from, to) + 1).map((f) => f.id);
      if (from > to) range.reverse();
      select([...new Set([...selection, ...range])]);
    } else if (event.ctrlKey || event.metaKey) {
      select(picked.includes(id) ? selection.filter((i) => lightOf(i) !== id) : [...selection, id]);
    } else {
      select([id]);
    }
  };

  return (
    <div className="patch-list">
      <input type="search" aria-label="Search lights" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
      <table>
        <thead>
          <tr>
            {(Object.keys(compare) as Column[]).map((column) => (
              <th key={column} aria-sort={sort.column !== column ? "none" : sort.down ? "descending" : "ascending"}>
                <button onClick={() => setSort({ column, down: sort.column === column && !sort.down })}>
                  {column}{sort.column === column && (sort.down ? " ▾" : " ▴")}
                </button>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {folders.map(([folder, inside]) => (
            <Fragment key={folder}>
              {folder && (
                <tr>
                  <td colSpan={4}>
                    <FolderButton name={folder} count={inside.length} closed={isClosed(folder)} onClick={() => toggle(folder)} />
                    <button className="hint" onClick={() => select(inside.map((f) => f.id))}>Select all</button>
                  </td>
                </tr>
              )}
              {!isClosed(folder) && inside.map((f) => {
                const mode = profiles.find((p) => p.id === f.profileId)?.modes[f.mode];
                const channels = mode?.channels.length ?? 1;
                const conflict = show.conflicts.includes(f.id);
                return (
                  <tr key={f.id} className={picked.includes(f.id) ? "selected" : ""} onClick={(e) => choose(e, f.id)}
                    onContextMenu={(e) => openContextMenu(e, lightMenu(f.id))}>
                    <td>{f.id}</td>
                    <td><button aria-pressed={picked.includes(f.id)}><i className="light-color" style={{ "--hue": hueOf(f.id) } as React.CSSProperties} />{f.name}</button></td>
                    <td className={conflict ? "conflict" : ""} title={conflict ? "Shares channels with another fixture" : undefined}>
                      {f.universe}.{pad(f.address)}{channels > 1 && ` to ${pad(f.address + channels - 1)}`}
                    </td>
                    <td>{mode?.name}</td>
                  </tr>
                );
              })}
            </Fragment>
          ))}
        </tbody>
      </table>
      {!folders.length && <p className="panel hint">No light matches.</p>}
    </div>
  );
}
