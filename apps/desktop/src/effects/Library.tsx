import { type DragEvent, useEffect, useMemo, useRef, useState } from "react";
import { send, useApp } from "../store";
import type { EffectKind } from "../types";
import { type Place, touch, wholeLights, zoneId } from "../zones";
import { READY, stripes } from "../palettes";
import { add, change, functionFor, paintWith, tempoNow, useBench, useWork } from "./bench";
import { nextId, stretched } from "./blocks";
import { LOOK_DRAG, made, PALETTE_DRAG, type Preset, PRESETS, SECTIONS, type Section } from "./looks";
import { usePalettes } from "./Palettes";
import { Choice, Preview } from "./parts";
import { playerOf } from "./play";
import { members, type Rgb } from "./shapes";
import { nameTrack } from "./zoneSets";
import { type Whole, WHOLES, wholeFor } from "./wholes";

/** A bar and two round lights, which the pictures play on. */
const DEMO: { units: (Place & { size: number })[]; width: number; height: number } = (() => {
  const bar = Array.from({ length: 12 }, (_, i) => ({ id: zoneId(1, i + 1), x: 14 + i * 6.2, y: 9, size: 2.6 }));
  const ring = (light: number, middle: number) => [0, 6, 12].flatMap((count, r) => Array.from({ length: Math.max(1, count) }, (_, i) => {
    const turn = (i / Math.max(1, count)) * 2 * Math.PI;
    return { id: zoneId(light, r * r * 3 - r * 3 + i + 2 - (r ? 0 : 1)), x: middle + Math.sin(turn) * r * 6, y: 33 - Math.cos(turn) * r * 6, size: 2.3 };
  }));
  return { units: [...bar, ...ring(2, 30), ...ring(3, 66)], width: 96, height: 50 };
})();
/** How close the lamps are for the steps of a pattern, where lights are 1 apart. */
const CLOSE = 6;

const still = matchMedia("(prefers-reduced-motion: reduce)");
const beatNow = () => useApp.getState().live?.beats.find((b) => b.master === 0)?.beat ?? 0;

