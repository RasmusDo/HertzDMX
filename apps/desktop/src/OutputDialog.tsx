import { invoke } from "@tauri-apps/api/core";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { FindDevices } from "./FindDevices";
import { following, PROTOCOLS, toDevice, withProtocol } from "./outputs";
import { useApp } from "./store";
import type { ArtNetConfig, NetworkInfo, OutputConfig, SacnConfig } from "./types";

interface Row {
  key: number;
  config: OutputConfig;
  /** Place among the running outputs, until the row is edited. */
  running: number | null;
}

let lastKey = 0;
const newRow = (config: OutputConfig): Row => ({ key: ++lastKey, config, running: null });

/** Only outputs that are on run, in the same order. */
function asRunning(rows: Row[]): Row[] {
  let next = 0;
  return rows.map((row) => ({ ...row, running: row.config.enabled ? next++ : null }));
}

const BYTE = "(25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)";
const IP = `${BYTE}(\\.${BYTE}){3}`;

export function OutputDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [rows, setRows] = useState<Row[] | null>(null);
  const [networks, setNetworks] = useState<NetworkInfo[]>([]);
  const [count, setCount] = useState(1);
  /** The row that a device is looked for. */
  const [finding, setFinding] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    const first = newRow(PROTOCOLS.artNet.blank);
    const fresh = [first];
    invoke<OutputConfig[]>("output_settings")
      .then((saved) => {
        setRows(saved.length ? asRunning(saved.map(newRow)) : fresh);
        if (!saved.length) setFinding(first.key);
      })
      .catch((reason) => { setError(String(reason)); setRows(fresh); });
    // Without the list, sACN can still use all networks.
    invoke<NetworkInfo[]>("output_networks").then(setNetworks).catch(() => {});
  }, []);

  const configs = rows?.map((row) => row.config) ?? [];
  const change = (index: number, config: OutputConfig) =>
    setRows((all) => all?.map((row, i) => (i === index ? { ...row, config, running: null } : row)) ?? null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!rows) return;
    try {
      await invoke("set_output_settings", { settings: configs });
      setRows(asRunning(rows));
      setError(null);
    } catch (reason) {
      setError(String(reason));
    }
  };

  return (
    <dialog ref={dialog} className="outputs" onClose={onClose}>
      <form onSubmit={submit}>
        <h2>DMX output</h2>
        <p className="hint">
          Each output sends one universe over the network. Use the settings shown on your Art-Net or sACN device.
          They stay on this computer.
        </p>
        <div className="rows">
          {rows?.map((row, i) => (
            <fieldset key={row.key}>
              <Fields config={row.config} networks={networks} onChange={(config) => change(i, config)} onFind={() => setFinding(row.key)} />
              <button type="button" onClick={() => setRows(rows.filter((other) => other !== row))}>Remove</button>
              <Status row={row} />
              {finding === row.key && row.config.protocol === "artNet" && (
                <FindDevices onClose={() => setFinding(null)} onPick={(device) => {
                  const others = configs.filter((config) => config !== row.config);
                  if (row.config.protocol === "artNet") change(i, toDevice(row.config, device, others));
                  setFinding(null);
                }} />
              )}
            </fieldset>
          ))}
        </div>
        {error && <p className="error" role="alert">{error}</p>}
        <footer>
          <button type="button" disabled={!rows}
            onClick={() => setRows([...(rows ?? []), ...following(configs, count || 1).map(newRow)])}>
            {count > 1 ? "Add universes" : "Add universe"}
          </button>
          <input type="number" min={1} max={256} aria-label="How many universes to add" value={count || ""}
            onChange={(e) => setCount(e.target.valueAsNumber || 0)} />
          <span />
          <button type="button" onClick={() => dialog.current?.close()}>Close</button>
          <button className="primary" disabled={!rows}>Save</button>
        </footer>
      </form>
    </dialog>
  );
}

