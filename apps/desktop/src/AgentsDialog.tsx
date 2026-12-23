import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { appConfig, claudeCode, opencode, STROBE_LIMITS } from "./agents";
import { openHelp } from "./help/Help";
import { useApp } from "./store";
import type { AgentSetup } from "./types";

/** Changes apply at once, and to what agents do from then on. */
export function AgentsDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [setup, setSetup] = useState<AgentSetup | null>(null);
  const [error, setError] = useState<string | null>(null);
  const agents = useApp((s) => s.agents);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    invoke<AgentSetup>("agent_setup").then(setSetup, (reason) => setError(String(reason)));
  }, []);
  const change = (part: { on?: boolean; strobeLimit?: number }) => {
    if (!setup) return;
    const settings = { ...setup.settings, ...part };
    setSetup({ ...setup, settings });
    invoke("set_agent_settings", { on: settings.on, strobeLimit: settings.strobeLimit }).then(() => setError(null), (reason) => setError(String(reason)));
  };
  const problem = error ?? agents.error;
  return (
    <dialog ref={dialog} className="agents" onClose={onClose}>
      <div>
        <h2>AI agents</h2>
        <p className="hint">
          Claude and other AI apps on this computer can look at the open project and build scenes, presets, Touch pages and more in it
          while you watch. Each change is one step for Undo, and Hertz makes a backup before the first one. Agents cannot start scenes,
          turn lasers on or save the project.
        </p>
        {setup && <>
          <label className="check">
            <input type="checkbox" checked={setup.settings.on} onChange={(e) => change({ on: e.target.checked })} />
            Let AI agents change the open project
          </label>
          <label title="Applies to everything that agents make">
            Fastest strobe
            <select value={setup.settings.strobeLimit} onChange={(e) => change({ strobeLimit: Number(e.target.value) })}>
              {STROBE_LIMITS.map(([limit, name]) => <option key={limit} value={limit}>{name}, {limit} flashes a second</option>)}
            </select>
          </label>
          {setup.settings.on && <>
            <h3>Connect an app once</h3>
            <Copy title="Claude Desktop, Cursor and most other apps" hint="Add this to the MCP settings of the app, then start the app again. In Claude Desktop, they are under Settings, Developer, Edit Config." rows={11} text={appConfig(setup)} />
            <Copy title="Claude Code" hint="Run this in a terminal. It holds a key to your project, so do not share it." rows={2} text={claudeCode(setup)} />
            <Copy title="Opencode" hint="Add this to opencode.json in the folder .config/opencode of your user folder, then start Opencode again." rows={12} text={opencode(setup)} />
          </>}
        </>}
        {problem && <p className="error" role="alert">{problem}</p>}
        {agents.done.length > 0 && <>
          <h3>What agents did</h3>
          <ul>
            {agents.done.map((done, i) => (
              <li key={agents.done.length - i}><time>{new Date(done.time).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</time> {done.what}{done.agent && <small>{done.agent}</small>}</li>
            ))}
          </ul>
        </>}
        <footer><button onClick={() => { openHelp("agents"); dialog.current?.close(); }}>Help</button><span /><button className="primary" onClick={() => dialog.current?.close()}>Close</button></footer>
      </div>
    </dialog>
  );
}

function Copy({ title, hint, rows, text }: { title: string; hint: string; rows: number; text: string }) {
  const [copied, setCopied] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const copy = async () => {
    area.current?.select();
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // Not every system lets the window use the clipboard this way.
      document.execCommand("copy");
    }
    setCopied(true);
  };
  return (
    <section>
      <header><strong>{title}</strong><button onClick={() => void copy()}>{copied ? "Copied" : "Copy"}</button></header>
      <p className="hint">{hint}</p>
      <textarea ref={area} readOnly spellCheck={false} aria-label={title} rows={rows} value={text} onFocus={(e) => e.target.select()} />
    </section>
  );
}
