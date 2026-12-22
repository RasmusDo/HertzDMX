import { Menu } from "../Menu";
import { pick } from "../arrange";
import { select, useApp } from "../store";
import type { Effect, Fixture } from "../types";
import type { Change } from "./draft";

/** Which lights an effect moves, and in which order. The numbers are the same as on its graph. */
export function Lights({ effect, lights, onChange }: { effect: Effect; lights: number[]; onChange: Change }) {
  const project = useApp((s) => s.show?.project);
  const selection = useApp((s) => s.selection);
  if (!project) return null;
  const { fixtures: own, groups } = effect;
  const toggle = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((other) => other !== item) : [...list, item]);
  const fromGroup = (id: number) => !own.includes(id) && lights.includes(id);
  const sort = (by: (a: Fixture, b: Fixture) => number) =>
    onChange({ fixtures: project.fixtures.filter((f) => own.includes(f.id)).sort(by).map((f) => f.id) });
  const order = [...lights, ...project.fixtures.map((f) => f.id).filter((id) => !lights.includes(id))];
  return (
    <div className="lights">
      <div className="bar">
        <button disabled={!selection.length} title="Replaces the lights of this effect" onClick={() => onChange({ fixtures: selection, groups: [] })}>Use the {selection.length} selected</button>
        <button disabled={!lights.length} onClick={() => select(lights)}>Select these on stage</button>
        <Menu label="Change order" disabled={own.length < 2} items={[
          { label: "Left to right", run: () => sort((a, b) => a.x - b.x || a.y - b.y) },
          { label: "Top to bottom", run: () => sort((a, b) => a.y - b.y || a.x - b.x) },
          { label: "Reverse", run: () => onChange({ fixtures: pick(own, [], "reverse") }) },
          { label: "Shuffle", run: () => onChange({ fixtures: pick(own, [], "shuffle") }) },
        ]} />
      </div>
      {project.groups.length > 0 && (
        <div className="chips" role="group" aria-label="Groups">
          {project.groups.map((g) => (
            <button key={g.id} aria-pressed={groups.includes(g.id)} title="Lights added to this group later join the effect" onClick={() => onChange({ groups: toggle(groups, g.id) })}>{g.name}</button>
          ))}
        </div>
      )}
      <div className="chips" role="group" aria-label="Lights">
        {order.map((id) => {
          const at = lights.indexOf(id);
          return (
            <button key={id} aria-pressed={at >= 0} disabled={fromGroup(id)} title={fromGroup(id) ? "Part of a group in this effect" : undefined} onClick={() => onChange({ fixtures: toggle(own, id) })}>
              {at >= 0 && <b>{at + 1}</b>}{project.fixtures.find((f) => f.id === id)?.name}
            </button>
          );
        })}
      </div>
    </div>
  );
}
