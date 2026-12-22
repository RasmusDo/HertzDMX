import { Play } from "lucide-react";
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { type ContextItem, openContextMenu } from "./ContextMenu";
import { contentsOf, nameLights } from "./contents";
import { castOf, hasZones, turnsOf } from "./effects/cast";
import { ColourSettings } from "./effects/ColourSettings";
import { useDrafts } from "./effects/draft";
import { Gallery } from "./effects/Gallery";
import { canShow, functionsOf, titleOf, useTempo } from "./effects/parts";
import { seenPattern } from "./effects/pattern";
import { PatternPicker } from "./effects/PatternPicker";
import { CurveSettings, MoreSettings, PathSettings } from "./effects/ShapeSettings";
import { members, textOf } from "./effects/shapes";
import { Track } from "./effects/Track";
import { categoriesOf, FIRST, firstCurve, fresh, lengthOf, scaled, type Slot, slotOf, SLOTS, STARTS, tracksOf, travel } from "./effects/tracks";
import "./effects/effects.css";
import { Menu } from "./Menu";
import { changeStep, isProgrammerEmpty, newGesture, select, send, stepAt, useApp } from "./store";
import type { Effect, EffectKind, LiveFrame, Look, Pattern, Snapshot, StepPlace } from "./types";
import { showPanel } from "./workspace";
import { covers, fixtureOf, lightOf, tidy, touch, zoneOf } from "./zones";

const NONE: Effect[] = [];
/** The timeline is at least this long, and no longer than that. */
const SHORTEST = 8;
const LONGEST = 64;
/** More numbers than this would run into each other. */
const NUMBERS = 16;

export function Effects() {
  const place = useApp((s) => s.editing?.place);
  return <Panel key={place ? `${place.scene}/${place.step}` : "programmer"} step={place} />;
}

/** Says that the effects belong to a step, and leads back to the scene. */
function StepBar({ project, step }: { project: Snapshot["project"]; step: StepPlace }) {
  const covered = useApp((s) => !!s.show && !isProgrammerEmpty(s.show));
  const scene = project.scenes.find((s) => s.id === step.scene);
  if (!scene) return null;
  const at = scene.steps.findIndex((s) => s.id === step.step);
  return (
    <div className="step-bar">
      <b>{scene.name}, {scene.steps[at]?.name || `step ${at + 1}`}</b>
      <span className="hint">{covered ? "The programmer covers the scene. Press Clear to see the step." : "Changes are kept in the step at once."}</span>
      <span className="space" />
      <button title="Starts the scene from this step" onClick={() => send({ type: "go", ...step })}><Play size={12} /> Play</button>
      <button className="primary" title="Back to the programmer and the scene" onClick={() => { useApp.setState({ editing: null, scene: scene.id }); showPanel("scene"); }}>Done</button>
    </div>
  );
}

/** The lights and zones of a step, to use while none are selected. */
const lightsOf = ({ values, effects }: Look, project: Snapshot["project"]) => tidy(project, [...effects.flatMap((e) => members(e, project.groups)), ...Object.keys(values).map(Number)]);

/** Where all tracks are right now. They share one start, so any that repeats can tell. */
function Playhead({ tracks, span, bpm }: { tracks: Effect[]; span: number; bpm: number }) {
  const guide = tracks.find(({ kind, beatMaster, speedMaster }) => !beatMaster && !speedMaster && (kind.type !== "curve" || (kind.loop && !kind.random)));
  // The live frames only know the effects in the programmer, not those of a step.
  const cycles = useApp((s) => (s.editing ? undefined : s.live?.effects.find((e) => e.effect === guide?.id)?.cycles));
  if (!guide || cycles === undefined) return null;
  return <i className="beat-head" style={{ left: `${(((cycles * lengthOf(guide.kind, bpm)) % span) / span) * 100}%` }} />;
}

/** After saving, the tracks are part of a scene. This leads back to them. */
function InScene({ lights }: { lights: number[] }) {
  const show = useApp((s) => s.show);
  const running = useApp((s) => s.live?.scenes.map((r) => r.scene).join() ?? "");
  if (!show) return null;
  const scenes = running.split(",").map(Number).toReversed().flatMap((id) => show.project.scenes.filter((s) => s.id === id));
  const scene = scenes.find(({ steps: [first, ...rest] }) => first && !rest.length && touch(contentsOf(show.project, [first.look]).lights, lights));
  if (!scene) return null;
  return <p className="bar"><span>These lights follow the scene “{scene.name}”.</span><button onClick={() => changeStep({ scene: scene.id, step: scene.steps[0]!.id })}>Change it</button></p>;
}

