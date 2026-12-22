import { invoke } from "@tauri-apps/api/core";
import { type MouseEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { showError } from "./store";
import { type CurveName, curveOf, detailFor, drawCurve, heightOf, stepStarts, valueAt, valueFrom, withCurve } from "./timeline";
import type { Clip, Line, Project, WaveformDetail } from "./types";

export const LANE_HEIGHT = 64;
const CLIP_HEIGHT = LANE_HEIGHT - 6;
const LABEL_HEIGHT = 18;
/** The part below the label, where waveforms and curves are. */
const BODY = CLIP_HEIGHT - LABEL_HEIGHT;

/** The visible part of the lanes, in pixels from the start of the timeline. */
export interface View { left: number; width: number }

export function clipName(clip: Clip, project: Project) {
  const { content } = clip;
  if (content.type === "scene") return project.scenes.find((s) => s.id === content.scene)?.name ?? "Missing scene";
  return project.media.find((m) => m.id === content.media)?.name ?? "Missing sound";
}

/** Follows the pointer until it is released. `done` gets false when Escape or the system ended it. */
export function followPointer(event: PointerEvent, move: (dx: number, dy: number, event: globalThis.PointerEvent) => void, done: (kept: boolean) => void) {
  const { clientX, clientY } = event;
  const onMove = (e: globalThis.PointerEvent) => move(e.clientX - clientX, e.clientY - clientY, e);
  const finish = (kept: boolean) => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    window.removeEventListener("keydown", onKey, true);
    done(kept);
  };
  const onUp = () => finish(true);
  const onCancel = () => finish(false);
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    finish(false);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
  window.addEventListener("keydown", onKey, true);
}

interface ClipProps {
  clip: Clip; project: Project; bpm: number; pxPerMs: number; view: View; top: number; picked: boolean; muted: boolean;
  curve: CurveName | null;
  onGrab: (event: PointerEvent, edge: "start" | "end" | null) => void;
  onMenu: (event: MouseEvent) => void;
  /** Shows a change while the pointer still moves. */
  onPreview: (clip: Clip | null) => void;
  onChange: (clip: Clip) => void;
}

export function ClipView({ clip, project, bpm, pxPerMs, view, top, picked, muted, curve, onGrab, onMenu, onPreview, onChange }: ClipProps) {
  const left = clip.startMs * pxPerMs;
  const width = Math.max(2, clip.lengthMs * pxPerMs);
  // Clips can be far wider than the window, so only the visible part is drawn.
  const from = Math.max(0, view.left - left);
  const to = Math.min(width, view.left + view.width - left);
  if (to <= from) return null;

  const { content } = clip;
  const scene = content.type === "scene" ? project.scenes.find((s) => s.id === content.scene) : undefined;
  const name = clipName(clip, project);
  const marks = scene && scene.steps.length > 1 ? stepStarts(clip, scene, bpm).filter((mark) => mark.ms * pxPerMs >= from - 40 && mark.ms * pxPerMs <= to) : [];
  const shown = curve && curveOf(content, curve);
  const classes = ["clip", content.type, picked && "picked", muted && "muted"].filter(Boolean).join(" ");

  const addPoint = (event: MouseEvent) => {
    if (!curve || !shown) return;
    const box = event.currentTarget.getBoundingClientRect();
    const height = 1 - (event.clientY - box.top - LABEL_HEIGHT) / BODY;
    const atMs = clip.offsetMs + (event.clientX - box.left) / pxPerMs;
    onChange(withCurve(clip, curve, [...shown, { atMs, value: valueFrom(curve, height), line: { type: "linear" } }]));
  };

  return (
    <div className={classes} title={width < 120 ? name : undefined} style={{ left, top: top + 3, width, height: CLIP_HEIGHT, "--hue": scene ? (scene.id * 67) % 360 : 175 } as React.CSSProperties}
      onPointerDown={(event) => { if (event.button === 0) onGrab(event, null); }} onContextMenu={onMenu} onDoubleClick={addPoint}>
      {content.type === "audio" && <Waveform media={content.media} offsetMs={clip.offsetMs} pxPerMs={pxPerMs} from={from} to={to} />}
      {marks.map(({ ms, index }, i) => (
        <i key={i} className="step-mark" style={{ left: ms * pxPerMs }}>
          {((marks[i + 1]?.ms ?? clip.lengthMs) - ms) * pxPerMs > 16 && index + 1}
        </i>
      ))}
      <span className="clip-name" style={{ left: from }}>{name}</span>
      {curve && shown && <Curve clip={clip} name={curve} points={shown} pxPerMs={pxPerMs} from={from} to={to} onPreview={onPreview} onChange={onChange} />}
      <b className="edge start" onPointerDown={(event) => { if (event.button === 0) onGrab(event, "start"); }} />
      <b className="edge end" onPointerDown={(event) => { if (event.button === 0) onGrab(event, "end"); }} />
    </div>
  );
}

const LINES: [Line["type"], string][] = [["linear", "Straight line to the next point"], ["smooth", "Smooth line to the next point"], ["hold", "Hold until the next point"]];

