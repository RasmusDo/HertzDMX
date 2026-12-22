import { invoke } from "@tauri-apps/api/core";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { attempt, fileName, showError, showOpened, useApp } from "./store";
import type { Backup } from "./types";

const restore = (id: string) => attempt(async () => {
  const missing = await invoke<string[]>("restore_backup", { id });
  await showOpened(missing);
});

const when = (time: number) => new Date(time).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });

function Dialog({ onClose, children }: { onClose: () => void; children: (close: () => void) => ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    // Otherwise the browser picks the first button, which may be the one that gives up the work.
    dialog.current?.querySelector<HTMLElement>(".primary")?.focus();
  }, []);
  return <dialog ref={dialog} className="backups" onClose={onClose}><div>{children(() => dialog.current?.close())}</div></dialog>;
}

/** Offers the work that was not saved when Hertz last closed. Shows itself when there is any. */
export function RecoveryDialog() {
  const recovered = useApp((s) => s.recovered);
  if (!recovered) return null;
  const decline = () => {
    useApp.setState({ recovered: null });
    invoke("decline_recovery").catch(showError);
  };
  return (
    <Dialog onClose={decline}>
      {(close) => <>
        <h2>Restore unsaved changes?</h2>
        <p>
          Hertz closed before the changes to <strong>{fileName(recovered.path)}</strong> were saved.
          The last copy is from {when(recovered.time)}.
        </p>
        <p className="hint">Your project file stays as it is until you save. The copy also stays under File, Restore a backup.</p>
        <footer>
          <span />
          <button onClick={close}>Don't restore</button>
          <button className="primary" onClick={() => void restore(recovered.id)}>Restore</button>
        </footer>
      </>}
    </Dialog>
  );
}

export function BackupsDialog({ onClose }: { onClose: () => void }) {
  const [backups, setBackups] = useState<Backup[] | null>(null);
  useEffect(() => { invoke<Backup[]>("backups").then(setBackups, showError); }, []);
  return (
    <Dialog onClose={onClose}>
      {(close) => <>
        <h2>Restore a backup</h2>
        <p className="hint">
          Hertz keeps a copy each time you save and every 10 minutes while you work. Your project file stays as it is until you save.
          Backups stay on this computer.
        </p>
        <div className="scroll">
          {backups?.length === 0 && <p className="hint">There are no backups yet.</p>}
          <table>
            <tbody>
              {backups?.map((backup) => (
                <tr key={backup.id}>
                  <td>{when(backup.time)}</td>
                  <td title={backup.path ?? undefined}>{fileName(backup.path)}</td>
                  <td><button onClick={() => { close(); void restore(backup.id); }}>Restore</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <footer><span /><button onClick={close}>Close</button></footer>
      </>}
    </Dialog>
  );
}