function Status({ row }: { row: Row }) {
  const { running, config } = row;
  // Read one at a time, because the list is new on every frame.
  const state = useApp((s) => (running === null ? null : s.live?.outputs[running]?.state ?? null));
  const message = useApp((s) => (running === null ? null : s.live?.outputs[running]?.message ?? null));
  return (
    <p className={`status ${state ?? ""}`}>
      <i />{message ?? (config.enabled ? "Not saved yet. Hertz uses it when you press Save." : "Off")}
    </p>
  );
}

interface FieldsProps<T> { config: T; networks: NetworkInfo[]; onChange: (config: OutputConfig) => void; onFind: () => void }

function Fields({ config, networks, onChange, onFind }: FieldsProps<OutputConfig>) {
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={config.enabled} onChange={(e) => onChange({ ...config, enabled: e.target.checked })} />
        On
      </label>
      <label>
        Protocol
        <select value={config.protocol}
          onChange={(e) => onChange(withProtocol(config, e.target.value as OutputConfig["protocol"]))}>
          {Object.entries(PROTOCOLS).map(([id, { name }]) => <option key={id} value={id}>{name}</option>)}
        </select>
      </label>
      <Whole label="Show universe" min={1} max={256} value={config.universe}
        onChange={(universe) => onChange({ ...config, universe })} />
      {config.protocol === "artNet"
        ? <ArtNetFields config={config} onChange={onChange} onFind={onFind} />
        : <SacnFields config={config} networks={networks} onChange={onChange} />}
    </>
  );
}

function ArtNetFields({ config, onChange, onFind }: Omit<FieldsProps<ArtNetConfig>, "networks">) {
  return (
    <>
      <Address value={config.ip} onChange={(ip) => onChange({ ...config, ip })} />
      <button type="button" onClick={onFind}>Find devices</button>
      <Whole label="Art-Net universe" title="Net x 256 + subnet x 16 + universe, counted from 0" min={0} max={32767}
        value={config.portAddress} onChange={(portAddress) => onChange({ ...config, portAddress })} />
    </>
  );
}

const DEVICE = "device";

function SacnFields({ config, networks, onChange }: Omit<FieldsProps<SacnConfig>, "onFind">) {
  const { ip, network } = config;
  // A saved network stays in the list while it is unplugged.
  const missing = network !== null && !networks.some((n) => n.address === network);
  const send = (to: string) =>
    onChange({ ...config, ip: to === DEVICE ? "" : null, network: to === DEVICE ? null : to || null });
  return (
    <>
      <label>
        Send to
        <select value={ip === null ? network ?? "" : DEVICE} onChange={(e) => send(e.target.value)}>
          <option value="">All networks</option>
          {networks.map((n) => <option key={n.address} value={n.address}>{n.name} ({n.address})</option>)}
          {missing && <option value={network}>{network} (not connected)</option>}
          <option value={DEVICE}>One device</option>
        </select>
      </label>
      {ip !== null && <Address value={ip} onChange={(value) => onChange({ ...config, ip: value })} />}
      <Whole label="sACN universe" min={1} max={63999} value={config.sacnUniverse}
        onChange={(sacnUniverse) => onChange({ ...config, sacnUniverse })} />
      <Whole label="Priority" title="When several computers send the same universe, devices follow the highest priority"
        min={0} max={200} value={config.priority} onChange={(priority) => onChange({ ...config, priority })} />
    </>
  );
}

function Address({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  return (
    <label>
      Device IP address
      <input required placeholder="2.0.0.10" pattern={IP} title="Four numbers from 0 to 255 with dots, such as 2.0.0.10"
        value={value} onChange={(e) => onChange(e.target.value.trim())} />
    </label>
  );
}

interface WholeProps { label: string; title?: string; min: number; max: number; value: number; onChange: (value: number) => void }

function Whole({ label, value, onChange, ...limits }: WholeProps) {
  return (
    <label>
      {label}
      <input type="number" required {...limits} value={Number.isNaN(value) ? "" : value}
        onChange={(e) => onChange(e.target.valueAsNumber)} />
    </label>
  );
}
