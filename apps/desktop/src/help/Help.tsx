import { ArrowLeft, ArrowRight, SquareArrowOutUpRight, TriangleAlert, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { applyLayout, type LayoutName, openTab, type PanelId, showPanel, type Tab } from "../workspace";
import "./help.css";
import type { Block, Inline } from "./markdown";
import { pageOf, search, SECTIONS } from "./topics";

/** The dialogs that a page can open. */
export type Dialogs = Record<"output" | "dj" | "microphone" | "agents" | "backups" | "layouts", () => void>;

/** Without a page it shows the list of topics. */
const useHelp = create<{ open: boolean; page: string | null }>(() => ({ open: false, page: null }));
export const useHelpOpen = () => useHelp((s) => s.open);
export const openHelp = (page: string | null = null) => useHelp.setState({ open: true, page });
const closeHelp = () => useHelp.setState({ open: false });
/** Comes back to the page that was open. */
export const toggleHelp = () => useHelp.setState(({ open }) => ({ open: !open }));

/** Where the pages say that a panel is. The stage and the functions are in both, so they open where the user is. */
const HOME: Record<Exclude<PanelId, "stage" | "functions">, Tab> = {
  universe: "setup", patchlist: "setup", add: "setup", properties: "setup", controls: "setup",
  board: "control", scenes: "control", scene: "control", effects: "control", library: "control", block: "control", presets: "control", masters: "control",
  timeline: "control", autoscript: "control", decks: "control",
};
function openPanel(id: PanelId) {
  if (id !== "stage" && id !== "functions") openTab(HOME[id]);
  showPanel(id);
}

/** Stands beside the panels instead of over them, so that the steps can be followed while they are read. */
export function Help({ dialogs }: { dialogs: Dialogs }) {
  const page = pageOf(useHelp((s) => s.page));
  const [query, setQuery] = useState("");
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => { body.current?.scrollTo(0, 0); }, [page]);
  const all = SECTIONS.flatMap(([, ids]) => ids);
  const next = page && pageOf(all[all.indexOf(page.id) + 1] ?? null);
  return (
    <aside className="help" aria-label="Help">
      <header>
        {page ? <button onClick={() => openHelp()}><ArrowLeft size={14} /> All topics</button> : <h2>Help</h2>}
        <span className="space" />
        <button aria-label="Close help" title="Close (F1)" onClick={closeHelp}><X size={14} /></button>
      </header>
      {!page && <input type="search" autoFocus aria-label="Search help" placeholder="Search help" value={query} onChange={(e) => setQuery(e.target.value)} />}
      <div className="help-body" ref={body}>
        {page ? (
          <article>
            <h2>{page.title}</h2>
            {page.blocks.map((block, i) => <Part key={i} block={block} dialogs={dialogs} />)}
            {next && <button className="help-next" onClick={() => openHelp(next.id)}>Next: {next.title} <ArrowRight size={14} /></button>}
          </article>
        ) : query.trim() ? <Results query={query} /> : SECTIONS.map(([name, ids]) => (
          <section key={name}>
            <h3>{name}</h3>
            <ul>{ids.map((id) => <li key={id}><button onClick={() => openHelp(id)}>{pageOf(id)?.title}</button></li>)}</ul>
          </section>
        ))}
      </div>
    </aside>
  );
}

function Results({ query }: { query: string }) {
  const found = search(query);
  if (!found.length) return <p className="hint">No topic has these words. Try fewer or other words.</p>;
  return (
    <ul>
      {found.map(({ page, excerpt }) => (
        <li key={page.id}><button onClick={() => openHelp(page.id)}>{page.title}<small>{excerpt}</small></button></li>
      ))}
    </ul>
  );
}

function Part({ block, dialogs }: { block: Block; dialogs: Dialogs }) {
  const text = (content: Inline[]) => content.map((part, i) => <Words key={i} part={part} dialogs={dialogs} />);
  if ("items" in block) {
    const List = block.type === "steps" ? "ol" : "ul";
    return <List>{block.items.map((item, i) => <li key={i}>{text(item)}</li>)}</List>;
  }
  if (block.type === "heading") return <h3>{text(block.content)}</h3>;
  if (block.type === "note") return <div className="help-note"><TriangleAlert size={15} /><p>{text(block.content)}</p></div>;
  return <p>{text(block.content)}</p>;
}

function Words({ part, dialogs }: { part: Inline; dialogs: Dialogs }): ReactNode {
  if (part.type === "label") return <strong>{part.text}</strong>;
  if (part.type === "key") return <kbd>{part.text}</kbd>;
  if (part.type !== "link") return part.text;
  const [where, what] = part.to.split(":") as [string, string];
  const go = () => {
    if (where === "help") openHelp(what);
    else if (where === "panel") openPanel(what as PanelId);
    else if (where === "tab") openTab(what as Tab);
    else if (where === "layout") applyLayout(what as LayoutName);
    else if (where === "dialog") dialogs[what as keyof Dialogs]();
  };
  return (
    <button className="help-link" title={where === "help" ? undefined : "Opens it in Hertz"} onClick={go}>
      {part.text}{where !== "help" && <SquareArrowOutUpRight size={11} />}
    </button>
  );
}
