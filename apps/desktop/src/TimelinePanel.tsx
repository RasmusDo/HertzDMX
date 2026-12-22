import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Pause, Play, Plus, SkipBack, Square } from "lucide-react";
import { type DragEvent, type KeyboardEvent, type MouseEvent, type PointerEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ClipDetails } from "./ClipDetails";
import { ClipView, followPointer, LANE_HEIGHT } from "./ClipView";
import { type ContextItem, openContextMenu } from "./ContextMenu";
import { NumberField, TextField, TimeField } from "./fields";
import { Menu } from "./Menu";
import { SoundDialog } from "./SoundDialog";
import { attempt, send, useApp } from "./store";
import { beatLater, faster, findTempo, hearBeat, setTempo, tempoOf } from "./tempo";
import {
  barAndBeat, beatMs, BEATS_PER_BAR, clock, type CurveName, endOf, fadeClip, lengthOf, moveClips, SCENE_DRAG, sceneLength, snap, ticks, trimClip,
} from "./timeline";
import type { AddedSound, Clip, ClipContent, Lane, MediaFile, Project, Timeline, TimelineSettings } from "./types";
import { showPanel } from "./workspace";

const HEAD = 150;
const RULER = 24;
/** How close to an edge the pointer has to be, in pixels, to snap to it. */
const REACH = 8;
/** Pixels per second. */
const [FARTHEST, CLOSEST] = [0.2, 500];
const GRIDS: [string, number | null][] = [["Off", null], ["1/4 beat", 0.25], ["1/2 beat", 0.5], ["Beat", 1], ["Bar", BEATS_PER_BAR]];
const SOUND_FILES = [{ name: "Sound", extensions: ["mp3", "wav", "flac", "ogg", "m4a", "aac", "aif", "aiff"] }];

/** Stays after a change of timeline, so clips can be copied from one to another. */
let copied: Clip[] = [];

const runOf = (id: number) => useApp.getState().live?.timelines.find((t) => t.timeline === id && !t.fadingOut);
const newTimeline = (count: number) => send({ type: "createTimeline", name: `Timeline ${count + 1}` });

export function TimelinePanel() {
  const project = useApp((s) => s.show?.project);
  const chosen = useApp((s) => s.timeline);
  if (!project) return null;
  const timeline = project.timelines.find((t) => t.id === chosen) ?? project.timelines[0];
  if (!timeline) {
    return (
      <div className="panel">
        <p className="hint">A timeline plays scenes along music. Lights and sound stay together, wherever you start it.</p>
        <div className="bar"><button className="primary" onClick={() => newTimeline(0)}><Plus size={13} /> New timeline</button></div>
      </div>
    );
  }
  return <Editor key={timeline.id} timeline={timeline} project={project} />;
}