/** A small picture of what an effect does. It moves while someone looks at it. */
function Lamps({ preset, moving }: { preset: Preset; moving: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const player = useMemo(() => playerOf(made(preset, { fixtures: [], groups: [] }, true), DEMO.units, CLOSE, 120), [preset]);
  useEffect(() => {
    const context = canvas.current!.getContext("2d")!;
    const draw = (beat: number) => {
      context.setTransform(2, 0, 0, 2, 0, 0);
      context.clearRect(0, 0, DEMO.width, DEMO.height);
      DEMO.units.forEach(({ x, y, size }, i) => {
        const colour = preset.kind.type === "colour" ? player.colour(i, beat) : (Array(3).fill(player.value(i, beat)) as Rgb);
        context.fillStyle = `rgb(${colour.map((c) => Math.round(34 + 221 * c)).join(" ")})`;
        context.beginPath();
        if (i < 12) context.rect(x - size, y - size - 1.5, size * 2, size * 2 + 3);
        else context.arc(x, y, size, 0, 2 * Math.PI);
        context.fill();
      });
    };
    // Far enough in that most of them show something.
    if (!moving) return draw(preset.id === "fill" ? 2.4 : 5.3);
    const start = beatNow();
    draw(0);
    return useApp.subscribe(() => draw(beatNow() - start));
  }, [player, moving]);
  return <canvas ref={canvas} className="preview lamps" width={DEMO.width * 2} height={DEMO.height * 2} aria-hidden />;
}

function Moving({ kind }: { kind: EffectKind }) {
  const [start] = useState(beatNow);
  const beat = useApp((s) => s.live?.beats.find((b) => b.master === 0)?.beat ?? 0);
  return <Preview kind={kind} beat={beat - start} />;
}

function Tile({ preset, disabled }: { preset: Preset; disabled: boolean }) {
  const [over, setOver] = useState(false);
  const enter = () => setOver(!still.matches);
  const lamps = preset.section === "dimmer" || preset.section === "colour";
  return (
    <button className={`tile ${preset.kind.type}`} aria-disabled={disabled} draggable title={disabled ? undefined : "Press to add it to the track, or drag it to a beat"} onClick={() => add(preset)}
      onDragStart={(e: DragEvent) => { e.dataTransfer.setData(LOOK_DRAG, preset.id); e.dataTransfer.effectAllowed = "copy"; }}
      onPointerEnter={enter} onPointerLeave={() => setOver(false)} onFocus={enter} onBlur={() => setOver(false)}>
      {lamps ? <Lamps preset={preset} moving={over} /> : over ? <Moving kind={preset.kind} /> : <Preview kind={preset.kind} />}
      <span>{preset.name}</span>
    </button>
  );
}

/** Colors to press or to drag onto the timeline. The saved ones come first. */
function Colours({ disabled }: { disabled: boolean }) {
  const own = usePalettes();
  const all: { name: string; colours: Rgb[] }[] = [...own, ...READY.filter((r) => !own.some((p) => p.name === r.name))];
  return (
    <div className="tiles palettes-tiles">
      {all.map(({ name, colours }, i) => (
        <button key={i} className="tile" aria-disabled={disabled} draggable title="Press to use these colors on the track, or drag them onto a block" onClick={() => paintWith(colours)}
          onDragStart={(e: DragEvent) => { e.dataTransfer.setData(PALETTE_DRAG, JSON.stringify(colours)); e.dataTransfer.effectAllowed = "copy"; }}>
          <i style={{ background: stripes(colours) }} /><span>{name}</span>
        </button>
      ))}
    </div>
  );
}

/** Whole shows, for all lights or only for the selected ones. */
function Wholes() {
  const work = useWork();
  const selection = useApp((s) => s.selection);
  if (!work) return null;
  const { project, effects, span } = work;
  const lights = selection.length ? wholeLights(selection) : project.fixtures.map((f) => f.id);
  const use = (whole: Whole) => {
    const rest = selection.length ? effects.filter((e) => !touch(members(e, project.groups), lights)) : [];
    const first = nextId(rest) - 1;
    // The tracks of other lights keep the length of their loop.
    const length = rest.length ? span : whole.span;
    const next = stretched(wholeFor(project, lights, whole), whole.span, length, tempoNow());
    useBench.setState({ block: null, span: length, open: {} });
    change([...rest, ...next.map((e) => ({ ...e, id: e.id + first }))]);
  };
  return (
    <section>
      <p className="hint">For {selection.length ? nameTrack(project, lights) : "all lights"}. It takes the place of their tracks, and Undo brings yours back.</p>
      {WHOLES.map((whole) => (
        <button key={whole.id} className="whole" disabled={!lights.length} onClick={() => use(whole)}><b>{whole.name}</b><span>{whole.about}</span></button>
      ))}
      <button className="whole" disabled={!effects.length} onClick={() => { useBench.setState({ block: null }); send({ type: "setEffects", effects: [], step: useApp.getState().editing?.place }); }}><b>Empty</b><span>Takes all effects away, to start over</span></button>
    </section>
  );
}

const WHY: Record<Section, string> = { dimmer: "not on these lights", colour: "not on these lights", position: "only for moving lights", value: "not on these lights" };

/** Every effect to press or drag, with a moving picture. */
export function Library() {
  const [tab, setTab] = useState<"effects" | "wholes">("effects");
  const project = useApp((s) => s.show?.project);
  const selection = useApp((s) => s.selection);
  const can = useMemo(() => new Map(SECTIONS.map(([section]) => [section, !!project && functionFor(project, selection, PRESETS.find((p) => p.section === section)!) !== null])), [project, selection]);
  if (!project) return null;
  return (
    <div className="effects library">
      <h3>2. Choose effects</h3>
      <Choice label="What to choose from" value={tab} onChange={setTab} options={[["effects", "Effects", "One effect at a time"], ["wholes", "Whole shows", "Every light at once, to start from"]]} />
      {tab === "wholes" ? <Wholes /> : (
        <>
          {!selection.length && <p className="hint">Select lights on the stage first.</p>}
          {SECTIONS.map(([section, name]) => (
            <section key={section}>
              <h3>{name}{selection.length > 0 && !can.get(section) && <span className="hint">{WHY[section]}</span>}</h3>
              <div className="tiles">{PRESETS.filter((p) => p.section === section).map((preset) => <Tile key={preset.id} preset={preset} disabled={!can.get(section)} />)}</div>
              {section === "colour" && <><h3>Palettes</h3><Colours disabled={!can.get("colour")} /></>}
            </section>
          ))}
        </>
      )}
    </div>
  );
}
