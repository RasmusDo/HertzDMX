import { ask } from "@tauri-apps/plugin-dialog";
import { type FormEvent, useState } from "react";
import { controlsOf } from "./attributes";
import { FolderField, TextField } from "./fields";
import { LaserLimits } from "./LaserLimits";
import { Plan } from "./Plan";
import { send, showError, useApp } from "./store";
import type { Command, Fixture, LaserLimits as Limits, Orientation } from "./types";
import { wholeLights } from "./zones";

function Readdress({ fixtures }: { fixtures: Fixture[] }) {
  const first = fixtures[0]!;
  const [universe, setUniverse] = useState(first.universe);
  const [address, setAddress] = useState(first.address);
  const [gap, setGap] = useState(0);
  const [overflow, setOverflow] = useState(false);
  const several = fixtures.length > 1;
  const command: Command = { type: "readdressAll", fixtures: fixtures.map((f) => f.id), universe, address, gap, overflow };
  const changed = universe !== first.universe || address !== first.address || gap > 0 || overflow;
  const apply = (event: FormEvent) => {
    event.preventDefault();
    send(command);
  };
  return (
    <form className="add" onSubmit={apply}>
      <label>
        Universe
        <input type="number" min={1} max={256} required value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
      </label>
      <label>
        {several ? "First address" : "Address"}
        <input type="number" min={1} max={512} required value={address || ""} onChange={(e) => setAddress(e.target.valueAsNumber || 0)} />
      </label>
      {several && (
        <label title="Unused channels between two lights">
          Gap
          <input type="number" min={0} max={511} required value={gap} onChange={(e) => setGap(e.target.valueAsNumber || 0)} />
        </label>
      )}
      {several && (
        <label className="check wide">
          <input type="checkbox" checked={overflow} onChange={(e) => setOverflow(e.target.checked)} />Continue in next universe
        </label>
      )}
      <Plan command={changed && universe && address ? command : null} />
      <button className={several ? "wide" : ""} title={several ? "In the order you picked the lights" : undefined}
        disabled={!several && universe === first.universe && address === first.address}>{several ? "Readdress" : "Move"}</button>
    </form>
  );
}

/** The same as the engine gives to a new laser. */
const NEW_LIMITS: Limits = { size: 0.5, sizeDirection: "unknown", brightness: 0.5, pan: [0.25, 0.75], tilt: [0.25, 0.75], programs: false };

async function treatAsLaser(fixtures: Fixture[], laser: boolean) {
  const sure = laser || await ask("It loses its limits and lights up at once if the show has it on, even while the lasers are cut. Only do this if it is not a laser.", {
    title: "Stop treating it as a laser?", kind: "warning", okLabel: "Not a laser", cancelLabel: "Keep as laser",
  });
  if (!sure) return;
  for (const f of fixtures) if (!!f.limits !== laser) send({ type: "setLimits", fixtures: [f.id], limits: laser ? NEW_LIMITS : null });
}

const TURNS: [keyof Orientation, string][] = [["invertPan", "Invert pan"], ["invertTilt", "Invert tilt"], ["swap", "Swap pan and tilt"]];

export function Properties() {
  const show = useApp((s) => s.show);
  // A zone has no address or mode of its own, so this is always about the whole light.
  const selected = useApp((s) => s.selection);
  const selection = wholeLights(selected);
  // In the order they were picked, which is also the order of numbers and addresses.
  const fixtures = selection.flatMap((id) => show?.project.fixtures.filter((f) => f.id === id) ?? []);
  const first = fixtures[0];
  if (!show || !first) return <p className="panel hint">Select one or more lights to change them.</p>;
  const only = fixtures.length === 1 ? first : undefined;
  const same = fixtures.every((f) => f.profileId === first.profileId);
  const profile = same ? show.project.profiles.find((p) => p.id === first.profileId) : undefined;
  const mode = profile?.modes[first.mode];
  const moves = fixtures.some((f) => {
    const own = show.project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode];
    return own && controlsOf(own).some((c) => c.attribute === "pan" || c.attribute === "tilt");
  });
  const lasers = fixtures.filter((f) => f.limits);
  const modeOf = (f: Fixture) => show.project.profiles.find((p) => p.id === f.profileId)?.modes[f.mode];
  const alwaysLaser = fixtures.some((f) => show.project.profiles.find((p) => p.id === f.profileId)?.categories?.includes("Laser"));
  const labels = new Map(mode && controlsOf(mode).map((c) => [c.attribute, c.label]));
  return (
    <div className="panel">
      <strong>{only?.name ?? `${fixtures.length} lights selected`}</strong>
      {profile && <span className="hint">{profile.manufacturer} {profile.name}</span>}
      <label>
        {only ? "Name" : "Name for all, numbered"}
        <TextField label="Name" value={only?.name ?? ""} onChange={(name) => send({ type: "rename", fixtures: selection, name })} />
      </label>
      <label>
        Folder
        <FolderField value={fixtures.every((f) => f.folder === first.folder) ? first.folder : ""} folders={show.project.fixtures.map((f) => f.folder)}
          onChange={(folder) => send({ type: "setFolder", fixtures: selection, folder })} />
      </label>
      {profile && (
        <label>
          Mode
          <select value={fixtures.every((f) => f.mode === first.mode) ? first.mode : ""} onChange={(e) => send({ type: "setMode", fixtures: selection, mode: Number(e.target.value) })}>
            <option value="" disabled hidden>Different modes</option>
            {profile.modes.map((m, i) => <option key={i} value={i}>{m.name} ({m.channels.length} ch)</option>)}
          </select>
        </label>
      )}
      <Readdress key={fixtures.map((f) => `${f.id}/${f.universe}/${f.address}`).join()} fixtures={fixtures} />
      {moves && (
        <div className="bar">
          {TURNS.map(([part, label]) => (
            <label key={part} className="check">
              <input type="checkbox" checked={first.orientation[part]}
                onChange={(e) => send({ type: "setOrientation", fixtures: selection, orientation: { ...first.orientation, [part]: e.target.checked } })} />{label}
            </label>
          ))}
        </div>
      )}
      {!alwaysLaser && (
        <label className="check" title="Gives it limits, and keeps it off until you turn the lasers on">
          <input type="checkbox" checked={lasers.length === fixtures.length}
            onChange={(e) => void treatAsLaser(fixtures, e.target.checked).catch(showError)} />Treat as a laser
        </label>
      )}
      {lasers.length > 0 && <LaserLimits lasers={lasers} modes={lasers.flatMap((f) => modeOf(f) ?? [])} />}
      {only && mode && (
        <table>
          <thead><tr><th>Address</th><th>Function</th></tr></thead>
          <tbody>
            {mode.channels.map((channel, i) => (
              <tr key={i}><td>{only.address + i}</td><td>{labels.get(channel.attribute) ?? "Unused"}{channel.fine > 0 && " fine"}</td></tr>
            ))}
          </tbody>
        </table>
      )}
      {profile && !alwaysLaser && !lasers.length && (
        <button title="Change what the channels do and where the zones are" onClick={() => useApp.setState({ adjusting: { profile, mode: first.mode, light: first.id } })}>Adjust channels and zones</button>
      )}
      <button onClick={() => send({ type: "unpatch", fixtures: selection })}>Delete {only ? "light" : `${fixtures.length} lights`}</button>
    </div>
  );
}