function Editor({ timeline, project }: { timeline: Timeline; project: Project }) {
  const { id, bpm, firstBeatMs } = timeline;
  const [pickedIds, setPicked] = useState<number[]>([]);
  /** Where playback starts from, while the timeline is not running. */
  const [cursor, setCursor] = useState(0);
  const [grid, setGrid] = useState<number | null>(1);
  const [zoom, setZoom] = useState(40);
  const [curve, setCurve] = useState<CurveName | null>(null);
  /** Clips as they are being dragged. They stay until the engine has answered. */
  const [draft, setDraft] = useState<{ clips: Clip[]; sent: boolean } | null>(null);
  const [soundOpen, setSoundOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const [view, setView] = useState({ left: 0, width: 1000 });
  const scroll = useRef<HTMLDivElement>(null);
  /** The time that stays in place on the screen while zooming. */
  const anchor = useRef<{ ms: number; x: number } | null>(null);
  const soundError = useApp((s) => s.sound.error);
  const state = useApp((s) => {
    const run = s.live?.timelines.find((t) => t.timeline === id && !t.fadingOut);
    return run ? (run.paused ? "paused" : "playing") : "stopped";
  });

  const pxPerMs = zoom / 1000;
  const lanes = timeline.lanes.map((lane) => lane.id);
  const clips = useMemo(() => {
    const changed = new Map(draft?.clips.map((clip) => [clip.id, clip]));
    return timeline.clips.map((clip) => changed.get(clip.id) ?? clip);
  }, [timeline, draft]);
  const picked = clips.filter((clip) => pickedIds.includes(clip.id));

  useEffect(() => setDraft((old) => (old?.sent ? null : old)), [timeline]);
  useEffect(() => {
    if (!draft?.sent) return;
    // After an error there is no answer, so the clips go back.
    const timer = setTimeout(() => setDraft(null), 1000);
    return () => clearTimeout(timer);
  }, [draft]);

  const measure = () => {
    const area = scroll.current;
    if (area) setView({ left: area.scrollLeft, width: Math.max(0, area.clientWidth - HEAD) });
  };
  useEffect(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(scroll.current!);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    if (anchor.current) scroll.current!.scrollLeft = anchor.current.ms * pxPerMs - anchor.current.x;
    anchor.current = null;
    measure();
  }, [pxPerMs]);
  const zoomTo = (next: number, x = view.width / 2) => {
    anchor.current = { ms: (scroll.current!.scrollLeft + x) / pxPerMs, x };
    setZoom(Math.min(CLOSEST, Math.max(FARTHEST, next)));
  };
  const zoomRef = useRef(zoomTo);
  zoomRef.current = zoomTo;
  const zoomNow = useRef(zoom);
  zoomNow.current = zoom;
  useEffect(() => {
    const area = scroll.current!;
    // React listens passively, which would let the page scroll as well.
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      zoomRef.current(zoomNow.current * Math.exp(-event.deltaY / 400), Math.max(0, event.clientX - area.getBoundingClientRect().left - HEAD));
    };
    area.addEventListener("wheel", wheel, { passive: false });
    return () => area.removeEventListener("wheel", wheel);
  }, []);
  const fit = () => {
    const length = lengthOf(timeline);
    if (!length) return;
    anchor.current = { ms: 0, x: 0 };
    setZoom(Math.min(CLOSEST, Math.max(FARTHEST, ((view.width - 20) / length) * 1000)));
    scroll.current!.scrollLeft = 0;
  };

  const position = () => runOf(id)?.positionMs ?? cursor;
  const seek = (ms: number) => {
    setCursor(ms);
    if (runOf(id)) send({ type: "seekTimeline", timeline: id, positionMs: ms });
  };
  const toStart = () => {
    seek(0);
    scroll.current!.scrollLeft = 0;
  };
  const playOrPause = () => {
    const run = runOf(id);
    if (run && !run.paused) send({ type: "pauseTimeline" });
    else if (run) send({ type: "playTimeline", timeline: id });
    else send({ type: "playTimeline", timeline: id, fromMs: cursor < lengthOf(timeline) ? cursor : 0 });
  };
  const change = (part: Partial<TimelineSettings>) => {
    const { name, loop, fadeOut } = timeline;
    send({ type: "setTimelineSettings", timeline: id, settings: { name, bpm, firstBeatMs, loop, fadeOut, ...part } });
  };
  const save = (changed: Clip[], media?: MediaFile[]) => {
    if (changed.some((clip) => clip.id)) setDraft({ clips: changed, sent: true });
    send({ type: "saveClips", timeline: id, clips: changed, media });
  };
  const place = (ms: number, without: number[] = [], reach = REACH / pxPerMs) => {
    const others = clips.filter((clip) => !without.includes(clip.id));
    return snap(ms, grid, [0, position(), ...others.flatMap((clip) => [clip.startMs, endOf(clip)])], reach, bpm, firstBeatMs);
  };

  const grab = (event: PointerEvent, clip: Clip, edge: "start" | "end" | null) => {
    event.stopPropagation();
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      return setPicked(pickedIds.includes(clip.id) ? pickedIds.filter((other) => other !== clip.id) : [...pickedIds, clip.id]);
    }
    const together = pickedIds.includes(clip.id) && !edge ? picked : [clip];
    const ids = together.map((c) => c.id);
    setPicked(ids);
    let moved: Clip[] | null = null;
    followPointer(event, (dx, dy, e) => {
      // A click with a slightly unsteady hand is not a move.
      if (!moved && Math.hypot(dx, dy) < 4) return;
      const by = dx / pxPerMs;
      const near = (ms: number) => (e.altKey ? ms : place(ms, ids));
      if (edge) {
        moved = [trimClip(clip, edge, near((edge === "start" ? clip.startMs : endOf(clip)) + by))];
      } else {
        moved = moveClips(together, near(Math.max(0, clip.startMs + by)) - clip.startMs, Math.round(dy / LANE_HEIGHT), lanes);
      }
      setDraft({ clips: moved, sent: false });
    }, (kept) => {
      if (kept && moved) save(moved);
      else setDraft(null);
      // A press on one of several picked clips picks only that one, unless it was a drag.
      if (kept && !moved) setPicked([clip.id]);
    });
  };

  const scrub = (event: PointerEvent) => {
    if (event.button !== 0) return;
    const start = (event.clientX - event.currentTarget.getBoundingClientRect().left) / pxPerMs;
    const go = (ms: number, exact: boolean) => seek(Math.max(0, exact || grid === null ? ms : snap(ms, grid, [], 0, bpm, firstBeatMs)));
    go(start, event.altKey);
    followPointer(event, (dx, _, e) => go(start + dx / pxPerMs, e.altKey), () => {});
  };

  const addScene = (scene: number, startMs = position(), lane?: number) => {
    const found = project.scenes.find((s) => s.id === scene);
    if (!found) return;
    const used = new Set(timeline.clips.filter((c) => c.content.type === "audio").map((c) => c.lane));
    const to = lane ?? picked[0]?.lane ?? timeline.lanes.find((l) => !used.has(l.id) && l.name !== "Audio")?.id ?? lanes[0];
    if (to === undefined) return;
    const lengthMs = sceneLength(found, bpm);
    save([{ id: 0, lane: to, startMs, lengthMs, offsetMs: 0, content: { type: "scene", scene, timing: [], opacity: [], speed: [] } }]);
    // The next one goes right after it.
    if (!runOf(id)) setCursor(startMs + lengthMs);
  };
  const addSound = () => attempt(async () => {
    const path = await open({ filters: SOUND_FILES });
    if (!path) return;
    setAdding(true);
    try {
      const { media, durationMs } = await invoke<AddedSound>("import_sound", { path });
      const lane = timeline.lanes.find((l) => l.name === "Audio") ?? timeline.lanes.at(-1);
      if (!lane) return;
      const content: ClipContent = { type: "audio", media: media.id, volume: [] };
      const clip: Clip = { id: 0, lane: lane.id, startMs: cursor, lengthMs: durationMs, offsetMs: 0, content };
      // The first sound sets the tempo. Later ones must not move what is already in place.
      const beat = timeline.clips.length ? null : await hearBeat(media.id).catch(() => null);
      if (beat) setTempo(timeline, tempoOf(clip, beat));
      send({ type: "saveClips", timeline: id, clips: [clip], media: [media] });
    } finally {
      setAdding(false);
    }
  });
  const drop = (event: DragEvent, lane: number) => {
    const scene = Number(event.dataTransfer.getData(SCENE_DRAG));
    if (!scene) return;
    event.preventDefault();
    addScene(scene, place((event.clientX - event.currentTarget.getBoundingClientRect().left) / pxPerMs), lane);
  };

  const remove = (ids = pickedIds) => { if (ids.length) send({ type: "deleteClips", timeline: id, clips: ids }); };
  const split = (ids = pickedIds) => {
    const atMs = position();
    const under = clips.filter((clip) => clip.startMs < atMs && endOf(clip) > atMs && (!ids.length || ids.includes(clip.id)));
    if (under.length) send({ type: "splitClips", timeline: id, clips: under.map((clip) => clip.id), atMs });
  };
  const paste = (from: Clip[], atMs: number) => {
    if (!from.length) return;
    const first = Math.min(...from.map((clip) => clip.startMs));
    // A copy from another timeline or project may miss its lane, scene or sound here.
    const known = from.filter(({ content }) => (content.type === "scene" ? project.scenes.some((s) => s.id === content.scene) : project.media.some((m) => m.id === content.media)));
    const lane = (wanted: number) => (lanes.includes(wanted) ? wanted : lanes[0]!);
    if (known.length && lanes.length) save(known.map((clip) => ({ ...clip, id: 0, lane: lane(clip.lane), startMs: clip.startMs - first + atMs })));
  };
  const repeat = (from: Clip[]) => paste(from, Math.max(...from.map(endOf)));

  const onKeyDown = (event: KeyboardEvent) => {
    const target = event.target as HTMLElement;
    if (target.closest("dialog") || target.matches("input:not([type=range]), select, textarea")) return;
    const { mappings } = useApp.getState().show!.project.controls;
    // A key that is mapped to something in the show keeps that job.
    if (mappings.some((m) => m.control.type === "key" && m.control.code === event.code)) return;
    const key = event.key.toLowerCase();
    if (event.ctrlKey || event.metaKey) {
      if (key === "a") setPicked(clips.map((clip) => clip.id));
      else if (key === "c") copied = picked;
      else if (key === "x") { copied = picked; remove(); }
      else if (key === "v") paste(copied, position());
      else if (key === "d") { if (picked.length) repeat(picked); }
      else return;
    } else if (key === " ") {
      // A focused button is pressed instead.
      if (target.matches("button")) return;
      playOrPause();
    } else if (key === "delete" || key === "backspace") remove();
    else if (key === "escape") setPicked([]);
    else if (key === "home") toStart();
    else if (key === "s") split();
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const clipMenu = (event: MouseEvent, clip: Clip) => {
    const ids = pickedIds.includes(clip.id) ? pickedIds : [clip.id];
    setPicked(ids);
    const these = clips.filter((c) => ids.includes(c.id));
    const atMs = position();
    const bar = BEATS_PER_BAR * beatMs(bpm);
    const { content } = clip;
    const items: ContextItem[] = [
      { label: "Split at the playhead", shortcut: "S", disabled: !these.some((c) => c.startMs < atMs && endOf(c) > atMs), run: () => split(ids) },
      { label: "Repeat after itself", shortcut: "Ctrl+D", run: () => repeat(these) },
      { label: "Copy", shortcut: "Ctrl+C", run: () => { copied = these; } },
      null,
      { label: "Fade in over a bar", run: () => save(these.map((c) => fadeClip(c, "in", bar))) },
      { label: "Fade out over a bar", run: () => save(these.map((c) => fadeClip(c, "out", bar))) },
      { label: content.type === "scene" ? "Edit brightness curve" : "Edit volume curve", run: () => setCurve("level") },
    ];
    if (content.type === "scene") {
      items.push({ label: "Edit effect speed curve", run: () => setCurve("speed") }, null,
        { label: "Open scene", run: () => { useApp.setState({ scene: content.scene }); showPanel("scene"); } });
    }
    openContextMenu(event, [...items, null, { label: "Delete", shortcut: "Delete", danger: true, run: () => remove(ids) }]);
  };

  const length = lengthOf(timeline);
  // Room to add more after the last clip.
  const width = Math.max(view.width, (length + 30_000) * pxPerMs, view.left + view.width);
  const lines = ticks(view.left / pxPerMs, (view.left + view.width) / pxPerMs, pxPerMs, bpm, firstBeatMs);
  const one = picked.length === 1 ? picked[0] : undefined;

  return (
    <div className="timeline" tabIndex={-1} onKeyDown={onKeyDown}>
      <div className="bar">
        <select aria-label="Timeline" value={id} onChange={(e) => useApp.setState({ timeline: Number(e.target.value) })}>
          {project.timelines.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
        </select>
        <Menu label="Edit" items={[
          { label: "New", run: () => newTimeline(project.timelines.length) },
          { label: "Duplicate", run: () => send({ type: "duplicateTimeline", timeline: id, name: `${timeline.name} copy` }) },
          { label: "Add lane", run: () => send({ type: "saveLane", timeline: id, lane: { id: 0, name: `Lane ${lanes.length + 1}`, muted: false }, to: 0 }) },
          { label: "Find the tempo from the sound", disabled: !timeline.clips.some((clip) => clip.content.type === "audio"), run: () => void findTempo(timeline, one) },
          { label: "Half the tempo", run: () => setTempo(timeline, faster(timeline, 1 / 2)) },
          { label: "Double the tempo", run: () => setTempo(timeline, faster(timeline, 2)) },
          { label: "Start the bars one beat later", run: () => setTempo(timeline, beatLater(timeline)) },
          { label: "First beat at the playhead", run: () => change({ firstBeatMs: position() }) },
          { label: "Sound settings", run: () => setSoundOpen(true) },
          { label: "Delete timeline", danger: true, run: () => send({ type: "deleteTimeline", timeline: id }) },
        ]} />
        <div className="joined">
          <button aria-label="Go to the start" title="Go to the start" onClick={toStart}><SkipBack size={13} /></button>
          <button className="primary" title="Space" disabled={!timeline.clips.length} onClick={playOrPause}>
            {state === "playing" ? <Pause size={13} /> : <Play size={13} />} {state === "playing" ? "Pause" : "Play"}
          </button>
          <button disabled={state === "stopped"} title="Fades the lights out" onClick={() => send({ type: "stopTimeline" })}><Square size={13} /> Stop</button>
        </div>
        <Position timeline={timeline} cursor={cursor} />
        <select aria-label="Add a scene" value="" disabled={!project.scenes.length} title="Adds a scene at the playhead. Scenes can also be dragged here from the scene list."
          onChange={(e) => addScene(Number(e.target.value))}>
          <option value="">Add scene</option>
          {project.scenes.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
        </select>
        <button disabled={adding} onClick={() => void addSound()}><Plus size={13} /> {adding ? "Adding sound" : "Add sound"}</button>
      </div>
      <div className="bar">
        <TextField label="Timeline name" value={timeline.name} onChange={(name) => change({ name })} />
        <NumberField label="Beats per minute" min={1} max={360} value={bpm} onChange={(next) => change({ bpm: next })} />
        <span className="hint">BPM</span>
        <TapTempo position={position} onTempo={change} />
        <label className="check"><input type="checkbox" checked={timeline.loop} onChange={(e) => change({ loop: e.target.checked })} />Loop</label>
        <span className="hint">Fade out</span>
        <TimeField label="Fade out" value={timeline.fadeOut} onChange={(fadeOut) => change({ fadeOut })} />
        <span className="hint">Snap</span>
        <select aria-label="Snap" title="Hold Alt while dragging to place freely" value={String(grid)} onChange={(e) => setGrid(e.target.value === "null" ? null : Number(e.target.value))}>
          {GRIDS.map(([name, beats]) => <option key={name} value={String(beats)}>{name}</option>)}
        </select>
        <span className="hint">Curves</span>
        <select aria-label="Curves" title="Double-click a clip to add a point" value={curve ?? ""} onChange={(e) => setCurve((e.target.value || null) as CurveName | null)}>
          <option value="">Hidden</option>
          <option value="level">Brightness and volume</option>
          <option value="speed">Effect speed</option>
        </select>
        <span className="hint">Zoom</span>
        <input type="range" aria-label="Zoom" title="Ctrl and the mouse wheel also zoom" min={Math.log(FARTHEST)} max={Math.log(CLOSEST)} step={0.01} value={Math.log(zoom)}
          onChange={(e) => zoomTo(Math.exp(e.target.valueAsNumber))} />
        <button disabled={!length} title="Shows the whole timeline" onClick={fit}>Fit</button>
      </div>
      {soundError && <p className="error" role="alert">{soundError} <button onClick={() => setSoundOpen(true)}>Sound settings</button></p>}
      <div className="timeline-body">
        <div className="timeline-scroll" ref={scroll} onScroll={measure}>
          <div className="timeline-content" style={{ width: HEAD + width, minHeight: RULER + lanes.length * LANE_HEIGHT }}>
            <div className="ruler" style={{ height: RULER }}>
              <span className="corner" style={{ width: HEAD }}>Bars</span>
              <div className="ruler-area" onPointerDown={scrub}>
                {lines.map((tick) => <i key={tick.ms} className={tick.bar ? "bar-line" : ""} style={{ left: tick.ms * pxPerMs }}>{tick.label}</i>)}
              </div>
            </div>
            {timeline.lanes.map((lane, row) => (
              <div key={lane.id} className={lane.muted ? "lane muted" : "lane"} style={{ height: LANE_HEIGHT }}>
                <LaneHead timeline={id} lane={lane} row={row} count={lanes.length} />
                <div className="lane-area" onDrop={(e) => drop(e, lane.id)}
                  onDragOver={(e) => { if (e.dataTransfer.types.includes(SCENE_DRAG)) { e.preventDefault(); e.dataTransfer.dropEffect = "copy"; } }}
                  onPointerDown={(e) => { if (e.button === 0) setPicked([]); }}
                  onContextMenu={(e) => {
                    const at = place((e.clientX - e.currentTarget.getBoundingClientRect().left) / pxPerMs);
                    openContextMenu(e, [
                      { label: "Paste here", disabled: !copied.length, run: () => paste(copied, at) },
                      { label: "Move the playhead here", run: () => seek(at) },
                    ]);
                  }}>
                  {lines.map((tick) => <i key={tick.ms} className={tick.bar ? "bar-line" : ""} style={{ left: tick.ms * pxPerMs }} />)}
                </div>
              </div>
            ))}
            <div className="clips" style={{ left: HEAD, top: RULER }}>
              {clips.map((clip) => (
                <ClipView key={clip.id} clip={clip} project={project} bpm={bpm} pxPerMs={pxPerMs} view={view} top={lanes.indexOf(clip.lane) * LANE_HEIGHT}
                  picked={pickedIds.includes(clip.id)} muted={timeline.lanes.some((l) => l.id === clip.lane && l.muted)} curve={curve}
                  onGrab={(event, edge) => grab(event, clip, edge)} onMenu={(event) => clipMenu(event, clip)}
                  onPreview={(changed) => setDraft(changed && { clips: [changed], sent: false })} onChange={(changed) => save([changed])} />
              ))}
            </div>
            <Playhead timeline={id} cursor={cursor} pxPerMs={pxPerMs} scroll={scroll} />
          </div>
          {!timeline.clips.length && <p className="hint empty">Add a sound file, then place scenes along it.</p>}
        </div>
        {one && <ClipDetails clip={one} project={project} onChange={(changed) => save([changed])} />}
      </div>
      {soundOpen && <SoundDialog onClose={() => setSoundOpen(false)} />}
    </div>
  );
}

function LaneHead({ timeline, lane, row, count }: { timeline: number; lane: Lane; row: number; count: number }) {
  const save = (part: Partial<Lane>) => send({ type: "saveLane", timeline, lane: { ...lane, ...part } });
  return (
    <div className="lane-head" style={{ width: HEAD }} onContextMenu={(event) => openContextMenu(event, [
      { label: lane.muted ? "Turn on" : "Mute", run: () => save({ muted: !lane.muted }) },
      { label: "Add lane above", run: () => send({ type: "saveLane", timeline, lane: { id: 0, name: `Lane ${count + 1}`, muted: false }, to: row }) },
      { label: "Move up", disabled: row === 0, run: () => send({ type: "moveLane", timeline, lane: lane.id, to: row - 1 }) },
      { label: "Move down", disabled: row === count - 1, run: () => send({ type: "moveLane", timeline, lane: lane.id, to: row + 1 }) },
      null,
      { label: "Delete lane and its clips", danger: true, run: () => send({ type: "deleteLane", timeline, lane: lane.id }) },
    ])}>
      <TextField label="Lane name" value={lane.name} onChange={(name) => save({ name })} />
      <button aria-pressed={lane.muted} title="Turns the lights and sound of this lane off" onClick={() => save({ muted: !lane.muted })}>Mute</button>
    </div>
  );
}

const usePosition = (timeline: number, cursor: number) => useApp((s) => s.live?.timelines.find((t) => t.timeline === timeline && !t.fadingOut)?.positionMs ?? cursor);

function Position({ timeline, cursor }: { timeline: Timeline; cursor: number }) {
  const ms = usePosition(timeline.id, cursor);
  return <output className="play-position" title="Time, then bar and beat">{clock(ms)}<span className="hint">{barAndBeat(ms, timeline.bpm, timeline.firstBeatMs)}</span></output>;
}

function Playhead({ timeline, cursor, pxPerMs, scroll }: { timeline: number; cursor: number; pxPerMs: number; scroll: React.RefObject<HTMLDivElement | null> }) {
  const ms = usePosition(timeline, cursor);
  const last = useRef({ ms, pxPerMs });
  const step = ms - last.current.ms;
  // Frames arrive 20 times a second. Gliding between them looks smooth, but a jump must not glide.
  const glides = step > 0 && step < 200 && last.current.pxPerMs === pxPerMs;
  useEffect(() => {
    const area = scroll.current;
    if (area && glides) {
      // Turns the page when the playhead leaves on the right.
      const [x, before] = [ms * pxPerMs - area.scrollLeft, last.current.ms * pxPerMs - area.scrollLeft];
      const visible = area.clientWidth - HEAD;
      if (x > visible && before <= visible) area.scrollLeft = ms * pxPerMs - 40;
    }
    last.current = { ms, pxPerMs };
  }, [ms, pxPerMs]);
  return <div className="playhead" style={{ transform: `translateX(${HEAD + ms * pxPerMs}px)`, transition: glides ? "transform 50ms linear" : "none" }} />;
}

/** Tapping along finds the tempo. The first tap marks the start of a bar. */
function TapTempo({ position, onTempo }: { position: () => number; onTempo: (settings: { bpm: number; firstBeatMs: number }) => void }) {
  const [taps, setTaps] = useState<{ at: number; ms: number }[]>([]);
  const latest = useRef(onTempo);
  latest.current = onTempo;
  useEffect(() => {
    if (!taps.length) return;
    // Saved once the tapping stops, so that it is one step to undo.
    const timer = setTimeout(() => {
      setTaps([]);
      const [first, last] = [taps[0]!, taps.at(-1)!];
      if (taps.length < 4) return;
      const bpm = Math.round((600_000 * (taps.length - 1)) / (last.at - first.at)) / 10;
      if (bpm >= 1 && bpm <= 360) latest.current({ bpm, firstBeatMs: first.ms % (BEATS_PER_BAR * beatMs(bpm)) });
    }, 1500);
    return () => clearTimeout(timer);
  }, [taps]);
  const tap = () => setTaps([...taps, { at: performance.now(), ms: position() }]);
  return (
    <button title="Play the music and press on each beat, starting on the first beat of a bar" onPointerDown={tap}
      onKeyDown={(e) => { if (!e.repeat && (e.key === "Enter" || e.key === " ")) tap(); }}>
      {taps.length ? `Tap ${taps.length}` : "Tap"}
    </button>
  );
}
