import { invoke } from "@tauri-apps/api/core";
import { Dices, Plus, Sparkles, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { create } from "zustand";
import { START_BPM } from "../effects/parts";
import { fromHex, type Rgb, toHex } from "../effects/shapes";
import { FolderButton, NumberField, TextField, useClosed } from "../fields";
import { attempt, useApp } from "../store";
import type { Palette } from "../types";
import { showPanel } from "../workspace";
import "./autoscript.css";
import { Stage } from "./Stage";
import type { Choices, Energy, Plan, Preview, Scheme } from "./types";
import { leftOut, summary } from "./words";

const ENERGIES: [Energy, string, string][] = [
  ["calm", "Calm", "Slow colors and soft movement"], ["groove", "Groove", "Waves and color changes on the beat"],
  ["peak", "Peak", "Pulses, chases and fast movement"], ["strobe", "Strobe", "Fast flashing, which can harm people with photosensitive epilepsy"],
];
const FIRST = ["Ocean", "Sunset", "Neon", "Fire"];
const MOST_SEEDS = 9999;
const MOST_COLOURS = 6;
const NONE: never[] = [];

interface State extends Omit<Choices, "fixtures" | "schemes"> {
  /** Only the selected lights. */
  selected: boolean;
  /** Names of the ready-made schemes, and IDs of the user's palettes. */
  schemes: string[];
  palettes: number[];
  own: Scheme[];
}

/** Kept while the panel is closed. */
const useChoices = create<State>(() => ({ seed: 1, selected: false, energies: ["calm", "groove", "peak"], loops: true, schemes: FIRST, palettes: [], own: [] }));
const change = useChoices.setState;

const toggle = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((other) => other !== item) : [...list, item]);
const codes = (colours: Rgb[]) => colours.map(toHex).join();

function useSchemes() {
  const [schemes, setSchemes] = useState<Scheme[]>(NONE);
  useEffect(() => void attempt(async () => setSchemes(await invoke<Scheme[]>("autoscript_schemes"))), []);
  return schemes;
}

/** What the choices would add. It is made again whenever they or the show change. */
function usePlan(choices: Choices) {
  const project = useApp((s) => s.show?.project);
  const [result, setResult] = useState<{ choices: Choices; plan: Plan | null; error: string | null } | null>(null);
  const key = JSON.stringify(choices);
  useEffect(() => {
    let current = true;
    const made: Choices = JSON.parse(key);
    const timer = setTimeout(() => {
      invoke<Plan>("autoscript_plan", { choices: made }).then(
        (plan) => { if (current) setResult({ choices: made, plan, error: null }); },
        (error) => { if (current) setResult({ choices: made, plan: null, error: String(error) }); },
      );
    }, 100);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [key, project]);
  return result;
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

function Settings({ schemes, palettes, selection }: { schemes: Scheme[]; palettes: Palette[]; selection: number }) {
  const state = useChoices();
  const { seed, selected, energies, loops, own } = state;
  const setOwn = (index: number, scheme: Scheme) => change({ own: own.with(index, scheme) });
  return (
    <div className="settings">
      <h3>Lights</h3>
      <div className="bar">
        <button aria-pressed={!selected} onClick={() => change({ selected: false })}>All lights</button>
        <button aria-pressed={selected} title="Select lights on the stage view first" onClick={() => change({ selected: true })}>Selected ({selection})</button>
      </div>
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
  const selection = useApp((s) => s.selection);
  const bpm = useApp((s) => Math.round(s.live?.beats.find((b) => b.master === 0)?.bpm ?? START_BPM));
  const ready = useSchemes();
  const state = useChoices();
  const { isClosed, toggle: toggleFolder } = useClosed();
  const [open, setOpen] = useState<string | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [added, setAdded] = useState<{ text: string; scene: number } | null>(null);
  const [adding, setAdding] = useState(false);

  const known = new Set(ready.map((s) => codes(s.colours)));
  const palettes = (project?.palettes ?? NONE).filter((p) => !known.has(codes(p.colours)));
  const waiting = state.selected && !selection.length;
  const result = usePlan({
    seed: state.seed, energies: state.energies, loops: state.loops, fixtures: state.selected ? selection : NONE,
    schemes: waiting ? NONE : [...ready.filter((s) => state.schemes.includes(s.name)), ...palettes.filter((p) => state.palettes.includes(p.id)), ...state.own]
      .map(({ name, colours }) => ({ name, colours })),
  });
  const plan = waiting ? null : result?.plan;
  const scenes = plan?.scenes ?? NONE;
  const look = scenes.find((s) => s.name === open) ?? scenes[0];

  useEffect(() => {
    if (!result?.plan || !look) return setPreview(null);
    let current = true;
    invoke<Preview>("autoscript_preview", { choices: result.choices, scene: look.scene, bpm })
      // The show may have changed in the meantime. A new plan is then on its way.
      .then((made) => { if (current) setPreview(made); }, () => { if (current) setPreview(null); });
    return () => { current = false; };
  }, [result, look?.scene, bpm]);

  if (!project) return null;
  const folders = [...new Set(scenes.map((s) => s.folder))].map((folder) => [folder, scenes.filter((s) => s.folder === folder)] as const);
  const isNew = added !== null && project.scenes.some((s) => s.id === added.scene);
  const add = () => attempt(async () => {
    if (!result || !plan || !scenes[0]) return;
    setAdding(true);
    try {
      await invoke("autoscript_add", { choices: result.choices });
      setAdded({ text: summary(plan), scene: scenes[0].scene });
    } finally {
      setAdding(false);
    }
  });
  const problem = !project.fixtures.length ? "Add lights and place them on the stage view first. Hertz then makes looks that fit them."
    : waiting ? "Select lights on the stage view, or use all lights." : result?.error ?? (plan && !scenes.length ? "Choose a color scheme and at least one kind of look." : null);

  return (
    <div className="autoscript-panel"><div className="panel autoscript">
      <Settings schemes={ready} palettes={palettes} selection={selection.length} />
      <div className="result">
        <div className="stage-preview">
          <Stage preview={problem ? null : preview} slow={look?.energy === "strobe"} />
          <span className="hint">{problem ?? (look && `${look.name}${look.energy === "strobe" ? ", slower than on the lights" : ""}`)}</span>
        </div>
        <div className="bar">
          <button className="primary" disabled={!scenes.length || adding} onClick={add}><Sparkles size={14} /> {isNew ? "Add these too" : "Add to the show"}</button>
          <span className="hint">{plan && scenes.length > 0 && `Adds ${summary(plan)}. ${leftOut(plan, project.fixtures)}`}</span>
        </div>
        {isNew && (
          <div className="bar added" role="status">
            <span>Added {added.text}. One undo takes all of it away.</span>
            <button onClick={() => showPanel("scenes")}>Show the scenes</button>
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
