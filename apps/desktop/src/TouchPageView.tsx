import { type CSSProperties, useEffect, useRef } from "react";
import { MappedTo, openMapMenu } from "./MapControl";
import { FOLLOWS, leaderOf } from "./music";
import { stripes } from "./palettes";
import { swatch } from "./Presets";
import { StageView } from "./StageView";
import { newGesture, send, useApp } from "./store";
import { Fader, isMainButton } from "./TouchFader";
import { isFader, nameOf, perform, reasonOff, valueOf } from "./touchActions";
import { TouchStarts } from "./TouchPieces";
import { startItems } from "./touchStarts";
import type { Action, Command, TouchItem, TouchPage } from "./types";

export const placeOf = ({ x, y, width, height }: Pick<TouchItem, "x" | "y" | "width" | "height">): CSSProperties =>
  ({ gridArea: `${y + 1} / ${x + 1} / span ${height} / span ${width}` });

export function TouchPageView({ page }: { page: TouchPage }) {
  return (
    <div className="touch-page">
      {!page.items.length && <TouchStarts editing={false} onStart={(start) => send({ type: "saveTouchPage", page: { ...page, items: startItems(start, useApp.getState().show!.project) } })} />}
      {page.items.map((item) => <div key={item.id} className="touch-item" style={placeOf(item)}><TouchContent item={item} /></div>)}
    </div>
  );
}

export function TouchContent({ item }: { item: TouchItem }) {
  const project = useApp((s) => s.show!.project);
  const { content, label, hue } = item;
  if (content.type === "stage") return <div className="touch-stage"><StageView touch /></div>;
  const tint = hue === null ? undefined : ({ "--hue": hue }) as CSSProperties;
  if (content.type === "text") return <p className="touch-text" style={tint}>{label || "Text"}</p>;
  const name = label || nameOf(content.action, project);
  const { action, button } = content;
  // Around the button, because a button that is off gets no clicks at all.
  return (
    <div className="touch-control" onContextMenu={(e) => openMapMenu(e, { action, button, name })}>
      {isFader(action) ? <Level action={action} name={name} tint={tint} tall={item.height > 2} /> : <Press action={action} hold={button === "hold"} name={name} tint={tint} />}
      <MappedTo action={action} />
    </div>
  );
}

function Level({ action, name, tint, tall }: { action: Action; name: string; tint?: CSSProperties; tall: boolean }) {
  const value = useApp((s) => valueOf(action, s));
  const held = useApp((s) => (action.type === "groupMaster" || action.type === "grandMaster") && s.show?.heldMasters[action.type === "groupMaster" ? action.master : 0] !== undefined);
  const gesture = useRef(0);
  const master = action.type === "groupMaster" ? action.master : undefined;
  const flash = tall && (action.type === "groupMaster" || action.type === "grandMaster")
    ? { on: { type: "holdMaster", master, value: 1 } satisfies Command, off: { type: "holdMaster", master, value: null } satisfies Command, held } : undefined;
  return (
    <div className={tint ? "touch-level tinted" : "touch-level"} style={tint} title={value === null ? reasonOff(action) : undefined} onPointerDownCapture={() => { gesture.current = newGesture(); }}
      onKeyDownCapture={(e) => { if (!e.repeat) gesture.current = newGesture(); }}>
      <Fader label={name} speed={action.type === "speed"} value={value ?? 0} disabled={value === null} flash={flash} onChange={(next) => perform(action, next, gesture.current)} />
    </div>
  );
}

function Press({ action, hold, name, tint }: { action: Action; hold: boolean; name: string; tint?: CSSProperties }) {
  const value = useApp((s) => valueOf(action, s));
  const beat = useApp((s) => action.type === "tapTempo" && ((s.live?.beats.find((b) => b.master === action.master)?.beat ?? 0) % 1) < 0.25);
  const leader = useApp((s) => (action.type === "tapTempo" && action.master === 0 ? leaderOf(s) : null));
  const color = useApp((s) => {
    const preset = action.type === "preset" && s.show?.project.presets.find((p) => p.id === action.preset);
    return preset ? swatch(preset) : undefined;
  });
  const colours = useApp((s) => (action.type === "palette" ? s.show?.project.palettes.find((p) => p.id === action.palette)?.colours : undefined));
  const run = useApp((s) => (action.type === "scene" ? s.live?.scenes.find((r) => r.scene === action.scene && r.phase !== "fadeOut") : undefined));
  /** Lets go of a button that is held while the page closes. */
  const down = useRef(false);
  const letGo = () => {
    if (!down.current) return;
    down.current = false;
    perform(action, 0, 0);
  };
  const last = useRef(letGo);
  last.current = letGo;
  useEffect(() => () => last.current(), []);
  const press = () => {
    down.current = true;
    perform(action, 1, 0, true);
  };
  const isKey = (key: string) => key === "Enter" || key === " ";
  // Tapping counts from the moment the finger comes down.
  const early = hold || action.type === "tapTempo" || action.type === "syncBeat";
  const on = !!value;
  const className = ["touch-press", tint && "tinted", on && "on", beat && "lit", (action.type === "blackout") && "danger"].filter(Boolean).join(" ");
  return (
    <button className={className} style={{ ...tint, ...(color && { "--swatch": color }) } as CSSProperties} disabled={value === null || !!leader} aria-pressed={on}
      title={value === null ? reasonOff(action) : leader ? FOLLOWS[leader] : undefined}
      onPointerDown={early ? (e) => { if (!isMainButton(e)) return; if (hold) { e.currentTarget.setPointerCapture(e.pointerId); press(); } else perform(action, 1, 0); } : undefined}
      onLostPointerCapture={hold ? letGo : undefined} onBlur={hold ? letGo : undefined}
      onKeyDown={early ? (e) => { if (isKey(e.key) && !e.repeat) { if (hold) press(); else perform(action, 1, 0); } } : undefined}
      onKeyUp={hold ? (e) => { if (isKey(e.key)) letGo(); } : undefined}
      onClick={early ? undefined : () => perform(action, on ? 0 : 1, 0)}>
      {name}{colours && <b className="stripes" style={{ background: stripes(colours) }} />}{run && <i style={{ width: `${run.progress * 100}%` }} />}
    </button>
  );
}
