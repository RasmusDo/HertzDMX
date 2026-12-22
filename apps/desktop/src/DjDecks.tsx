import { invoke } from "@tauri-apps/api/core";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { beatFrom, DETAIL, duration, glide, phraseHue, trackName } from "./dj";
import { showError, useApp } from "./store";
import type { DeckStatus, TrackData } from "./types";

/** How much of the track the moving waveform shows. */
const WINDOW_MS = 8000;

interface Loaded extends TrackData { overview: Uint8Array; detail: Uint8Array }

/** The tracks on the decks of the DJ, with their waveforms from rekordbox. */
export function DjDecks() {
  const dj = useApp((s) => s.dj);
  if (!dj.decks.length) {
    return <div className="panel"><p className="hint">{dj.state === "off" ? "Turn on DJ sync next to the tempo to see the tracks of the DJ here." : dj.message}</p></div>;
  }
  return (
    <div className="panel decks">
      {dj.advice && <p className="hint">{dj.advice}</p>}
      {dj.decks.map((deck) => <Deck key={deck.number} deck={deck} followed={dj.following === deck.number} />)}
    </div>
  );
}

function Deck({ deck, followed }: { deck: DeckStatus; followed: boolean }) {
  const { track } = deck;
  const loaded = useTrack(track?.version ?? null);
  const position = usePosition(deck);
  const state = [followed && "Tempo", deck.master && "Master", deck.onAir && "On air"].filter(Boolean);
  return (
    <section aria-label={`Deck ${deck.number}`} className={followed ? "followed" : ""}>
      <header>
        <strong className="number">{deck.number}</strong>
        <span className="names"><strong>{track ? trackName({ ...track, artist: "" }) : "No track"}</strong><span>{track?.artist}</span></span>
        {track?.phrase && <span className="phrase" style={{ "--hue": phraseHue(track.phrase) } as CSSProperties}>{track.phrase}</span>}
        {state.map((text) => <span key={String(text)} className="state">{text}</span>)}
        <span className="bpm">{deck.bpm ? `${deck.bpm.toFixed(1)} BPM` : ""}</span>
        <time>{deck.positionMs === null || deck.lengthMs === null ? "" : `${duration(deck.positionMs)} / ${duration(deck.lengthMs)}`}</time>
      </header>
      {track?.problem && <p className="hint">{track.problem}</p>}
      {loaded && <Moving track={loaded} position={position} />}
      {loaded && <Overview track={loaded} position={position} />}
    </section>
  );
}

function useTrack(version: number | null) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  useEffect(() => {
    setLoaded(null);
    if (version === null) return;
    let current = true;
    const waveform = async (detail: boolean) => new Uint8Array(await invoke<ArrayBuffer>("dj_waveform", { version, detail }));
    Promise.all([invoke<TrackData | null>("dj_track", { version }), waveform(false), waveform(true)]).then(([track, overview, detail]) => {
      if (current && track) setLoaded({ ...track, overview, detail });
    }, showError);
    return () => { current = false; };
  }, [version]);
  return loaded;
}

/** Runs on between two messages, so that the waveform moves smoothly. */
function usePosition(deck: DeckStatus) {
  const heard = useRef({ ms: 0, at: 0, speed: 0 });
  const shown = useRef({ ms: 0, at: 0 });
  const { positionMs, speed } = deck;
  useEffect(() => { heard.current = { ms: positionMs ?? 0, at: performance.now(), speed }; }, [deck, positionMs, speed]);
  const read = useRef((now: number) => {
    const { ms, at, speed } = heard.current;
    if (now > shown.current.at) {
      const target = ms + Math.max(0, now - at) * speed;
      shown.current = { ms: glide(shown.current.ms, target, now - shown.current.at, speed), at: now };
    }
    return shown.current.ms;
  });
  return read.current;
}

type Position = ReturnType<typeof usePosition>;
type Draw = (context: CanvasRenderingContext2D, width: number, height: number) => void;

/** Fits the canvas to its place on the screen and draws it. */
function paint(canvas: HTMLCanvasElement | null, draw: Draw) {
  const context = canvas?.getContext("2d");
  if (!canvas || !context) return;
  const scale = window.devicePixelRatio;
  const { clientWidth: width, clientHeight: height } = canvas;
  if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) {
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
  }
  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, width, height);
  draw(context, width, height);
}

