import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { NumberField } from "./fields";
import { showError, useApp } from "./store";
import type { SoundDevice, SoundSettings } from "./types";

/** Changes apply at once, so they can be heard while a timeline plays. */
export function SoundDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [settings, setSettings] = useState<SoundSettings | null>(null);
  const [devices, setDevices] = useState<SoundDevice[]>([]);
  const [error, setError] = useState<string | null>(null);
  const status = useApp((s) => s.sound);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<SoundSettings>("sound_settings").then(setSettings, (reason) => {
      setError(String(reason));
      setSettings({ device: null, volume: 1, lightDelayMs: 0 });
    });
    invoke<SoundDevice[]>("sound_devices").then(setDevices, showError);
  }, []);
  const change = (part: Partial<SoundSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...part };
    setSettings(next);
    invoke("set_sound_settings", { settings: next }).then(() => setError(null), (reason) => setError(String(reason)));
  };
  const missing = settings?.device && !devices.some((d) => d.id === settings.device);
  return (
    <dialog ref={dialog} className="sound-settings" onClose={onClose}>
      <div>
        <h2>Sound settings</h2>
        <p className="hint">These stay on this computer.</p>
        {settings && <>
          <label>
            Sound card
            <select value={settings.device ?? ""} onChange={(e) => change({ device: e.target.value || null })}>
              <option value="">The one the system uses</option>
              {devices.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
              {missing && <option value={settings.device!}>Not connected, so the system's own is used</option>}
            </select>
          </label>
          <label>
            Volume {Math.round(settings.volume * 100)}%
            <input type="range" min={0} max={1} step={0.01} value={settings.volume} onChange={(e) => change({ volume: e.target.valueAsNumber })} />
          </label>
          <label>
            Light delay in milliseconds
            <NumberField label="Light delay in milliseconds" min={-1000} max={1000} value={settings.lightDelayMs} onChange={(lightDelayMs) => change({ lightDelayMs })} />
          </label>
          <p className="hint">Raise the delay when the lights come before the sound, for example with wireless speakers. Below zero makes the lights earlier.</p>
        </>}
        {status.device && <p>Playing on {status.device}.</p>}
        {(error ?? status.error) && <p className="error" role="alert">{error ?? status.error}</p>}
        <footer><span /><button className="primary" onClick={() => dialog.current?.close()}>Close</button></footer>
      </div>
    </dialog>
  );
}
