import { invoke } from "@tauri-apps/api/core";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { Trash2 } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { openContextMenu } from "./ContextMenu";
import { Plan } from "./Plan";
import { ShareSearch } from "./ShareSearch";
import { send, showError, useApp } from "./store";
import type { Command, FixtureProfile, FixtureSummary, Imported } from "./types";

export const channels = (modes: FixtureSummary["modes"]) => {
  const counts = [...new Set(modes.map((m) => m.channels))].sort((a, b) => a - b);
  return `${counts.length > 3 ? `${counts[0]} to ${counts.at(-1)}` : counts.join(", ")} ch`;
};

export function AddFixtures() {
  const [source, setSource] = useState<"library" | "share">("library");
  const [picked, setPicked] = useState<FixtureSummary | null>(null);
  /** Changes when a light was adjusted, to show it as it is now. */
  const [version, setVersion] = useState(0);
  const pick = (fixture: FixtureSummary | null) => {
    setPicked(fixture);
    setSource("library");
  };
  return (
    <div className="panel library">
      <div className="bar">
        <button aria-pressed={source === "library"} onClick={() => setSource("library")}>Library</button>
        <button aria-pressed={source === "share"} onClick={() => setSource("share")}>GDTF Share</button>
      </div>
      {source === "share" ? <ShareSearch onDownloaded={pick} /> : <LibrarySearch adjusted={version} picked={picked} onPick={pick} />}
      {source === "library" && <PatchForm key={`${picked?.id}/${version}`} fixture={picked} onAdjusted={(fixture) => { setPicked(fixture); setVersion((v) => v + 1); }} />}
    </div>
  );
}

function LibrarySearch({ adjusted, picked, onPick }: { adjusted: number; picked: FixtureSummary | null; onPick: (fixture: FixtureSummary | null) => void }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<FixtureSummary[] | null>(null);
  const [message, setMessage] = useState("");
  const [version, setVersion] = useState(0);

  useEffect(() => {
    let current = true;
    invoke<FixtureSummary[]>("library_search", { query }).then((result) => { if (current) setFound(result); }, showError);
    return () => { current = false; };
  }, [query, version, adjusted]);

  const importFiles = async () => {
    const paths = await open({ multiple: true, filters: [{ name: "Fixtures", extensions: ["gdtf", "json", "zip"] }] });
    if (!paths) return;
    setMessage("Importing");
    try {
      const { added, errors } = await invoke<Imported>("library_import", { paths });
      const more = errors.length > 3 ? ` and ${errors.length - 3} more problems` : "";
      setMessage([`Imported ${added.length} ${added.length === 1 ? "fixture" : "fixtures"}.`, ...errors.slice(0, 3)].join(" ") + more);
      if (added[0]) onPick(added[0]);
      setVersion((v) => v + 1);
    } catch (error) {
      setMessage(String(error));
    }
  };

  const remove = async (fixture: FixtureSummary) => {
    const sure = await ask("Lights that are already in a project keep working.", {
      title: `Delete ${fixture.name} from the library?`, kind: "warning", okLabel: "Delete", cancelLabel: "Keep",
    });
    if (!sure) return;
    try {
      await invoke("library_delete", { id: fixture.id });
      if (picked?.id === fixture.id) onPick(null);
      setVersion((v) => v + 1);
    } catch (error) {
      showError(error);
    }
  };

  return (
    <>
      <div className="bar">
        <input type="search" aria-label="Search fixtures" placeholder="Search name or manufacturer" value={query} onChange={(e) => setQuery(e.target.value)} />
        <button title="Adds .gdtf, Open Fixture Library .json or .zip files" onClick={() => void importFiles().catch(showError)}>Import</button>
      </div>
      {message && <p className="hint" role="status">{message}</p>}
      <ul className="fixture-list">
        {found?.map((f) => (
          <li key={f.id} className={picked?.id === f.id ? "selected" : ""} onContextMenu={(e) => {
            if (f.own) openContextMenu(e, [{ label: "Delete from the library", danger: true, run: () => void remove(f).catch(showError) }]);
          }}>
            <button aria-pressed={picked?.id === f.id} onClick={() => onPick(f)}>
              <span>{f.name}</span>
              <small>{f.manufacturer}, {channels(f.modes)}{f.id.startsWith("custom/") && ", adjusted by you"}</small>
            </button>
            {f.own && <button aria-label={`Delete ${f.name}`} title="Delete from the library" onClick={() => void remove(f).catch(showError)}><Trash2 size={12} /></button>}
          </li>
        ))}
        {found?.length === 0 && <li className="hint">No fixture matches. You can import a file or search GDTF Share.</li>}
      </ul>
    </>
  );
}

function PatchForm({ fixture, onAdjusted }: { fixture: FixtureSummary | null; onAdjusted: (fixture: FixtureSummary) => void }) {
  const [mode, setMode] = useState(0);
  const [name, setName] = useState("");
  const [count, setCount] = useState(1);
  const [universe, setUniverse] = useState(1);
  const [address, setAddress] = useState("");
  const [gap, setGap] = useState(0);
  const [overflow, setOverflow] = useState(false);

  const [profile, setProfile] = useState<FixtureProfile | null>(null);
  // The form is made anew for every fixture, so this never holds the profile of another one.
  useEffect(() => {
    if (fixture) invoke<FixtureProfile>("library_profile", { id: fixture.id }).then(setProfile, showError);
  }, [fixture]);
  const command: Command | null = profile && count && universe
    ? { type: "patch", profile, mode, name, count, universe, address: address ? Number(address) : null, gap, overflow } : null;

  const adjust = () => profile && useApp.setState({
    adjusting: {
      profile, mode, light: null,
      onSaved: ({ id, manufacturer, name, modes }) => onAdjusted({ ...fixture!, id, manufacturer, name, own: true, modes: modes.map((m) => ({ name: m.name, channels: m.channels.length })) }),
    },
  });
  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!command) return;
    send(command);
    setAddress("");
  };

  return (
    <form className="add patch-form" onSubmit={add}>
      <label className="half">
        Mode
        <select disabled={!fixture} value={mode} onChange={(e) => setMode(Number(e.target.value))}>
          {fixture?.modes.map((m, i) => <option key={i} value={i}>{m.name} ({m.channels} ch)</option>) ?? <option value={0}>None chosen</option>}
        </select>
      </label>
      <label className="half">
        Name
        <input value={name} placeholder={fixture?.name} onChange={(e) => setName(e.target.value)} />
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
      {count > 1 && (
        <>
          <label title="Unused channels between two lights">
            Gap
            <input type="number" min={0} max={511} required value={gap} onChange={(e) => setGap(e.target.valueAsNumber || 0)} />
          </label>
          <label className="check next" title="Goes on in the next universe when this one is full">
            <input type="checkbox" checked={overflow} onChange={(e) => setOverflow(e.target.checked)} />Continue in next universe
          </label>
        </>
      )}
      <button className="primary wide" disabled={!command}>Add to patch</button>
      {profile && !profile.categories?.includes("Laser") && (
        <button type="button" className="wide" title="Change what the channels do and where the zones are" onClick={adjust}>Adjust channels and zones</button>
      )}
      <Plan command={command} />
    </form>
  );
}