function Curve({ clip, name, points, pxPerMs, from, to, onPreview, onChange }: {
  clip: Clip; name: CurveName; points: NonNullable<ReturnType<typeof curveOf>>; pxPerMs: number; from: number; to: number;
  onPreview: ClipProps["onPreview"]; onChange: ClipProps["onChange"];
}) {
  const x = (ms: number) => (ms - clip.offsetMs) * pxPerMs - from;
  const y = (value: number) => (1 - heightOf(name, value)) * BODY;
  const line = drawCurve(points, clip.offsetMs + from / pxPerMs, clip.offsetMs + to / pxPerMs);
  const drag = (event: PointerEvent, index: number) => {
    if (event.button !== 0) return;
    event.stopPropagation();
    const point = points[index]!;
    let changed: Clip | null = null;
    followPointer(event, (dx, dy) => {
      // A point stays between its neighbors, so the order never changes.
      const low = points[index - 1]?.atMs ?? 0;
      const high = points[index + 1]?.atMs ?? Infinity;
      const atMs = Math.min(high, Math.max(low, point.atMs + dx / pxPerMs));
      const value = valueFrom(name, heightOf(name, point.value) - dy / BODY);
      changed = withCurve(clip, name, points.map((p, i) => (i === index ? { ...p, atMs, value } : p)));
      onPreview(changed);
    }, (kept) => { if (kept && changed) onChange(changed); else onPreview(null); });
  };
  const text = (value: number) => (name === "level" ? `${Math.round(value * 100)}%` : `${value}x`);
  return (
    <svg className="clip-curve" style={{ left: from, top: LABEL_HEIGHT }} width={to - from} height={BODY}>
      <polyline points={line.map((p) => `${x(p.ms)},${y(p.value)}`).join(" ")} />
      {points.map((point, i) => (
        <circle key={i} cx={x(point.atMs)} cy={y(point.value)} r={5} onPointerDown={(event) => drag(event, i)} onDoubleClick={(event) => event.stopPropagation()}
          onContextMenu={(event) => openContextMenu(event, [
            ...LINES.map(([type, label]) => ({
              label: point.line.type === type ? `${label} (now)` : label, disabled: point.line.type === type,
              run: () => onChange(withCurve(clip, name, points.map((p, j) => (j === i ? { ...p, line: { type } as Line } : p)))),
            })),
            null,
            { label: "Delete point", danger: true, run: () => onChange(withCurve(clip, name, points.filter((_, j) => j !== i))) },
          ])}>
          <title>{text(valueAt([point], 0))}</title>
        </circle>
      ))}
    </svg>
  );
}

const waveforms = new Map<string, Promise<Int8Array>>();

function loadWaveform(media: string, perSecond: WaveformDetail) {
  const key = `${media} ${perSecond}`;
  const known = waveforms.get(key);
  if (known) return known;
  const loading = invoke<ArrayBuffer>("waveform", { media, perSecond }).then((bytes) => new Int8Array(bytes));
  waveforms.set(key, loading);
  // A file that is missing now may be there later.
  loading.catch(() => waveforms.delete(key));
  return loading;
}

function Waveform({ media, offsetMs, pxPerMs, from, to }: { media: string; offsetMs: number; pxPerMs: number; from: number; to: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [peaks, setPeaks] = useState<{ detail: WaveformDetail; bytes: Int8Array } | null>(null);
  const detail = detailFor(pxPerMs);
  useEffect(() => {
    let current = true;
    loadWaveform(media, detail).then((bytes) => { if (current) setPeaks({ detail, bytes }); }, showError);
    return () => { current = false; };
  }, [media, detail]);

  useEffect(() => {
    const target = canvas.current;
    const context = target?.getContext("2d");
    if (!target || !context) return;
    const scale = window.devicePixelRatio;
    const width = Math.ceil(to - from);
    target.width = width * scale;
    target.height = BODY * scale;
    if (!peaks) return;
    context.scale(scale, scale);
    context.fillStyle = getComputedStyle(target).color;
    const slice = (x: number) => ((offsetMs + (from + x) / pxPerMs) / 1000) * peaks.detail;
    for (let x = 0; x < width; x++) {
      const [first, last] = [Math.floor(slice(x)), Math.max(Math.floor(slice(x)) + 1, Math.floor(slice(x + 1)))];
      let [low, high] = [127, -128];
      for (let i = Math.max(0, first); i < last && i * 2 + 1 < peaks.bytes.length; i++) {
        low = Math.min(low, peaks.bytes[i * 2]!);
        high = Math.max(high, peaks.bytes[i * 2 + 1]!);
      }
      if (low > high) continue;
      const top = (0.5 - high / 256) * BODY;
      context.fillRect(x, top, 1, Math.max(1, ((high - low) / 256) * BODY));
    }
  }, [peaks, offsetMs, pxPerMs, from, to]);
  return <canvas ref={canvas} className="waveform" style={{ left: from, top: LABEL_HEIGHT, width: Math.ceil(to - from), height: BODY }} />;
}
