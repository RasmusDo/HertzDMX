import { useEffect, useLayoutEffect, useRef } from "react";
import { select, useApp } from "../store";
import type { Snapshot } from "../types";
import { fixtureOf, lightOf, layoutOf, modeOf, wholeLights, zoneId, zoneOf, zonesOf } from "../zones";
import type { Track } from "./blocks";
import { apart, setLights } from "./bench";
import { ZonePicture } from "./pictures";
import { hasSet, nameTrack, pickZones, setOf, ZONE_SETS } from "./zoneSets";

/** Chooses which zones of its lights a track uses, on a picture of the light. */
export function ZonePicker({ project, track, lights, at, onClose }: { project: Snapshot["project"]; /** Undefined for lights that nothing was added to yet. */ track?: Track; lights: number[]; at: { x: number; y: number }; onClose: () => void }) {
  const root = useRef<HTMLDivElement>(null);
  const whole = wholeLights(lights);
  const zoned = whole.filter((id) => zonesOf(project, fixtureOf(project, id)).length);
  const first = zoned[0];
  const live = useApp((s) => s.live?.fixtures.find((f) => f.id === first));
  useLayoutEffect(() => {
    const element = root.current!;
    element.style.left = `${Math.max(6, Math.min(at.x, window.innerWidth - element.offsetWidth - 6))}px`;
    element.style.top = `${Math.max(6, Math.min(at.y, window.innerHeight - element.offsetHeight - 6))}px`;
  }, [at]);
  useEffect(() => {
    root.current?.querySelector("button")?.focus();
    const outside = (event: Event) => { if (!root.current?.contains(event.target as Node)) onClose(); };
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  }, []);
  if (first === undefined) return null;
  const choose = (ids: number[]) => (track ? setLights(track, ids) : select(ids));
  const count = (id: number) => zonesOf(project, fixtureOf(project, id)).length;
  // One picture can only stand for lights with the same zones.
  const alike = zoned.every((id) => modeOf(project, fixtureOf(project, id)) === modeOf(project, fixtureOf(project, first))) && zoned.length === whole.length;
  const own = lights.includes(first) ? Array.from({ length: count(first) }, (_, i) => i + 1) : lights.filter((id) => lightOf(id) === first).map(zoneOf);
  const use = (numbers: number[]) => { if (numbers.length) choose(numbers.length === count(first) ? whole : whole.flatMap((id) => numbers.map((n) => zoneId(id, n)))); };
  const rest = whole.flatMap((id) => (lights.includes(id) ? [] : zonesOf(project, fixtureOf(project, id)).filter((zone) => !lights.includes(zone))));
  const layout = layoutOf(modeOf(project, fixtureOf(project, first)))!;
  const width = 300;
  const chosen = setOf(project, lights);
  return (
    <div className="zone-picker" role="dialog" aria-label="Zones" ref={root} onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); onClose(); } }}>
      <h3>Zones of {nameTrack(project, whole)}</h3>
      <ZonePicture project={project} lights={lights.filter((id) => lightOf(id) === first)} width={width} height={Math.min(220, Math.max(60, (width * layout.height) / layout.width))}
        colourOf={(n) => { const zone = live?.zones?.[n - 1]; return zone && zone.intensity > 0.02 ? [0, 1, 2].map((c) => 0.15 + 0.85 * zone.colour[c]! * zone.intensity) as [number, number, number] : null; }}
        onPick={alike ? (n) => use(own.includes(n) ? own.filter((other) => other !== n) : [...own, n].sort((a, b) => a - b)) : undefined} />
      <span className="hint">{alike ? "Press the zones that this track uses." : "These lights have different zones. Choose with the buttons."}</span>
      <div className="bar">
        {ZONE_SETS.filter(([set]) => hasSet(project, whole, set)).map(([set, label]) => <button key={set} aria-pressed={chosen === set} onClick={() => choose(pickZones(project, whole, set))}>{label}</button>)}
      </div>
      {track && <button className="primary" disabled={!rest.length} title="The new track does the same until you change it" onClick={() => { apart(track, lights, rest); onClose(); }}>Add a track for the other zones</button>}
    </div>
  );
}
