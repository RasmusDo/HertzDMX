import { type FormEvent, useEffect, useRef, useState } from "react";
import { deleteLayout, LAYOUTS, ownLayouts, saveLayout } from "./workspace";

/** Layouts belong to this computer, because screens differ. */
export function LayoutsDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [names, setNames] = useState(() => Object.keys(ownLayouts()));
  const [name, setName] = useState("");
  useEffect(() => { if (!dialog.current?.open) dialog.current?.showModal(); }, []);
  const typed = name.trim();
  const taken = (LAYOUTS as string[]).includes(typed);
  const save = (event: FormEvent) => {
    event.preventDefault();
    if (!typed || taken) return;
    saveLayout(typed);
    dialog.current?.close();
  };
  return (
    <dialog ref={dialog} className="backups" onClose={onClose}>
      <form onSubmit={save}>
        <h2>Your layouts</h2>
        <p className="hint">Saves how the panels are arranged now. Layouts stay on this computer.</p>
        <label>Name<input value={name} onChange={(e) => setName(e.target.value)} /></label>
        {taken && <p className="error" role="alert">Hertz already has a layout with this name.</p>}
        {names.length > 0 && (
          <table>
            <tbody>
              {names.map((saved) => (
                <tr key={saved}>
                  <td>{saved}</td>
                  <td>
                    <button type="button" onClick={() => setName(saved)}>Replace</button>{" "}
                    <button type="button" onClick={() => { deleteLayout(saved); setNames(names.filter((other) => other !== saved)); }}>Delete</button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <footer><span /><button type="button" onClick={() => dialog.current?.close()}>Close</button><button className="primary" disabled={!typed || taken}>Save</button></footer>
      </form>
    </dialog>
  );
}
