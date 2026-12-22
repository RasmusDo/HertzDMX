import { invoke } from "@tauri-apps/api/core";
import { type FormEvent, useEffect, useRef, useState } from "react";
import type { ArtNetConfig } from "./types";

const blank = (universe: number): ArtNetConfig => ({ enabled: true, ip: "", universe, portAddress: universe - 1 });

export function OutputDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [outputs, setOutputs] = useState<ArtNetConfig[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<ArtNetConfig[]>("outputs")
      .then((saved) => setOutputs(saved.length ? saved : [blank(1)]))
      .catch((reason) => { setError(String(reason)); setOutputs([blank(1)]); });
  }, []);

  const edit = (index: number, change: Partial<ArtNetConfig>) =>
    setOutputs((all) => all?.map((o, i) => (i === index ? { ...o, ...change } : o)) ?? null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    try {
      await invoke("set_outputs", { outputs });
      onClose();
    } catch (reason) {
      setError(String(reason));
    }
  };

  return (
    <dialog ref={dialog} onClose={onClose}>
      <form onSubmit={submit}>
        <h2>Art-Net output</h2>
        <p className="hint">
          Use the IP address and universe shown on your Art-Net device. This computer must be on the same network.
          These settings stay on this computer.
        </p>
        {outputs?.map((output, i) => (
          <fieldset key={i}>
            <label className="check">
              <input type="checkbox" checked={output.enabled} onChange={(e) => edit(i, { enabled: e.target.checked })} />
              On
            </label>
            <label>
              Show universe
              <input type="number" min={1} max={256} required value={output.universe || ""}
                onChange={(e) => edit(i, { universe: e.target.valueAsNumber || 0 })} />
            </label>
            <label>
              Device IP address
              <input required placeholder="2.0.0.10" pattern="\d{1,3}(\.\d{1,3}){3}" title="Four numbers with dots, such as 2.0.0.10"
                value={output.ip} onChange={(e) => edit(i, { ip: e.target.value.trim() })} />
            </label>
            <label title="Net x 256 + subnet x 16 + universe">
              Art-Net universe
              <input type="number" min={0} max={32767} required value={Number.isNaN(output.portAddress) ? "" : output.portAddress}
                onChange={(e) => edit(i, { portAddress: e.target.valueAsNumber })} />
            </label>
            <button type="button" onClick={() => setOutputs(outputs.filter((_, at) => at !== i))}>Remove</button>
          </fieldset>
        ))}
        {error && <p className="error" role="alert">{error}</p>}
        <footer>
          <button type="button" onClick={() => setOutputs([...(outputs ?? []), blank((outputs?.length ?? 0) + 1)])}>Add universe</button>
          <span />
          <button type="button" onClick={() => dialog.current?.close()}>Cancel</button>
          <button className="primary" disabled={!outputs}>Save</button>
        </footer>
      </form>
    </dialog>
  );
}
