import { Plus } from "lucide-react";
import { type MouseEvent, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { byFolder } from "./fields";
import { Menu } from "./Menu";
import { select, send, useApp } from "./store";
import type { Group } from "./types";

/** Buttons that select a group of lights, in the order they were picked. */
export function Groups({ touch = false }: { touch?: boolean }) {
  const groups = useApp((s) => s.show?.project.groups);
  const selection = useApp((s) => s.selection);
  const [name, setName] = useState<string | null>(null);
  /** The group being renamed, or none for a new one. */
  const [renaming, setRenaming] = useState<Group | null>(null);
  const stop = () => {
    setName(null);
    setRenaming(null);
  };
  const save = () => {
    // "Truss/Left" is the group Left in the folder Truss.
    const [last, ...folder] = (name ?? "").split("/").map((part) => part.trim()).filter(Boolean).reverse();
    const { id, fixtures } = renaming ?? { id: 0, fixtures: selection };
    if (last) send({ type: "saveGroup", group: { id, name: last, folder: folder.reverse().join("/"), fixtures } });
    stop();
  };
  const menu = (event: MouseEvent, group: Group) => openContextMenu(event, [
    { label: "Select", run: () => select(group.fixtures) },
    { label: "Add to selection", run: () => select([...new Set([...selection, ...group.fixtures])]) },
    null,
    { label: "Rename", run: () => { setRenaming(group); setName(group.folder ? `${group.folder}/${group.name}` : group.name); } },
    { label: "Replace with selected lights", disabled: !selection.length, run: () => send({ type: "saveGroup", group: { ...group, fixtures: selection } }) },
    { label: "Delete", danger: true, run: () => send({ type: "deleteGroup", group: group.id }) },
  ]);
  return (
    <>
      {byFolder(groups ?? [], (g) => g.folder).map(([folder, inside]) => (folder ? (
        <Menu key={folder} up={touch} label={folder} items={inside.map((g) => ({ label: g.name, run: () => select(g.fixtures), onContextMenu: touch ? undefined : (e) => menu(e, g) }))} />
      ) : inside.map((g) => (
        <button key={g.id} title={touch ? undefined : "Right-click to rename or delete"} onClick={() => select(g.fixtures)} onContextMenu={touch ? undefined : (e) => menu(e, g)}>{g.name}</button>
      ))))}
      {!touch && (name === null ? (
        <button disabled={!selection.length} title="Saves the selected lights as a group" onClick={() => setName("")}><Plus size={12} /> Group</button>
      ) : (
        <input autoFocus aria-label="Group name" placeholder="Name or folder/name" value={name} onChange={(e) => setName(e.target.value)} onBlur={save}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") stop(); }} />
      ))}
    </>
  );
}
