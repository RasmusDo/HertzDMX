import { type FormEvent, useState } from "react";
import { send, useApp } from "./store";

export function AddFixtures() {
  const library = useApp((s) => s.library);
  const [profileId, setProfileId] = useState("");
  const [name, setName] = useState("");
  const [count, setCount] = useState(1);
  const [universe, setUniverse] = useState(1);
  const [address, setAddress] = useState("");
  const profile = library.find((p) => p.id === profileId) ?? library[0];

  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!profile) return;
    send({ type: "patch", profile, mode: 0, name, count, universe, address: address ? Number(address) : null });
    setAddress("");
  };

  return (
    <form className="panel add" onSubmit={add}>
      <label className="wide">
        Fixture
        <select value={profile?.id} onChange={(e) => setProfileId(e.target.value)}>
          {library.map((p) => (
            <option key={p.id} value={p.id}>{p.name} ({p.modes[0]?.channels.length} ch)</option>
          ))}
        </select>
      </label>
      <label className="wide">
        Name
        <input value={name} placeholder={profile?.name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label>
        Amount
        <input type="number" min={1} max={512} required value={count || ""} onChange={(e) => setCount(e.target.valueAsNumber || 0)} />
      </label>
      <label>
        Universe
        <input type="number" min={1} max={256} required value={universe || ""} onChange={(e) => setUniverse(e.target.valueAsNumber || 0)} />
      </label>
      <label>
        Address
        <input type="number" min={1} max={512} placeholder="Auto" title="Leave empty to use the next free address" value={address} onChange={(e) => setAddress(e.target.value)} />
      </label>
      <button className="primary wide">Add to patch</button>
    </form>
  );
}