/** Whether a light or zone is dark now. One that is not there does not shine either. */
function isDark(live: LiveFrame, id: number): boolean {
  const light = live.fixtures.find((f) => f.id === lightOf(id));
  return !(zoneOf(id) ? light?.zones?.[zoneOf(id) - 1] : light)?.intensity;
}

/** Offers to turn on lights that stay dark whatever the tracks do. A gap in a scene that blinks does not count. */
function Dark({ lights }: { lights: number[] }) {
  const dark = useApp(({ show, live }) => !!show && !!live && !show.blind && !show.blackout && show.grandMaster > 0
    && lights.every((id) => isDark(live, id)));
  const [shown, setShown] = useState(false);
  useEffect(() => {
    if (!dark) return;
    const timer = setTimeout(() => setShown(true), 1000);
    return () => { clearTimeout(timer); setShown(false); };
  }, [dark]);
  if (!shown) return null;
  return <p className="bar"><span>These lights are dark, so this does not show yet.</span><button onClick={() => send({ type: "setValues", fixtures: lights, values: { dimmer: 1 }, gesture: newGesture() })}>Turn them on</button></p>;
}

/** Everything about how a track moves across the lights, to compare and copy. */
const wayOf = (effect: Effect, zones: boolean) => {
  const pattern = seenPattern(effect);
  if (pattern.direction === "together") return "together";
  // A curve picks lights at random by itself, so nothing else can be compared.
  return textOf([zones && effect.zones, ...(pattern.direction === "random" ? ["random"] : [pattern, effect.phase.spread])]);
};

