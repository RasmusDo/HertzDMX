import { invoke } from "@tauri-apps/api/core";
import { Download } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { channels } from "./AddFixtures";
import { showError } from "./store";
import type { FixtureSummary, ShareFixture } from "./types";

/** Searches GDTF Share with the user's own account. */
export function ShareSearch({ onDownloaded }: { onDownloaded: (fixture: FixtureSummary) => void }) {
  /** Undefined until the engine has answered. */
  const [user, setUser] = useState<string | null | undefined>(undefined);
  useEffect(() => { invoke<string | null>("share_user").then(setUser, showError); }, []);
  if (user === undefined) return <p className="hint">Connecting</p>;
  if (user === null) return <SignIn onSignedIn={setUser} />;
  const signOut = () => invoke("share_sign_out").then(() => setUser(null), showError);
  return (
    <>
      <div className="bar">
        <span className="hint name">Signed in as {user}</span>
        <button onClick={() => void signOut()}>Sign out</button>
      </div>
      <Results onDownloaded={onDownloaded} />
    </>
  );
}

function SignIn({ onSignedIn }: { onSignedIn: (user: string) => void }) {
  const [user, setUser] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await invoke("share_sign_in", { user: user.trim(), password });
      onSignedIn(user.trim());
    } catch (reason) {
      setError(String(reason));
      setPassword("");
      setBusy(false);
    }
  };

  return (
    <form className="add" onSubmit={(e) => void submit(e)}>
      <p className="hint wide">
        GDTF Share has fixture files from manufacturers and other users. Sign in with your own free account from gdtf-share.com.
        Hertz sends your password only to GDTF Share and forgets it when you close Hertz.
      </p>
      <label className="wide">
        User name
        <input required autoComplete="off" autoCapitalize="off" spellCheck={false} value={user} onChange={(e) => setUser(e.target.value)} />
      </label>
      <label className="wide">
        Password
        <input required type="password" autoComplete="off" value={password} onChange={(e) => setPassword(e.target.value)} />
      </label>
      {error && <p className="error wide" role="alert">{error}</p>}
      <button className="primary wide" disabled={busy}>{busy ? "Signing in" : "Sign in"}</button>
    </form>
  );
}

function Results({ onDownloaded }: { onDownloaded: (fixture: FixtureSummary) => void }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<ShareFixture[] | null>(null);
  const [downloading, setDownloading] = useState<number | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    let current = true;
    // Searches run one after another, so wait until the typing pauses.
    const timer = setTimeout(() => {
      invoke<ShareFixture[]>("share_search", { query }).then(
        (result) => { if (current) { setFound(result); setError(""); } },
        (reason) => { if (current) setError(String(reason)); },
      );
    }, 200);
    return () => { current = false; clearTimeout(timer); };
  }, [query]);

  const download = async (fixture: ShareFixture) => {
    setDownloading(fixture.revisionId);
    setError("");
    try {
      onDownloaded(await invoke<FixtureSummary>("share_download", { revisionId: fixture.revisionId }));
    } catch (reason) {
      setError(String(reason));
    }
    setDownloading(null);
  };

  return (
    <>
      <input type="search" aria-label="Search GDTF Share" placeholder="Search name or manufacturer" value={query} onChange={(e) => setQuery(e.target.value)} />
      {error && <p className="error" role="alert">{error}</p>}
      {!found && !error && <p className="hint">Loading the list</p>}
      <ul className="fixture-list">
        {found?.map((f) => (
          <li key={f.revisionId}>
            <div>
              <span>{f.name}{f.revision && ` (${f.revision})`}</span>
              <small>{f.manufacturer}, {channels(f.modes)}{f.rating !== null && `, rated ${f.rating.toFixed(1)} of 5`}</small>
              <small>{f.uploader === "manufacturer" ? "Uploaded by the manufacturer" : `Uploaded by a user${f.creator && `, ${f.creator}`}`}</small>
            </div>
            <button aria-label={`Download ${f.name}`} title="Download to the library" disabled={downloading !== null} onClick={() => void download(f)}>
              {downloading === f.revisionId ? "Downloading" : <Download size={13} />}
            </button>
          </li>
        ))}
        {found?.length === 0 && <li className="hint">Nothing on GDTF Share matches.</li>}
      </ul>
    </>
  );
}
