import { invoke } from "@tauri-apps/api/core";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { PARTS } from "./music";
import { showError, useApp } from "./store";
import type { MicrophoneDevice, MicrophoneSettings, Music } from "./types";

const useOpen = create(() => ({ open: false }));
export const openMicrophone = () => useOpen.setState({ open: true });

/** Flashes in a second. */
const STROBES = [[0, "Off"], [4, "Slow, 4 a second"], [8, "Normal, 8 a second"], [12, "Fast, 12 a second"]] as const;

export function MicrophoneDialog() {
  return useOpen((s) => s.open) ? <Settings onClose={() => useOpen.setState({ open: false })} /> : null;
}

/** Changes apply at once, so their effect can be seen while music plays. */
function Settings({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [settings, setSettings] = useState<MicrophoneSettings | null>(null);
  const [devices, setDevices] = useState<MicrophoneDevice[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const status = useApp((s) => s.microphone);
  const music = useApp((s) => s.live?.music);
  const bpm = useApp((s) => s.live?.musicBpm);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<MicrophoneSettings>("microphone_settings").then(setSettings, (reason) => {
      setError(String(reason));
      setSettings({ on: false, device: null, flashes: 8 });
    });
    invoke<MicrophoneDevice[]>("microphones").then(setDevices, showError);
  }, []);
  const change = (part: Partial<MicrophoneSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...part };
    setSettings(next);
    invoke("set_microphone_settings", { settings: next }).then(() => setError(null), (reason) => setError(String(reason)));
  };
  const missing = settings?.device && devices && !devices.some((d) => d.id === settings.device);
  const problem = error ?? status.error;
  return (
    <dialog ref={dialog} className="sound-settings microphone" onClose={onClose}>
      <div>
        <h2>Microphone</h2>
        <p className="hint">Hertz only listens. The sound is not recorded and never leaves this computer.</p>
        {settings && <>
          <label>
            Listen to
            <select value={settings.device ?? ""} onChange={(e) => change({ device: e.target.value || null })}>
              <option value="">The one the system uses</option>
              {devices?.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
              {missing && <option value={settings.device!}>Not connected, so the system's own is used</option>}
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={settings.on} onChange={(e) => change({ on: e.target.checked })} />
            Always follow the tempo of the music
          </label>
          <p className="hint">Without this, Hertz listens only while Live visuals is on.</p>
          <label>
            Strobes when the music drops
            <select value={settings.flashes} onChange={(e) => change({ flashes: Number(e.target.value) })}>
              {STROBES.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
            </select>
          </label>
          <p className="hint">Flashing lights can cause seizures in people with photosensitive epilepsy.</p>
        </>}
        {problem ? <p className="error" role="alert">{problem}</p>
          : status.device ? <>
            <p>Listening to {status.device}.</p>
            {music && <div className="heard"><Meters music={music} /><output className="bpm">{bpm ? `${bpm.toFixed(1)} BPM` : "No beat"}</output><strong className={music.part}>{PARTS[music.part]}</strong></div>}
          </> : <p>Not listening now.</p>}
        <footer><span /><button className="primary" onClick={() => dialog.current?.close()}>Close</button></footer>
      </div>
    </dialog>
  );
}

export function Meters({ music }: { music: Music }) {
  const bars = [["Bass", music.bass], ["Mid", music.mid], ["High", music.high]] as const;
  return (
    <div className="meters" aria-hidden="true">
      {bars.map(([name, level]) => <span key={name}><i style={{ "--level": level } as CSSProperties} />{name}</span>)}
    </div>
  );
}
