import { invoke } from "@tauri-apps/api/core";
import { Dices, Plus, Sparkles, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { START_BPM } from "../effects/parts";
import { fromHex, type Rgb, toHex } from "../effects/shapes";
import { FolderButton, NumberField, TextField, useClosed } from "../fields";
import { attempt, useApp } from "../store";
import type { Palette, Project, Timeline } from "../types";
import { beatLater, faster, findTempo, setTempo } from "../tempo";
import { showPanel } from "../workspace";
import { wholeLights } from "../zones";
import "./autoscript.css";
import { Music } from "./Music";
import { Stage } from "./Stage";
import type { Along, Choices, Energy, Plan, Preview, Scheme, Song } from "./types";
import { count, leftOut, summary } from "./words";

const ENERGIES: [Energy, string, string][] = [
  ["calm", "Calm", "Slow colors and soft movement"], ["groove", "Groove", "Waves and color changes on the beat"],
  ["build", "Build-up", "Gets faster and brighter for four bars, then dark for one beat"],
  ["drop", "Drop", "Bursts of strobes, blinder hits and moving heads that jump, for the first four bars after a build-up"],
  ["peak", "Peak", "Pulses, chases and fast movement"], ["strobe", "Strobe", "The whole stage flashes until you stop it"],
];
/** The usual advice for events with an audience. */
const SAFE_LIMIT = 4;
const LIMITS = [3, 15] as const;
/** Fast flashing can be harmful to look at on a screen too, so the preview never flashes more often in a second. */
const PREVIEW_LIMIT = 3;
/** For looks that are in the show already, which can flash at any speed. */
const SLOW = 0.2;
const FIRST = ["Ocean", "Sunset", "Neon", "Fire"];
const MOST_SEEDS = 9999;
const MOST_COLOURS = 6;
const NONE: never[] = [];
const BARS = [4, 8, 16];

interface State extends Omit<Choices, "fixtures" | "schemes"> {
  /** Only the selected lights. */
  selected: boolean;
  /** Names of the ready-made schemes, and IDs of the user's palettes. */
  schemes: string[];
  palettes: number[];
  own: Scheme[];
  song: Song | null;
}

/** Kept while the panel is closed. */
const useChoices = create<State>(() => ({ seed: 1, selected: false, energies: ["calm", "groove", "build", "drop", "peak"], loops: true, strobeLimit: SAFE_LIMIT, schemes: FIRST, palettes: [], own: [], song: null }));
const change = useChoices.setState;

const toggle = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((other) => other !== item) : [...list, item]);
const codes = (colours: Rgb[]) => colours.map(toHex).join();

function useSchemes() {
  const [schemes, setSchemes] = useState<Scheme[]>(NONE);
  useEffect(() => void attempt(async () => setSchemes(await invoke<Scheme[]>("autoscript_schemes"))), []);
  return schemes;
}

