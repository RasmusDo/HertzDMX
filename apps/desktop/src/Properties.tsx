import { type FormEvent, useState } from "react";
import { send, useApp } from "./store";
import type { Fixture } from "./types";

function Readdress({ fixture }: { fixture: Fixture }) {
  const [universe, setUniverse] = useState(fixture.universe);
  const [address, setAddress] = useState(fixture.address);
  const apply = (event: FormEvent) => {
    event.preventDefault();
    send({ type: "readdress", fixture: fixture.id, universe, address });
  };
  return (
    <form className="add" onSubmit={apply}>
      <label>
        Universe
        <input type="number" min={1} max={256} required value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
      </label>
      <label>
        Address
        <input type="number" min={1} max={512} required value={address || ""} onChange={(e) => setAddress(e.target.valueAsNumber || 0)} />
      </label>
      <button disabled={universe === fixture.universe && address === fixture.address}>Move</button>
    </form>
  );
}

export function Properties() {
  const show = useApp((s) => s.show);
  const selection = useApp((s) => s.selection);
  if (!show || !selection.length) return <p className="panel hint">Select a light to see its address and channels.</p>;
  const only = selection.length === 1 ? show.project.fixtures.find((f) => f.id === selection[0]) : undefined;
  const profile = show.project.profiles.find((p) => p.id === only?.profileId);
  return (
    <div className="panel">
      <strong>{only?.name ?? `${selection.length} fixtures selected`}</strong>
      {only && profile && (
        <>
          <span className="hint">{profile.manufacturer} {profile.name}</span>
          <Readdress key={`${only.id}/${only.universe}/${only.address}`} fixture={only} />
          <table>
            <thead><tr><th>Address</th><th>Function</th></tr></thead>
            <tbody>
              {profile.modes[only.mode]?.channels.map((channel, i) => (
                <tr key={i}><td>{only.address + i}</td><td className="attribute">{channel.attribute}{channel.fine > 0 && " fine"}</td></tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <button onClick={() => send({ type: "unpatch", fixtures: selection })}>
        Remove {only ? "fixture" : `${selection.length} fixtures`}
      </button>
    </div>
  );
}
