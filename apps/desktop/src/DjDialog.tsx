import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { duration, STATES, trackName } from "./dj";
import { NumberField } from "./fields";
import { useApp } from "./store";
import type { DeckStatus, SyncSettings } from "./types";
import { showPanel } from "./workspace";

const DECKS = [1, 2, 3, 4, 5, 6];

/** Changes apply at once, so their effect can be seen while a track plays. */
export function DjDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [settings, setSettings] = useState<SyncSettings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const dj = useApp((s) => s.dj);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<SyncSettings>("dj_settings").then(setSettings, (reason) => {
      setError(String(reason));
      setSettings({ on: false, deck: null, lightDelayMs: 0 });
    });
  }, []);
  const change = (part: Partial<SyncSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...part };
    setSettings(next);
    invoke("set_dj_settings", { settings: next }).then(() => setError(null), (reason) => setError(String(reason)));
  };
  return (
    <dialog ref={dialog} className="dj" onClose={onClose}>
      <div>
        <h2>DJ sync</h2>
        <p className="hint">
          The main tempo follows the beat of players with PRO DJ LINK, such as CDJs and the XDJ-AZ. While this is on,
          Hertz shows up on their network as an extra player. It never controls them. These settings stay on this computer.
        </p>
        {settings && <>
          <label className="check">
            <input type="checkbox" checked={settings.on} onChange={(e) => change({ on: e.target.checked })} />
            Follow the DJ
          </label>
          <label>
            Deck to follow
            <select value={settings.deck ?? ""} onChange={(e) => change({ deck: Number(e.target.value) || null })}>
              <option value="">The master deck</option>
              {DECKS.map((deck) => <option key={deck} value={deck}>Deck {deck}</option>)}
            </select>
          </label>
          <label title="Raise this when the lights come before the sound. Below zero makes them earlier.">
            Light delay in milliseconds
            <NumberField label="Light delay in milliseconds" min={-1000} max={1000} value={settings.lightDelayMs} onChange={(lightDelayMs) => change({ lightDelayMs })} />
          </label>
        </>}
        <p className={`status ${STATES[dj.state]}`} role="status"><i />{dj.message || "Off"}</p>
        {dj.advice && <p>{dj.advice}</p>}
        {dj.decks.length > 0 && (
          <table>
            <thead><tr><th>Deck</th><th>Player</th><th>BPM</th><th>Beat</th><th>Position</th><th>Track</th><th>State</th></tr></thead>
            <tbody>{dj.decks.map((deck) => <Deck key={deck.number} deck={deck} followed={dj.following === deck.number} />)}</tbody>
          </table>
        )}
        {error && <p className="error" role="alert">{error}</p>}
        <footer><button onClick={() => { showPanel("decks"); dialog.current?.close(); }}>Show decks</button><span /><button className="primary" onClick={() => dialog.current?.close()}>Close</button></footer>
      </div>
    </dialog>
  );
}

function Deck({ deck, followed }: { deck: DeckStatus; followed: boolean }) {
  const state = [deck.playing ? "Playing" : "Stopped", deck.master && "master", deck.onAir && "on air"].filter(Boolean).join(", ");
  return (
    <tr className={followed ? "followed" : ""}>
      <td>{deck.number}</td>
      <td>{deck.name}</td>
      <td>{deck.bpm?.toFixed(1) ?? "-"}</td>
      <td aria-label={deck.beat ? `Beat ${deck.beat}` : "No beat"} className="beats">
        {[1, 2, 3, 4].map((beat) => <i key={beat} className={beat === deck.beat ? "lit" : ""} />)}
      </td>
      <td>{deck.positionMs === null || deck.lengthMs === null ? "-" : `${duration(deck.positionMs)} / ${duration(deck.lengthMs)}`}</td>
      <td title={deck.track?.problem ?? undefined}>{deck.track ? trackName(deck.track) : "-"}</td>
      <td>{state}</td>
    </tr>
  );
}