/** Slices in one picture of the moving waveform. */
const TILE = 1024;

/** One pixel wide for each slice, to be stretched to any size. Drawing it once keeps the moving waveform cheap and steady. */
function picture(slices: Uint8Array, from: number, count: number) {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.min(count, slices.length / 4 - from));
  canvas.height = 128;
  const context = canvas.getContext("2d");
  for (let x = 0; context && x < canvas.width; x++) {
    const [red = 0, green = 0, blue = 0, high = 0] = slices.subarray((from + x) * 4, (from + x) * 4 + 4);
    const tall = Math.max(2, (high / 255) * canvas.height);
    context.fillStyle = `rgb(${red} ${green} ${blue})`;
    context.fillRect(x, (canvas.height - tall) / 2, 1, tall);
  }
  return canvas;
}

/** The part around the playhead, which stays in the middle. */
function Moving({ track, position }: { track: Loaded; position: Position }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let frame = 0;
    let last = "";
    const { color } = getComputedStyle(canvas.current!);
    const count = track.detail.length / 4;
    const tiles = new Map<number, HTMLCanvasElement>();
    const step = (now: number) => {
      frame = requestAnimationFrame(step);
      const middle = position(now);
      const state = `${middle} ${canvas.current?.clientWidth} ${canvas.current?.clientHeight}`;
      if (state === last) return;
      last = state;
      paint(canvas.current, (context, width, height) => {
        const from = middle - WINDOW_MS / 2;
        const perMs = width / WINDOW_MS;
        const perSlice = (perMs * 1000) / DETAIL;
        const first = (from / 1000) * DETAIL;
        const end = Math.min(count, first + width / perSlice);
        for (let i = Math.max(0, Math.floor(first / TILE)); i * TILE < end; i++) {
          // One slice more than its share, so that no gap shows between two pictures.
          const tile = tiles.get(i) ?? picture(track.detail, i * TILE, TILE + 1);
          tiles.set(i, tile);
          context.drawImage(tile, (i * TILE - first) * perSlice, 0, tile.width * perSlice, height);
        }
        context.fillStyle = color;
        for (let i = beatFrom(track.beats, from); i < track.beats.length && track.beats[i]![0] < from + WINDOW_MS; i++) {
          const [ms, beat] = track.beats[i]!;
          const [wide, tall] = beat === 1 ? [3, 14] : [1, 7];
          const x = (ms - from) * perMs - wide / 2;
          context.fillRect(x, 0, wide, tall);
          context.fillRect(x, height - tall, wide, tall);
        }
      });
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [track, position]);
  return <div className="moving"><canvas ref={canvas} role="img" aria-label="Waveform around the playhead" /><i /></div>;
}

function Overview({ track, position }: { track: Loaded; position: Position }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const head = useRef<HTMLElement>(null);
  const length = Math.max(1, track.lengthMs);
  useEffect(() => {
    const target = canvas.current!;
    const whole = picture(track.overview, 0, track.overview.length / 4);
    const draw = () => paint(target, (context, width, height) => context.drawImage(whole, 0, 0, width, height));
    const resized = new ResizeObserver(draw);
    resized.observe(target);
    return () => resized.disconnect();
  }, [track]);
  useEffect(() => {
    let frame = 0;
    const step = (now: number) => {
      frame = requestAnimationFrame(step);
      if (head.current) head.current.style.transform = `translateX(${Math.min(1, position(now) / length) * 100}%)`;
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [position, length]);
  return (
    <div className="overview">
      <canvas ref={canvas} role="img" aria-label="Waveform of the whole track" />
      {track.phrases.length > 0 && (
        <div className="phrases">
          {track.phrases.map((phrase) => (
            <span key={phrase.fromMs} title={`${phrase.name}, ${duration(phrase.fromMs)} to ${duration(phrase.toMs)}`}
              style={{ "--hue": phraseHue(phrase.name), left: `${(phrase.fromMs / length) * 100}%`, width: `${((phrase.toMs - phrase.fromMs) / length) * 100}%` } as CSSProperties}>
              {phrase.name}
            </span>
          ))}
        </div>
      )}
      <i ref={head} />
    </div>
  );
}
