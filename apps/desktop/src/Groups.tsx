import { Plus } from "lucide-react";
import { useState } from "react";
import { select, send, useApp } from "./store";

/** Buttons that select a group of lights, in the order they were picked. */
export function Groups() {
  const groups = useApp((s) => s.show?.project.groups);
  const selection = useApp((s) => s.selection);
  const [name, setName] = useState<string | null>(null);
  const save = () => {
    if (name?.trim()) send({ type: "saveGroup", group: { id: 0, name: name.trim(), fixtures: selection } });
    setName(null);
  };
  return (
    <>
      {groups?.map((g) => (
        <button key={g.id} title="Alt-click removes the group"
          onClick={(e) => (e.altKey ? send({ type: "deleteGroup", group: g.id }) : select(g.fixtures))}>{g.name}</button>
      ))}
      {name === null ? (
        <button disabled={!selection.length} title="Saves the selected lights as a group" onClick={() => setName("")}><Plus size={12} /> Group</button>
      ) : (
        <input autoFocus aria-label="Group name" placeholder="Group name" value={name} onChange={(e) => setName(e.target.value)} onBlur={save}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") setName(null); }} />
      )}
    </>
  );
}
