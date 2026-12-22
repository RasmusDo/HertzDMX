import { autoscriptSelection } from "./autoscript/Autoscript";
import type { ContextItem } from "./ContextMenu";
import { StageSize } from "./StageSize";
import { select, send, useApp } from "./store";
import type { Fixture, Snapshot } from "./types";
import { isStageWindow } from "./windows";
import { showPanel } from "./workspace";
import { fixtureOf, swapZones, tidy, touch, wholeLights, zoneId, zoneOf } from "./zones";

/** The same zones of all lights of the same type and mode, or else whole lights. */
function alike(project: Snapshot["project"], ids: number[]): number[] {
  const { fixtures } = project;
  const same = (fixture: Fixture) => fixtures.filter((f) => f.profileId === fixture.profileId);
  return tidy(project, ids.flatMap((id) => {
    const fixture = fixtureOf(project, id);
    if (!fixture) return [];
    return zoneOf(id) ? same(fixture).filter((f) => f.mode === fixture.mode).map((f) => zoneId(f.id, zoneOf(id))) : same(fixture).map((f) => f.id);
  }).filter((id) => fixtureOf(project, id)));
}

/** What a right-click on a light or zone offers. Picks it first, unless it is one of several selected ones. */
export function lightMenu(id: number): ContextItem[] {
  const state = useApp.getState();
  const ids = touch(state.selection, [id]) ? state.selection : [id];
  if (ids !== state.selection) select(ids);
  const show = state.show!;
  const lights = wholeLights(ids);
  const same = alike(show.project, ids);
  const zoned = ids.some(zoneOf);
  const swapped = swapZones(show.project, ids);
  const lit = ids.every((i) => show.highlight.includes(i));
  const shared: ContextItem[] = [
    { label: lit ? "Stop highlight" : "Highlight", run: () => send({ type: "setHighlight", fixtures: lit ? [] : ids }) },
    { label: "Select all of this type", disabled: same.length === ids.length, run: () => select(same) },
    ...(zoned || swapped.length > ids.length ? [{ label: zoned ? "Select the whole light" : "Select its zones", run: () => select(swapped) }] : []),
    null,
    { node: <StageSize ids={lights} /> },
  ];
  // The other panels are in the main window, and so is deleting.
  if (isStageWindow) return shared;
  return [
    { label: "Name, address and mode", run: () => showPanel("properties") },
    { label: zoned ? (ids.length > 1 ? "Autoscript for these zones" : "Autoscript for this zone") : lights.length > 1 ? "Autoscript for these lights" : "Autoscript for this light", run: autoscriptSelection },
    ...shared,
    null,
    { label: lights.length > 1 ? `Delete ${lights.length} lights` : zoned ? "Delete the whole light" : "Delete", shortcut: zoned ? undefined : "Del", danger: true, run: () => send({ type: "unpatch", fixtures: lights }) },
  ];
}
