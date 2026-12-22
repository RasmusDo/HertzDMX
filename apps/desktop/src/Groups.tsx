import { Plus } from "lucide-react";
import { type MouseEvent, useState } from "react";
import { byFolder } from "./fields";
import { Menu } from "./Menu";
import { select, send, useApp } from "./store";
import type { Group } from "./types";

/** Buttons that select a group of lights, in the order they were picked. */
export function Groups() {
  const groups = useApp((s) => s.show?.project.groups);
  const selection = useApp((s) => s.selection);
  const [name, setName] = useState<string | null>(null);
  const save = () => {
    // "Truss/Left" is the group Left in the folder Truss.
    const [last, ...folder] = (name ?? "").split("/").map((part) => part.trim()).filter(Boolean).reverse();
    if (last) send({ type: "saveGroup", group: { id: 0, name: last, folder: folder.reverse().join("/"), fixtures: selection } });
    setName(null);
  };
  const use = (event: MouseEvent, group: Group) =>
    event.altKey ? send({ type: "deleteGroup", group: group.id }) : select(group.fixtures);
  return (
    <>
      {byFolder(groups ?? [], (g) => g.folder).map(([folder, inside]) => (folder ? (
        <Menu key={folder} up label={folder} title="Alt-click in the list removes a group" items={inside.map((g) => ({ label: g.name, run: (e) => use(e, g) }))} />
      ) : inside.map((g) => (
        <button key={g.id} title="Alt-click removes the group" onClick={(e) => use(e, g)}>{g.name}</button>
      ))))}
      {name === null ? (
        <button disabled={!selection.length} title="Saves the selected lights as a group" onClick={() => setName("")}><Plus size={12} /> Group</button>
      ) : (
        <input autoFocus aria-label="Group name" placeholder="Name or folder/name" value={name} onChange={(e) => setName(e.target.value)} onBlur={save}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") setName(null); }} />
      )}
    </>
  );
}