function Panel({ step }: { step?: StepPlace }) {
  const project = useApp((s) => s.show?.project);
  const look = useApp((s) => (s.show && step ? stepAt(s.show, step)?.look : undefined));
  const programmer = useApp((s) => s.show?.programmerEffects ?? NONE);
  const lasersOff = useApp((s) => !s.show?.lasers);
  const selection = useApp((s) => s.selection);
  const editing = useApp((s) => s.editing);
  const bpm = useTempo(null);
  const [effects, change] = useDrafts(step ? look?.effects ?? NONE : programmer, step);
  const [open, setOpen] = useState<number | null>(editing?.effect ?? null);
  const [picked, setPicked] = useState<number[]>([0]);
  const [alone, setAlone] = useState(false);
  const [gallery, setGallery] = useState(false);

  // An effect of the step was chosen in the scene.
  useEffect(() => {
    if (!editing) return;
    const { show } = useApp.getState();
    const chosen = show && stepAt(show, editing.place)?.look.effects.find((e) => e.id === editing.effect);
    if (!chosen) return;
    setOpen(chosen.id);
    select(members(chosen, show.project.groups));
  }, [editing]);
  // A new one opens by itself. Several at once come from a scene step or from undo.
  const known = useRef(effects.map((e) => e.id));
  const ids = effects.map((e) => e.id);
  useEffect(() => {
    const added = ids.filter((id) => !known.current.includes(id));
    if (added.length === 1) {
      setOpen(added[0]!);
      setPicked([0]);
    }
    known.current = ids;
  }, [ids.join()]);

  const tracks = useMemo(() => tracksOf(effects, project?.groups ?? [], selection), [effects, project, selection]);
  const current = tracks.find((t) => t.id === open) ?? tracks[0];
  // The stage shows in which order the lights take their turn.
  const order = useMemo(() => {
    if (!current || !project || (current.kind.type === "curve" && current.kind.random)) return null;
    const { units, at, total } = turnsOf(project, current);
    return total > 1 ? new Map(units.map((unit, i) => [unit.id, at[i]! + 1])) : null;
  }, [current && JSON.stringify([current.fixtures, current.groups, wayOf(current, true), current.kind.type === "curve" && current.kind.curves.map((c) => c.attribute)]), project]);
  useEffect(() => { useApp.setState({ order }); return () => useApp.setState({ order: null }); }, [order]);

  if (!project) return null;
  const { groups } = project;
  const lights = selection.length || !look ? selection : lightsOf(look, project);
  const patched = (effect: Effect) => members(effect, groups).filter((id) => fixtureOf(project, id));
  /** How many take a step of their own. */
  const unitsOf = (effect: Effect) => castOf(project, effect).units.length;
  const functions = functionsOf(project, lights.length ? lights : tracks.flatMap(patched));
  const lasers = project.fixtures.some((f) => f.limits && lights.includes(f.id));
  const nameOf = ({ kind }: Effect) => {
    const slot = slotOf(kind);
    const names = kind.type === "curve" ? titleOf({ ...kind, random: null }, functions) : "";
    return names || SLOTS.find(([id]) => id === slot)![1];
  };
  const openTrack = (id: number) => {
    if (id === current?.id) return;
    setOpen(id);
    setPicked([0]);
  };
  const save = (effect: Effect) => { setGallery(false); send({ type: "saveEffect", effect, step, replace: true }); };
  /** Without a pattern of its own, a new effect moves across the lights like the tracks that are already there. */
  const add = (kind: EffectKind, pattern?: Partial<Pattern>) => {
    const first = tracks[0];
    const made = fresh(kind, lights, pattern ?? { direction: "right" });
    const effect = { ...made, zones: made.zones || !!first?.zones };
    const like = pattern ? undefined : first;
    if (!like) return save(effect);
    const { direction } = seenPattern(like);
    save({ ...effect, zones: like.zones, pattern: like.pattern, phase: { ...effect.phase, spread: like.phase.spread }, ...(direction === "random" ? travel(effect, { direction }, unitsOf({ ...effect, zones: like.zones }), bpm) : {}) });
  };
  const remove = (effect: Effect) => send({ type: "deleteEffect", effect: effect.id, step });

  const span = Math.min(LONGEST, Math.max(SHORTEST, ...tracks.flatMap(({ kind }) => (kind.type === "curve" && kind.random ? [] : [Math.ceil(lengthOf(kind, bpm) - 0.001)]))));
  const every = Math.ceil(span / NUMBERS);
  const speed = (by: number) => { const gesture = newGesture(); tracks.forEach((t) => change(t.id, { kind: scaled(t.kind, by) }, gesture)); };

  const zoned = tracks.some((t) => hasZones(project, t));
  const differ = new Set(tracks.map((t) => wayOf(t, zoned))).size > 1;
  const own = alone || differ;
  const onAlone = (next: boolean) => {
    setAlone(next);
    if (next || !current) return;
    const gesture = newGesture();
    const way = seenPattern(current);
    for (const t of tracks) {
      if (t === current) continue;
      const moved = { zones: current.zones, ...travel(t, way, unitsOf({ ...t, zones: current.zones }), bpm) };
      change(t.id, way.direction === "random" ? moved : { ...moved, phase: { ...t.phase, spread: current.phase.spread } }, gesture);
    }
  };
  const onPattern = (part: (effect: Effect) => Partial<Effect>, gesture = newGesture()) => (own && current ? [current] : tracks).forEach((t) => change(t.id, part(t), gesture));

  const menu = (effect: Effect): ContextItem[] => [
    ...(step ? [] : [{ label: "Restart", run: () => send({ type: "restartEffect", effect: effect.id }) }]),
    { label: "Duplicate", run: () => send({ type: "saveEffect", effect: { ...effect, id: 0 }, step }) },
    { label: "Select its lights", run: () => select(patched(effect)) },
    null,
    { label: "Delete", shortcut: "Del", danger: true, run: () => remove(effect) },
  ];
  /** Says which lights a track moves when they are not the selected ones. */
  const noteOf = (effect: Effect) => {
    const own = patched(effect);
    const same = own.length === selection.length && own.every((id) => selection.includes(id));
    if (same) return null;
    const inside = own.every((id) => covers(selection, id));
    const among = (lights: number[]) => ({ fixtures: lights, groups: [], zones: effect.zones || lights.some((id) => zoneOf(id) > 0) });
    return (
      <span className="pair note">
        <button className={own.length ? "plain" : "empty"} title="Selects the lights of this track" onClick={() => select(own)}>{own.length ? nameLights(project, own) : "No lights"}</button>
        {selection.length > 0 && (inside
          ? <button title="Moves all selected lights with this track" onClick={() => save({ ...effect, ...among(selection) })}>Use on all selected</button>
          : <button title="Gives the selected lights a track of their own, to change apart from the others" onClick={() => save({ ...effect, id: 0, ...among(selection) })}>Only the selected</button>)}
      </span>
    );
  };
  const taken = new Set(tracks.map((t) => slotOf(t.kind)));
  const free = SLOTS.filter(([slot]) => !taken.has(slot) && (!lights.length || (slot === "dimmer" ? functions.has("dimmer") : canShow(project, lights, slot))));
  const others = [...functions].filter(([attribute]) => attribute !== "dimmer" && !tracks.some((t) => t.kind.type === "curve" && t.kind.curves.some((c) => c.attribute === attribute)));
  const canStart = ({ kind }: (typeof STARTS)[number]) => lights.length > 0 && (kind.type === "curve" ? functions.has("dimmer") : canShow(project, lights, kind.type));
  const kind = current?.kind;
  const boxes = kind?.type === "colour" ? picked.filter((i) => i < kind.colours.length) : [];

  // Without this, Delete would also delete the lights that are selected on the stage. The tabIndex keeps
  // the focus in this panel after a click between its controls.
  const onKeyDown = (event: KeyboardEvent) => { if (event.key === "Delete") event.stopPropagation(); };
  return (
    <div className="effects" tabIndex={-1} onKeyDown={onKeyDown}>
      {step && <StepBar project={project} step={step} />}
      <section className="starts">
        <h3>2. Give them an effect{!lights.length && <span className="hint">Select lights on the stage first</span>}{lasers && lasersOff && <span className="hint">Lasers are off, so they do not show this yet</span>}</h3>
        <div className="bar">
          <div className="joined">
            {STARTS.map((start) => <button key={start.name} disabled={!canStart(start)} onClick={() => add(start.kind, start.pattern)}>{start.name}</button>)}
            <button aria-expanded={gallery} aria-pressed={gallery} onClick={() => setGallery(!gallery)}>More</button>
          </div>
        </div>
      </section>
      {gallery ? <Gallery lights={lights} onAdd={add} /> : (
        <>
          {(tracks.length > 0 || lights.length > 0) && <section className="timeline-beats">
            <div className="bar">
              <h3>Timeline in beats</h3>
              <span className="space" />
              {tracks.length > 0 && <><span className="hint">All of it</span><div className="joined"><button title="Takes twice as long" onClick={() => speed(2)}>Half speed</button><button title="Takes half as long" onClick={() => speed(0.5)}>Double speed</button></div></>}
            </div>
            {tracks.length > 0 && (
              <div className="beat-tracks">
                <div className="beat-ruler" aria-hidden>{Array.from({ length: Math.ceil(span / every) }, (_, i) => <span key={i}>{i * every + 1}</span>)}</div>
                {tracks.map((t) => (
                  <Track key={t.id} name={nameOf(t)} effect={t} note={noteOf(t)} span={span} bpm={bpm} open={t === current} picked={boxes} onPick={setPicked} onOpen={() => openTrack(t.id)}
                    onKind={(next) => change(t.id, { kind: next })} onDelete={() => remove(t)} onMenu={(e) => openContextMenu(e, menu(t))}
                    onSave={step ? undefined : () => useApp.setState({ saving: categoriesOf(t.kind) })} />
                ))}
                <div className="over"><Playhead tracks={tracks} span={span} bpm={bpm} /></div>
              </div>
            )}
            {!step && !tracks.length && lights.length > 0 && <InScene lights={lights} />}
            {!step && tracks.length > 0 && !taken.has("dimmer") && functions.has("dimmer") && lights.length > 0 && <Dark lights={lights} />}
            {lights.length > 0 && (
              <div className="bar add">
                <span className="hint">Add a track for</span>
                {free.map(([slot, name]) => <button key={slot} onClick={() => add(FIRST[slot as Slot])}>{name}</button>)}
                {others.length > 0 && <Menu label="Other functions" items={others.map(([attribute, label]) => ({ label, run: () => add(firstCurve(attribute)) }))} />}
              </div>
            )}
          </section>}
          {current && kind && (
            <>
              {kind.type === "colour" && <ColourSettings kind={kind} bpm={bpm} picked={boxes} onPick={setPicked} onChange={(next, gesture) => change(current.id, { kind: next }, gesture)} />}
              {kind.type === "curve" && <CurveSettings key={current.id} effect={current} kind={kind} name={nameOf(current)} lights={unitsOf(current)} bpm={bpm} functions={functions} onChange={(part, gesture) => change(current.id, { kind: { ...kind, ...part } }, gesture)} />}
              {kind.type === "position" && <PathSettings effect={current} kind={kind} name={nameOf(current)} lights={unitsOf(current)} onChange={(part, gesture) => change(current.id, { kind: { ...kind, ...part } }, gesture)} />}
              <PatternPicker effect={current} lights={unitsOf(current)} zoned={hasZones(project, current)} bpm={bpm} name={nameOf(current)} alone={tracks.length > 1 ? own : null} onAlone={onAlone} onChange={onPattern} />
              <MoreSettings effect={current} lights={patched(current)} bpm={bpm} onChange={(part, gesture) => change(current.id, part, gesture)} />
            </>
          )}
        </>
      )}
    </div>
  );
}
