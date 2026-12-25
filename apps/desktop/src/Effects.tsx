import { ChevronDown, ChevronRight, Eye, EyeOff, Lightbulb, MoreHorizontal, Move, Palette, Play, Plus, SkipBack, Spline, X } from "lucide-react";
import { type DragEvent, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { followPointer } from "./ClipView";
import { type ContextItem, openContextMenu } from "./ContextMenu";
import { contentsOf } from "./contents";
import { functionOf, type Function, keyOf, lay, overlap, placed, placeOn, type Row, type Track } from "./effects/blocks";
import {
  add, apart, change, cut, edit, idsOn, moveTrack, openBlock, othersOf, paintWith, paste, removeBlocks, setSpan, SNAPS, SPANS, trackOf, useBench, useWork, type Work, workNow,
} from "./effects/bench";
import { turnsOf } from "./effects/cast";
import { isAimless, LOOK_DRAG, PALETTE_DRAG, type Preset, presetOf, titleFor } from "./effects/looks";
import { canShow, Choice, functionsOf, useTempo } from "./effects/parts";
import { BlockPicture, TrackPicture, ZonePicture } from "./effects/pictures";
import { textOf } from "./effects/shapes";
import { beatText } from "./effects/tracks";
import { hasSet, hasZones, nameTrack, pickZones } from "./effects/zoneSets";
import { ZonePicker } from "./effects/ZonePicker";
import { surprise } from "./effects/wholes";
import "./effects/effects.css";
import { changeStep, isProgrammerEmpty, newGesture, select, send, useApp } from "./store";
import type { Attribute, Effect, Snapshot, StepPlace } from "./types";
import { activatePanel, isOpen, showPanel } from "./workspace";
import { touch, zoneOf } from "./zones";

type Project = Snapshot["project"];

const ICONS = { colour: Palette, position: Move, dimmer: Lightbulb };
const NAMES = { colour: "Color", position: "Movement", dimmer: "Dimmer" };
const iconOf = (id: Function) => ICONS[id as keyof typeof ICONS] ?? Spline;
const nameOf = (id: Function, functions: Map<Attribute, string>) => NAMES[id as keyof typeof NAMES] ?? functions.get(id as Attribute) ?? id;

/** Says that the effects belong to a step, and leads back to the scene. */
function StepBar({ project, step }: { project: Project; step: StepPlace }) {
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

/** After saving, the effects are part of a scene. This leads back to them. */
function InScene({ lights }: { lights: number[] }) {
  const show = useApp((s) => s.show);
  const running = useApp((s) => s.live?.scenes.map((r) => r.scene).join() ?? "");
  if (!show) return null;
  const scenes = running.split(",").map(Number).toReversed().flatMap((id) => show.project.scenes.filter((s) => s.id === id));
  const scene = scenes.find(({ steps: [first, ...rest] }) => first && !rest.length && touch(contentsOf(show.project, [first.look]).lights, lights));
  if (!scene) return null;
  return <p className="bar in-scene"><span>These lights follow the scene “{scene.name}”.</span><button onClick={() => changeStep({ scene: scene.id, step: scene.steps[0]!.id })}>Change it</button></p>;
}

/** Where the loop is now, in beats. Null while a step is open, because the live frames only know the effects in the programmer. */
const beatOf = ({ live, editing }: ReturnType<typeof useApp.getState>) => (editing ? null : live?.effects.find((e) => e.beat !== null)?.beat ?? null);

/** Moves without rendering everything else for every frame. */
function Playhead({ span }: { span: number }) {
  const head = useRef<HTMLElement>(null);
  useEffect(() => {
    const move = (state: ReturnType<typeof useApp.getState>) => {
      const beat = beatOf(state);
      if (!head.current) return;
      head.current.hidden = beat === null;
      head.current.style.left = `${((beat ?? 0) / span) * 100}%`;
    };
    move(useApp.getState());
    return useApp.subscribe(move);
  }, [span]);
  return <div className="over"><i className="beat-head" ref={head} hidden /></div>;
}
function BeatNow() {
  const text = useApp((s) => { const beat = beatOf(s); return beat === null ? "" : `Beat ${Math.floor(beat) + 1}`; });
  return <span className="hint beat-now">{text}</span>;
}

/** Every beat, with a stronger line at each bar. */
function Lines({ span }: { span: number }) {
  const at = (every: number) => Array.from({ length: span / every }, (_, i) => `M${i * every} 0V1`).join("");
  return <svg className="beat-lines" viewBox={`0 0 ${span} 1`} preserveAspectRatio="none" aria-hidden><path d={at(span > 32 ? 4 : 1)} /><path className="bars" d={at(4)} /></svg>;
}

const snapped = (beat: number, free: boolean) => { const { snap } = useBench.getState(); return free ? Math.round(beat * 100) / 100 : Math.round(beat / snap) * snap; };
const limit = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

type Grip = "move" | "start" | "end" | "fadeIn" | "fadeOut";

/** One effect on the timeline. */
function Block({ work, track, effect, open, bpm }: { work: Work; track: Track; effect: Effect; open: boolean; bpm: number }) {
  const { project, span } = work;
  const { start, length } = placeOn(effect, span);
  const name = titleFor(effect);
  const { fadeIn = 0, fadeOut = 0 } = effect.during ?? {};

  const grab = (event: PointerEvent, grip: Grip) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    openBlock(effect.id);
    // Otherwise the blocks below the first row would be hidden while they move.
    const from = workNow()!.effects;
    const lane = (event.currentTarget as HTMLElement).closest(".beat-lane")!.getBoundingClientRect();
    const row = functionOf(effect.kind);
    const keep = from.filter((e) => e.id !== effect.id && overlap(e, effect, span)).map((e) => e.id);
    const gesture = newGesture();
    let moved = false;
    followPointer(event, (dx, dy, e) => {
      if (!moved && Math.hypot(dx, dy) < 4) return;
      moved = true;
      const by = (dx / lane.width) * span;
      const { snap } = useBench.getState();
      const least = Math.min(snap, length);
      let next = effect;
      if (grip === "move") next = placed(effect, { start: limit(snapped(start + by, e.altKey), 0, span - length) }, span);
      if (grip === "start") { const at = limit(snapped(start + by, e.altKey), 0, start + length - least); next = placed(effect, { start: at, length: start + length - at }, span); }
      if (grip === "end") next = placed(effect, { length: limit(snapped(start + length + by, e.altKey), start + least, span) - start }, span);
      if (grip === "fadeIn") next = placed(effect, { fadeIn: limit(Math.round((fadeIn + by) * 4) / 4, 0, length) }, span);
      if (grip === "fadeOut") next = placed(effect, { fadeOut: limit(Math.round((fadeOut - by) * 4) / 4, 0, length) }, span);
      if (grip === "move" && Math.abs(dy) > lane.height / 2) {
        // Onto another track, when its lights can do the same.
        const key = document.elementsFromPoint(e.clientX, e.clientY).map((el) => (el as HTMLElement).dataset.track).find((k) => k !== undefined);
        const to = key === undefined || key === track.key ? undefined : work.tracks.find((t) => t.key === key);
        if (to && can(project, to.lights, row)) next = { ...next, fixtures: to.fixtures, groups: to.groups, zones: next.zones || to.lights.some(zoneOf) };
      }
      const others = keyOf(next) === track.key ? from : from.filter((other) => other.id !== effect.id);
      change(lay(others, next, span, bpm, keep), gesture);
    }, (kept) => {
      if (!kept && moved) change(from, gesture);
      if (kept && moved) openBlock(effect.id);
    });
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const { snap } = useBench.getState();
    const by = event.key === "ArrowRight" ? snap : event.key === "ArrowLeft" ? -snap : 0;
    if (event.key === "Enter" || event.key === " ") { openBlock(effect.id); settings(); }
    else if (by && event.shiftKey) edit([effect.id], (e) => placed(e, { length: limit(length + by, snap, span - start) }, span));
    else if (by) change(lay(work.effects, placed(effect, { start: limit(start + by, 0, span - length) }, span), span, bpm));
    else return;
    event.preventDefault();
    event.stopPropagation();
  };
  const menu = (event: MouseEvent) => {
    openBlock(effect.id);
    const lane = (event.currentTarget as HTMLElement).closest(".beat-lane")!.getBoundingClientRect();
    const beat = snapped(((event.clientX - lane.left) / lane.width) * span, false);
    openContextMenu(event, [
      { label: "Settings", shortcut: "Enter", run: settings },
      null,
      { label: "Repeat after itself", shortcut: `${MOD}D`, disabled: start + length >= span, run: () => paste(effect, start + length) },
      { label: "Copy", shortcut: `${MOD}C`, run: () => useBench.setState({ copied: effect }) },
      { label: "Split here", disabled: beat <= start || beat >= start + length, run: () => cut(effect.id, beat) },
      { label: "Fill the row", disabled: length >= span, run: () => change(lay(work.effects, placed(effect, { start: 0, length: span }, span), span, bpm)) },
      { label: effect.muted ? "Turn on" : "Turn off", run: () => edit([effect.id], () => ({ muted: effect.muted ? undefined : true })) },
      ...(useApp.getState().editing ? [] : [{ label: "Save only this function", run: () => useApp.setState({ saving: contentsOf(work.project, [{ values: {}, presets: [], effects: [effect] }]).categories }) }]),
      null,
      { label: "Delete", shortcut: "Del", danger: true, run: () => removeBlocks([effect.id]) },
    ]);
  };
  const part = (beats: number) => `${(beats / length) * 100}%`;
  return (
    <div className={`beat-block${open ? " open" : ""}${effect.muted ? " muted" : ""}`} role="button" tabIndex={0} aria-pressed={open} data-block={effect.id}
      aria-label={`${name}, beat ${beatText(start + 1)}, ${beatText(length)} ${length === 1 ? "beat" : "beats"}`} style={{ left: `${(start / span) * 100}%`, width: `${(length / span) * 100}%` }}
      onPointerDown={(e) => grab(e, "move")} onDoubleClick={settings} onContextMenu={menu} onKeyDown={onKeyDown}>
      <BlockPicture project={project} effect={effect} lights={track.lights} span={span} bpm={bpm} />
      {(fadeIn > 0 || fadeOut > 0) && <svg className="fades" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden><path d={`M0 100L${(fadeIn / length) * 100} 0H${100 - (fadeOut / length) * 100}L100 100`} /></svg>}
      <b>{name}</b>
      <i className="end start" title="Drag to change where it starts" onPointerDown={(e) => grab(e, "start")} />
      <i className="end stop" title="Drag to change how long it is" onPointerDown={(e) => grab(e, "end")} />
      <i className="fade" title="Drag to fade in" style={{ left: `max(9px, ${part(fadeIn)})` }} onPointerDown={(e) => grab(e, "fadeIn")} />
      <i className="fade" title="Drag to fade out" style={{ left: `min(100% - 9px, ${part(length - fadeOut)})` }} onPointerDown={(e) => grab(e, "fadeOut")} />
    </div>
  );
}
const MOD = navigator.userAgent.includes("Mac") ? "Cmd+" : "Ctrl+";
const settings = () => showPanel("block");

const can = (project: Project, lights: number[], id: Function) => (id === "colour" || id === "position" ? canShow(project, lights, id) : functionsOf(project, lights).has(id));

/** What an effect from the library is dropped on. */
function useDrop(work: Work, track: Track | undefined, row?: Function) {
  const [over, setOver] = useState(false);
  const beat = (event: DragEvent) => { const box = event.currentTarget.getBoundingClientRect(); return limit(Math.floor(((event.clientX - box.left) / box.width) * work.span), 0, work.span - 1); };
  return {
    over,
    drop: {
      onDragOver: (event: DragEvent) => {
        if (![LOOK_DRAG, PALETTE_DRAG].some((type) => event.dataTransfer.types.includes(type))) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "copy";
        setOver(true);
      },
      onDragLeave: () => setOver(false),
      onDrop: (event: DragEvent) => {
        setOver(false);
        event.preventDefault();
        const preset = presetOf(event.dataTransfer.getData(LOOK_DRAG));
        const colours = event.dataTransfer.getData(PALETTE_DRAG);
        if (preset) add(preset, { track, start: beat(event), row });
        else if (colours) paintWith(JSON.parse(colours), { track, start: beat(event) });
      },
    },
  };
}

function RowLane({ work, track, row, open, bpm, functions }: { work: Work; track: Track; row: Row; open: number | null; bpm: number; functions: Map<Attribute, string> }) {
  const { over, drop } = useDrop(work, track, row.id);
  const Icon = iconOf(row.id);
  const name = nameOf(row.id, functions);
  return (
    <div className="beat-row">
      <div className="track-name part"><Icon size={15} /><span>{name}</span><span className="space" />
        <button className="plain" aria-label={`Remove ${name}`} title="Removes everything on this row" onClick={() => removeBlocks(row.lanes.flat().map((e) => e.id))}><X size={14} /></button>
      </div>
      <div className="beat-lanes">
        {row.lanes.map((blocks, i) => (
          <div key={i} className={`beat-lane${over ? " over-it" : ""}`} {...drop}><Lines span={work.span} />
            {blocks.map((effect) => <Block key={effect.id} work={work} track={track} effect={effect} open={effect.id === open} bpm={bpm} />)}
          </div>
        ))}
      </div>
    </div>
  );
}

/** Adds the simplest effect for a function. */
const STARTS: Partial<Record<Function, string>> = { dimmer: "full", colour: "one", position: "circles", strobe: "ramp" };
const presetToStart = (id: Function): Preset => presetOf(STARTS[id] ?? "swing")!;

function addMenu(project: Project, lights: number[], track: Track | undefined): ContextItem[] {
  const has = (id: Function) => !!track?.rows.some((r) => r.id === id);
  const main = (["dimmer", "colour", "position"] as const).filter((id) => !has(id) && can(project, lights, id));
  const others = othersOf(project, lights).filter(([id]) => !has(id));
  const item = (id: Function, label: string) => ({ label, run: () => add(presetToStart(id), { track, row: id }) });
  return [...main.map((id) => item(id, NAMES[id])), ...(main.length && others.length ? [null] : []), ...others.map(([id, label]) => item(id, label))];
}

const openZones = (event: MouseEvent) => { const box = event.currentTarget.getBoundingClientRect(); useBench.setState({ zones: { x: box.right + 6, y: box.top } }); };

function TrackRows({ work, track, current, open, onOpen, block, bpm }: { work: Work; track: Track; current: boolean; open: boolean; onOpen: (open: boolean) => void; block: number | null; bpm: number }) {
  const { project, span } = work;
  const { over, drop } = useDrop(work, track);
  const element = useRef<HTMLDivElement>(null);
  useEffect(() => { if (current) element.current?.scrollIntoView({ block: "nearest" }); }, [current]);
  const functions = useMemo(() => functionsOf(project, track.lights), [project, track.key]);
  const name = nameTrack(project, track.lights);
  const zoned = hasZones(project, track.lights);
  const choose = () => { select(track.lights); if (block !== null && !idsOn(track).includes(block)) useBench.setState({ block: null }); };
  const mute = (off: boolean, ids = idsOn(track)) => edit(ids, () => ({ muted: off || undefined }));
  const at = work.tracks.indexOf(track);
  const halves = (one: Parameters<typeof hasSet>[2], other: Parameters<typeof hasSet>[2]) => apart(track, pickZones(project, track.lights, one), pickZones(project, track.lights, other));
  const items = (): ContextItem[] => [
    { label: "Select its lights", run: choose },
    { label: "Only this track", run: () => change(work.effects.map((e) => ({ ...e, muted: keyOf(e) === track.key ? undefined : true }))) },
    { label: "All tracks on", disabled: !work.effects.some((e) => e.muted), run: () => change(work.effects.map((e) => ({ ...e, muted: undefined }))) },
    ...(zoned && !track.lights.some(zoneOf) ? [
      null,
      ...(hasSet(project, track.lights, "bar") ? [{ label: "Strobe bar and colors apart", run: () => halves("segments", "bar") }] : []),
      { label: "Outer and inner zones apart", run: () => halves("outer", "inner") },
      { label: "Every 2nd zone apart", run: () => halves("odd", "even") },
    ] : []),
    null,
    { label: "Move up", disabled: at < 1, run: () => moveTrack(track, -1) },
    { label: "Move down", disabled: at >= work.tracks.length - 1, run: () => moveTrack(track, 1) },
    null,
    { label: "Delete the track", danger: true, run: () => removeBlocks(idsOn(track)) },
  ];
  const toAdd = open ? addMenu(project, track.lights, track) : [];
  return (
    <div ref={element} className={`beat-track${current ? " current" : ""}${track.sub ? " sub" : ""}${track.muted ? " muted" : ""}`} data-track={track.key} role="group" aria-label={name}>
      <div className="beat-row" onContextMenu={(e) => openContextMenu(e, items())}>
        <div className="track-name">
          <button className="plain" aria-expanded={open} aria-label={open ? `Close ${name}` : `Open ${name}`} onClick={() => onOpen(!open)}>{open ? <ChevronDown size={15} /> : <ChevronRight size={15} />}</button>
          <button className="zone-button" disabled={!zoned} title={zoned ? "Choose which zones take part" : undefined} aria-label={`Zones of ${name}`} onClick={(e) => { choose(); openZones(e); }}>
            <ZonePicture project={project} lights={track.lights} width={34} height={24} /></button>
          <button className="plain name" title={`${name}. Selects these lights.`} onClick={choose}>{name}</button>
          <button className="plain eye" aria-pressed={!track.muted} aria-label={track.muted ? `Turn on ${name}` : `Turn off ${name}`} title={track.muted ? "Turn on" : "Turn off"} onClick={() => mute(!track.muted)}>{track.muted ? <EyeOff size={15} /> : <Eye size={15} />}</button>
          <button className="plain" aria-label={`More for ${name}`} title="More" onClick={(e) => openContextMenu(e, items())}><MoreHorizontal size={15} /></button>
        </div>
        <div className="beat-lanes"><div className={`beat-lane sum${over ? " over-it" : ""}`} title={open ? "What the lights show" : "Open the track to change it"} {...drop} onClick={() => { choose(); onOpen(true); }}><Lines span={span} /><TrackPicture project={project} track={track} span={span} bpm={bpm} /></div></div>
      </div>
      {open && track.rows.map((row) => <RowLane key={row.id} work={work} track={track} row={row} open={block} bpm={bpm} functions={functions} />)}
      {toAdd.length > 0 && <div className="beat-row"><div className="track-name part"><button className="add" onClick={(e) => openContextMenu(e, addMenu(project, track.lights, track))}><Plus size={13} /> Add</button></div></div>}
    </div>
  );
}

/** The selected lights do not have a track yet. */
function NewTrack({ work, lights }: { work: Work; lights: number[] }) {
  const { over, drop } = useDrop(work, undefined);
  const element = useRef<HTMLDivElement>(null);
  useEffect(() => { element.current?.scrollIntoView({ block: "nearest" }); }, [lights]);
  const { project } = work;
  return (
    <div ref={element} className="beat-track current new" role="group" aria-label="New track">
      <div className="beat-row">
        <div className="track-name"><button className="zone-button" disabled={!hasZones(project, lights)} title="Choose which zones take part" aria-label="Zones" onClick={openZones}><ZonePicture project={project} lights={lights} width={34} height={24} /></button><span className="name">{nameTrack(project, lights)}</span></div>
        <div className="beat-lanes"><div className={`beat-lane sum${over ? " over-it" : ""}`} {...drop}><Lines span={work.span} /><span>New track. Press an effect in the library, or drag it here.</span></div></div>
      </div>
      <div className="beat-row"><div className="track-name part"><button className="add" onClick={(e) => openContextMenu(e, addMenu(project, lights, undefined))}><Plus size={13} /> Add</button></div></div>
    </div>
  );
}

/** A panel that belongs to the timeline, for a layout where it is not open. */
const Missing = ({ id, children }: { id: "library" | "block"; children: ReactNode }) => (isOpen(id) ? null : <button onClick={() => showPanel(id)}>{children}</button>);

/** The timeline: a track for each set of lights, with every effect on them as a block. */
export function Effects() {
  const work = useWork();
  const step = useApp((s) => s.editing?.place);
  const selection = useApp((s) => s.selection);
  const { block, snap, only, open, zones } = useBench();
  const bpm = useTempo(null);
  const ruler = useRef<HTMLDivElement>(null);

  const effect = work?.effects.find((e) => e.id === block);
  // The stage shows in which order the lights take their turn.
  const project = work?.project;
  const order = useMemo(() => {
    if (!project || !effect || isAimless(effect.kind)) return null;
    const { units, at, total } = turnsOf(project, effect);
    return total > 1 ? new Map(units.map((unit, i) => [unit.id, at[i]! + 1])) : null;
  }, [project, effect && textOf([effect.fixtures, effect.groups, effect.zones, effect.pattern, effect.phase, functionOf(effect.kind)])]);
  useEffect(() => { useApp.setState({ order }); return () => useApp.setState({ order: null }); }, [order]);
  // An effect of a step was chosen in the scene.
  const editing = useApp((s) => s.editing);
  useEffect(() => { if (editing?.effect) openBlock(editing.effect); }, [editing]);
  useEffect(() => { if (block !== null) activatePanel("block"); }, [block]);

  if (!work) return null;
  const { effects, tracks, span } = work;
  const current = trackOf(tracks, selection);
  const shown = only && selection.length ? tracks.filter((t) => touch(t.lights, selection)) : tracks;

  const scrub = (event: PointerEvent) => {
    if (event.button !== 0 || step) return;
    const box = ruler.current!.getBoundingClientRect();
    let last = -1;
    const go = (x: number) => { const beat = limit(Math.floor((((x - box.left) / box.width) * span) / snap) * snap, 0, span - snap); if (beat !== last) send({ type: "playEffectsFrom", beat }); last = beat; };
    go(event.clientX);
    followPointer(event, (_, __, e) => go(e.clientX), () => {});
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const target = event.target as HTMLElement;
    if (target.matches("input:not([type=range]), select, textarea")) return;
    const key = event.key.toLowerCase();
    const copied = useBench.getState().copied;
    if (event.ctrlKey || event.metaKey) {
      if (key === "c" && effect) useBench.setState({ copied: effect });
      else if (key === "x" && effect) { useBench.setState({ copied: effect }); removeBlocks([effect.id]); }
      else if (key === "v" && copied) paste({ ...copied, ...(current ? { fixtures: current.fixtures, groups: current.groups } : {}) }, snapped(beatOf(useApp.getState()) ?? 0, false) % span);
      else if (key === "d" && effect) { const { start, length } = placeOn(effect, span); paste(effect, start + length); }
      else return;
    } else if (key === "delete" || key === "backspace") { if (effect) removeBlocks([effect.id]); }
    else if (key === "home") send({ type: "playEffectsFrom", beat: 0 });
    else return;
    event.preventDefault();
    // Delete would otherwise also delete the lights that are selected on the stage.
    event.stopPropagation();
  };
  const surpriseMe = () => {
    const lights = selection.length ? selection : work.project.fixtures.map((f) => f.id);
    const next = surprise(work.project, [...new Set(lights.map((id) => id & 0xffff))], span);
    if (!next.length) return;
    useBench.setState({ block: null });
    change(selection.length ? [...effects.filter((e) => !next.some((n) => keyOf(n) === keyOf(e))), ...next.map((e) => ({ ...e, id: e.id + Math.max(0, ...effects.map((o) => o.id)) }))] : next);
  };
  return (
    <div className="effects beat-timeline" tabIndex={-1} onKeyDown={onKeyDown}>
      {step && <StepBar project={work.project} step={step} />}
      <div className="bar beat-tools">
        <h3>3. Arrange them on the beats</h3>
        {!step && <button title="Plays the effects from the first beat (Home). Press the numbers to play from there." disabled={!effects.length} onClick={() => send({ type: "playEffectsFrom", beat: 0 })}><SkipBack size={14} /> From the start</button>}
        <BeatNow />
        <span className="pair">Length <Choice label="Length of the loop in beats" value={String(span)} options={SPANS.map((n) => [String(n), String(n), `The loop is ${n} beats long. A longer one repeats what is there.`])} onChange={(n) => setSpan(Number(n))} /></span>
        <span className="pair">Snap to <Choice label="Snap to beats" value={String(snap)} options={SNAPS.map((n) => [String(n), beatText(n), `Blocks stop at every ${beatText(n)} beat. Hold Alt to move freely.`])} onChange={(n) => useBench.setState({ snap: Number(n) })} /></span>
        <span className="space" />
        <Missing id="library">Effect library</Missing>
        <Missing id="block">Block settings</Missing>
        <button aria-pressed={only} title="Hides the tracks of other lights" onClick={() => useBench.setState({ only: !only })}>Only selected lights</button>
        <button title={selection.length ? "Another show for the selected lights every time" : "Another show for all lights every time"} onClick={surpriseMe}>Surprise me</button>
      </div>
      <div className="beat-scroll">
        <div className="beat-row ruler-row">
          <div className="track-name" />
          <div className="beat-lanes" ref={ruler} onPointerDown={scrub} title={step ? undefined : "Press or drag to play from another beat"}>
            <div className="beat-ruler" aria-hidden>{Array.from({ length: span }, (_, i) => <span key={i} className={i % 4 ? undefined : "bar-start"}>{span <= 32 || !(i % 4) ? i + 1 : ""}</span>)}</div>
          </div>
        </div>
        {shown.map((track) => (
          <TrackRows key={track.key} work={work} track={track} current={track === current} open={open[track.key] ?? track === current} onOpen={(next) => useBench.setState({ open: { ...open, [track.key]: next } })} block={block} bpm={bpm} />
        ))}
        {selection.length > 0 && !current && <NewTrack work={work} lights={selection} />}
        {!step && selection.length > 0 && !current && <InScene lights={selection} />}
        {!selection.length && !tracks.length && <p className="hint start-here">1. Select lights on the stage. They get a track of their own.<br />2. Press an effect in the library. It goes on the right row by itself.<br />3. Drag the ends of a block to change its length, and the round handles to fade it.</p>}
        <Playhead span={span} />
      </div>
      {zones && selection.length > 0 && <ZonePicker project={work.project} track={current} lights={selection} at={zones} onClose={() => useBench.setState({ zones: null })} />}
    </div>
  );
}
