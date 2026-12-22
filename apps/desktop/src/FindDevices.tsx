import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { Found, FoundDevice } from "./types";

/** Lists the Art-Net devices that answer, so that nobody has to type an address. */
export function FindDevices({ onPick, onClose }: { onPick: (device: FoundDevice) => void; onClose: () => void }) {
  /** Goes up with every search. */
  const [search, setSearch] = useState(0);
  /** Null while searching. */
  const [result, setResult] = useState<Found | { error: string } | null>(null);

  useEffect(() => {
    let current = true;
    setResult(null);
    invoke<Found>("find_devices").then(
      (found) => { if (current) setResult(found); },
      (reason) => { if (current) setResult({ error: String(reason) }); },
    );
    return () => { current = false; };
  }, [search]);

  return (
    <section className="found" aria-label="Art-Net devices">
      <div className="bar">
        <strong>Art-Net devices</strong>
        <span className="space" />
        <button type="button" disabled={!result} onClick={() => setSearch(search + 1)}>Search again</button>
        <button type="button" onClick={onClose}>Close list</button>
      </div>
      <div aria-live="polite"><Result result={result} onPick={onPick} /></div>
    </section>
  );
}

function Result({ result, onPick }: { result: Found | { error: string } | null; onPick: (device: FoundDevice) => void }) {
  if (!result) return <p className="hint">Searching all networks for a few seconds. This sends no DMX.</p>;
  if ("error" in result) return <p className="error">{result.error}</p>;
  const { devices, advice } = result;
  if (!devices.length) return <p className="hint">No device answered. {advice}</p>;
  return (
    <>
      <ul>
        {devices.map((device) => (
          <li key={device.ip}>
            <div>
              <span>{device.name}</span>
              <small>{device.ip}{universesOf(device)}</small>
              {device.problem && <small className="problem">{device.problem}</small>}
            </div>
            {/* An address on another network cannot work before the device is changed. */}
            {device.reachable && <button type="button" aria-label={`Use ${device.name} at ${device.ip}`} onClick={() => onPick(device)}>Use</button>}
          </li>
        ))}
      </ul>
      <details>
        <summary>Is a device missing?</summary>
        <p className="hint">{advice}</p>
      </details>
    </>
  );
}

function universesOf({ universes }: FoundDevice) {
  if (!universes.length) return "";
  return `, Art-Net ${universes.length === 1 ? "universe" : "universes"} ${universes.join(", ")}`;
}
