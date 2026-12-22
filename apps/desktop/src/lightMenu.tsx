import type { ContextItem } from "./ContextMenu";
import { StageSize } from "./StageSize";
import { select, send, useApp } from "./store";
import { isStageWindow } from "./windows";
import { showPanel } from "./workspace";

/** What a right-click on a light offers. Picks the light first, unless it is one of several selected ones. */
export function lightMenu(id: number): ContextItem[] {
  const state = useApp.getState();
  const ids = state.selection.includes(id) ? state.selection : [id];
  if (ids !== state.selection) select(ids);
  const show = state.show!;
  const lights = show.project.fixtures.filter((f) => ids.includes(f.id));
  const same = show.project.fixtures.filter((f) => lights.some((l) => l.profileId === f.profileId));
  const lit = ids.every((i) => show.highlight.includes(i));
  const shared: ContextItem[] = [
    { label: lit ? "Stop highlight" : "Highlight", run: () => send({ type: "setHighlight", fixtures: lit ? [] : ids }) },
    { label: "Select all of this type", disabled: same.length === lights.length, run: () => select(same.map((f) => f.id)) },
    null,
    { node: <StageSize ids={ids} /> },
  ];
  // The other panels are in the main window, and so is deleting.
  if (isStageWindow) return shared;
  return [
    { label: "Name, address and mode", run: () => showPanel("properties") },
    ...shared,
    null,
    { label: ids.length > 1 ? `Delete ${ids.length} lights` : "Delete", shortcut: "Del", danger: true, run: () => send({ type: "unpatch", fixtures: ids }) },
  ];
}