/** What a command would add. It is asked again whenever the choices or the show change. */
function useAnswer<A extends object, T>(command: string, args: A | null) {
  const project = useApp((s) => s.show?.project);
  const [result, setResult] = useState<{ key: string; args: A; value: T | null; error: string | null } | null>(null);
  const key = JSON.stringify(args);
  useEffect(() => {
    let current = true;
    const sent: A | null = JSON.parse(key);
    const timer = setTimeout(() => {
      if (!sent) return setResult(null);
      invoke<T>(command, { ...sent } as Record<string, unknown>).then(
        (value) => { if (current) setResult({ key, args: sent, value, error: null }); },
        (error) => { if (current) setResult({ key, args: sent, value: null, error: String(error) }); },
      );
    }, 100);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [command, key, project]);
  // An older answer stays on the screen until the new one is there.
  return { ...result, isNew: result?.key === key };
}

function Swatches({ colours }: { colours: Rgb[] }) {
  return <i>{colours.map((c, i) => <b key={i} style={{ background: toHex(c) }} />)}</i>;
}

function OwnScheme({ scheme, onChange, onDelete }: { scheme: Scheme; onChange: (scheme: Scheme) => void; onDelete: () => void }) {
  const { name, colours } = scheme;
  return (
    <div className="own-scheme">
      <TextField label="Scheme name" value={name} onChange={(name) => onChange({ ...scheme, name })} />
      {colours.map((colour, i) => (
        <span key={i}>
          <input type="color" aria-label={`Color ${i + 1}`} value={toHex(colour)} onChange={(e) => onChange({ ...scheme, colours: colours.with(i, fromHex(e.target.value)) })} />
          {colours.length > 1 && <button aria-label={`Remove color ${i + 1}`} title="Remove" onClick={() => onChange({ ...scheme, colours: colours.toSpliced(i, 1) })}><X size={11} /></button>}
        </span>
      ))}
      <button disabled={colours.length >= MOST_COLOURS} aria-label="Add a color" title="Add a color" onClick={() => onChange({ ...scheme, colours: [...colours, [1, 1, 1]] })}><Plus size={13} /></button>
      <button aria-label={`Delete ${name}`} title="Delete" onClick={onDelete}><Trash2 size={13} /></button>
    </div>
  );
}

function MusicSettings({ timelines, song }: { timelines: Timeline[]; song: Song | null }) {
  const update = (part: Partial<Song>) => song && change({ song: { ...song, ...part } });
  const timeline = timelines.find((t) => t.id === song?.timeline);
  const [listening, setListening] = useState(false);
  return (
    <>
      <h3>Along a song</h3>
      {timelines.length > 0 ? (
        <div className="bar">
          <button aria-pressed={!song} onClick={() => change({ song: null })}>Off</button>
          {timelines.map((t) => (
            <button key={t.id} aria-pressed={song?.timeline === t.id} title="Places the looks along the music on this timeline"
              onClick={() => change({ song: { bars: 8, inShow: false, ...song, timeline: t.id, energies: {} } })}>{t.name}</button>
          ))}
        </div>
      ) : (
        <div className="bar">
          <span className="hint">Hertz can place the looks along a song. Add a sound file to a timeline first.</span>
          <button onClick={() => showPanel("timeline")}>Show the timeline</button>
        </div>
      )}
      {song && timeline && (
        <>
          <div className="bar">
            <button aria-pressed={!song.inShow} onClick={() => update({ inShow: false })}>New looks</button>
            <button aria-pressed={song.inShow} title="Uses looks from Autoscript that you added before, with your changes" onClick={() => update({ inShow: true })}>Looks in the show</button>
          </div>
          <div className="bar">
            <span className="hint">Change the look every</span>
            {BARS.map((bars) => <button key={bars} aria-pressed={song.bars === bars} onClick={() => update({ bars })}>{bars} bars</button>)}
          </div>
          <div className="bar song-tempo">
            <NumberField label="Beats per minute" min={1} max={360} value={timeline.bpm} onChange={(bpm) => setTempo(timeline, { bpm, firstBeatMs: timeline.firstBeatMs })} />
            <span className="hint">BPM</span>
            <button title="Half the tempo" onClick={() => setTempo(timeline, faster(timeline, 1 / 2))}>½</button>
            <button title="Double the tempo" onClick={() => setTempo(timeline, faster(timeline, 2))}>×2</button>
            <button title="Moves the start of every bar, for when looks change on the wrong beat" onClick={() => setTempo(timeline, beatLater(timeline))}>One beat later</button>
            <button disabled={listening} onClick={async () => { setListening(true); await findTempo(timeline); setListening(false); }}>{listening ? "Listening" : "Find tempo"}</button>
          </div>
          <span className="hint">Looks change on the bars of the timeline, so the tempo has to fit the song.</span>
        </>
      )}
    </>
  );
}

function Settings({ schemes, palettes, selection, timelines, song }: { schemes: Scheme[]; palettes: Palette[]; selection: number; timelines: Timeline[]; song: Song | null }) {
  const state = useChoices();
  const { seed, selected, energies, loops, strobeLimit, own } = state;
  const setOwn = (index: number, scheme: Scheme) => change({ own: own.with(index, scheme) });
  return (
    <div className="settings">
      <h3>Lights</h3>
      <div className="bar">
        <button aria-pressed={!selected} onClick={() => change({ selected: false })}>All lights</button>
        <button aria-pressed={selected} title="Select lights on the stage view first" onClick={() => change({ selected: true })}>Selected ({selection})</button>
      </div>
      <MusicSettings timelines={timelines} song={song} />
      <h3>Color schemes</h3>
      <div className="schemes">
        {schemes.map((s) => (
          <button key={s.name} aria-pressed={state.schemes.includes(s.name)} onClick={() => change({ schemes: toggle(state.schemes, s.name) })}><Swatches colours={s.colours} /><span>{s.name}</span></button>
        ))}
      </div>
      {palettes.length > 0 && (
        <>
          <h3>Your palettes</h3>
          <div className="schemes">
            {palettes.map((p) => (
              <button key={p.id} aria-pressed={state.palettes.includes(p.id)} onClick={() => change({ palettes: toggle(state.palettes, p.id) })}><Swatches colours={p.colours} /><span>{p.name}</span></button>
            ))}
          </div>
        </>
      )}
      {own.map((scheme, i) => <OwnScheme key={i} scheme={scheme} onChange={(s) => setOwn(i, s)} onDelete={() => change({ own: own.toSpliced(i, 1) })} />)}
      <div className="bar">
        <button onClick={() => change({ own: [...own, { name: `My colors ${own.length + 1}`, colours: [[1, 0, 0], [0, 0, 1]] }] })}><Plus size={13} /> Own colors</button>
      </div>
      <h3>Looks</h3>
      <div className="bar">
        {ENERGIES.map(([energy, label, title]) => (
          <button key={energy} aria-pressed={energies.includes(energy)} title={title} onClick={() => change({ energies: toggle(energies, energy) })}>{label}</button>
        ))}
      </div>
      <label className="check" title="Movements and dimmer effects without a color, to play on top of any scene">
        <input type="checkbox" checked={loops} onChange={(e) => change({ loops: e.target.checked })} />Loops to play on top of other scenes
      </label>
      <div className="bar strobe-limit">
        <span>Strobe limit</span>
        <NumberField label="Strobe limit in flashes per second" value={strobeLimit} min={LIMITS[0]} max={LIMITS[1]} onChange={(value) => change({ strobeLimit: value })} />
        <span className="hint">flashes per second</span>
      </div>
      <span className={strobeLimit > SAFE_LIMIT ? "hint warning" : "hint"}>{strobeLimit > SAFE_LIMIT
        ? "Faster than the usual advice for an audience. This can trigger seizures in people with photosensitive epilepsy, so warn them at the door."
        : "Fast flashing can trigger seizures. Four per second or slower is the usual advice for an audience."}</span>
      <h3>Variation</h3>
      <div className="bar">
        <NumberField label="Variation" value={seed} min={1} max={MOST_SEEDS} onChange={(value) => change({ seed: Math.round(value) })} />
        <button title="Tries other patterns, directions and movements" onClick={() => change({ seed: 1 + Math.floor(Math.random() * MOST_SEEDS) })}><Dices size={14} /> Another one</button>
      </div>
    </div>
  );
}

export function Autoscript() {
  const project = useApp((s) => s.show?.project);
  const selected = useApp((s) => s.selection);
  const selection = wholeLights(selected);
  const liveBpm = useApp((s) => Math.round(s.live?.beats.find((b) => b.master === 0)?.bpm ?? START_BPM));
  const ready = useSchemes();
  const state = useChoices();
  const { isClosed, toggle: toggleFolder } = useClosed();
  const [open, setOpen] = useState<string | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [added, setAdded] = useState<{ text: string; song: Song | null; isThere: (project: Project) => boolean } | null>(null);
  const [adding, setAdding] = useState(false);

  const known = new Set(ready.map((s) => codes(s.colours)));
  const palettes = (project?.palettes ?? NONE).filter((p) => !known.has(codes(p.colours)));
  const timelines = (project?.timelines ?? NONE).filter((t) => t.clips.some((clip) => clip.content.type === "audio"));
  // The timeline or its sound may be gone.
  const timeline = timelines.find((t) => t.id === state.song?.timeline);
  const song = timeline ? state.song : null;
  const bpm = timeline?.bpm ?? liveBpm;
  const waiting = state.selected && !selection.length && !song?.inShow;
  const choices: Choices = {
    seed: state.seed, energies: state.energies, loops: state.loops, strobeLimit: state.strobeLimit, fixtures: state.selected ? selection : NONE,
    schemes: waiting ? NONE : [...ready.filter((s) => state.schemes.includes(s.name)), ...palettes.filter((p) => state.palettes.includes(p.id)), ...state.own]
      .map(({ name, colours }) => ({ name, colours })),
  };
  const result = useAnswer<{ choices: Choices }, Plan>("autoscript_plan", { choices });
  const music = useAnswer<{ choices: Choices; song: Song }, Along>("autoscript_song", song && !waiting ? { choices, song } : null);
  const plan = waiting ? null : result.value;
  const scenes = (song?.inShow ? plan?.inShow.filter((s) => s.energy && state.energies.includes(s.energy)) : plan?.scenes) ?? NONE;
  const look = scenes.find((s) => s.name === open) ?? scenes[0];
  const along = song && !waiting ? music.value : null;
  const flashes = ["strobe", "drop", "build"].includes(look?.energy ?? "") || (look?.name.startsWith("Strobe") ?? false);
  const speed = !flashes ? 1 : song?.inShow ? SLOW : PREVIEW_LIMIT / state.strobeLimit;

  useEffect(() => {
    if (!result.value || !result.args || !look) return setPreview(null);
    let current = true;
    invoke<Preview>("autoscript_preview", { choices: result.args.choices, scene: look.scene, bpm })
      // The show may have changed in the meantime. A new plan is then on its way.
      .then((made) => { if (current) setPreview(made); }, () => { if (current) setPreview(null); });
    return () => { current = false; };
  }, [result.value, look?.scene, bpm]);

  if (!project) return null;
  const folders = [...new Set(scenes.map((s) => s.folder))].map((folder) => [folder, scenes.filter((s) => s.folder === folder)] as const);
  const isNew = added?.isThere(project) ?? false;
  const canAdd = scenes.length > 0 && !adding && (!song || (along !== null && music.isNew));
  const what = plan && [
    !song?.inShow && summary(plan), along && timeline && `${count(along.clips.length, "clip")} on “${timeline.name}”`,
  ].filter(Boolean).join(", and ");
  const add = () => attempt(async () => {
    const first = scenes[0]?.scene;
    const args = song ? music.args : result.args;
    if (!args || !what) return;
    setAdding(true);
    try {
      await invoke("autoscript_add", { ...args });
      const lanes = timeline?.lanes.length ?? 0;
      setAdded({
        text: what, song,
        isThere: (p) => (song ? (p.timelines.find((t) => t.id === song.timeline)?.lanes.length ?? 0) > lanes : p.scenes.some((s) => s.id === first)),
      });
    } finally {
      setAdding(false);
    }
  });
  const problem = !project.fixtures.length ? "Add lights and place them on the stage view first. Hertz then makes looks that fit them."
    : waiting ? "Select lights on the stage view, or use all lights." : result.error ?? (!plan || scenes.length ? music.error
      : song?.inShow ? "There are no looks from Autoscript with this energy in the show yet. Use new looks instead." : "Choose a color scheme and at least one kind of look.");

  return (
    <div className="autoscript-panel"><div className="panel autoscript">
      <Settings schemes={ready} palettes={palettes} selection={selection.length} timelines={timelines} song={song} />
      <div className="result">
        <div className="stage-preview">
          <Stage preview={problem ? null : preview} speed={speed} />
          <span className="hint">{problem ?? (look && `${look.name}${speed < 1 ? ", slower than on the lights" : ""}`)}</span>
        </div>
        {song && along && (
          <Music along={along} looks={scenes} shown={look} chosen={song.energies} onShow={(s) => setOpen(s.name)} onChoose={(part, energy) => {
            const { [part]: _, ...others } = song.energies;
            change({ song: { ...song, energies: energy ? { ...others, [part]: energy } : others } });
          }} />
        )}
        <div className="bar">
          <button className="primary" disabled={!canAdd} onClick={add}><Sparkles size={14} /> {isNew ? "Add these too" : song ? "Add to the timeline" : "Add to the show"}</button>
          <span className="hint">{song && !along && !problem ? "Listening to the song" : what && scenes.length > 0 && `Adds ${what}. ${plan && !song?.inShow ? leftOut(plan, project.fixtures) : ""}`}</span>
        </div>
        {isNew && added && (
          <div className="bar added" role="status">
            <span>Added {added.text}. One undo takes all of it away.</span>
            {added.song
              ? <button onClick={() => { useApp.setState({ timeline: added.song!.timeline }); showPanel("timeline"); }}>Show the timeline</button>
              : <button onClick={() => showPanel("scenes")}>Show the scenes</button>}
            <button aria-label="Close" title="Close" onClick={() => setAdded(null)}><X size={13} /></button>
          </div>
        )}
      </div>
      <div className="looks">
        {folders.map(([folder, inside]) => (
          <section key={folder}>
            <FolderButton name={folder} count={inside.length} closed={isClosed(folder)} onClick={() => toggleFolder(folder)} />
            {!isClosed(folder) && <div>
              {inside.map((s) => (
                <button key={s.scene} aria-pressed={s === look} onClick={() => setOpen(s.name)}>{s.name.startsWith(`${folder} `) ? s.name.slice(folder.length + 1) : s.name}</button>
              ))}
            </div>}
          </section>
        ))}
      </div>
    </div></div>
  );
}
