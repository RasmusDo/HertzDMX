import { Check } from "lucide-react";
import { type CSSProperties, useEffect, useRef } from "react";
import { ACCENTS, setAccent, useAccent } from "./accent";

/** Changes apply at once, so they can be judged on the panels behind it. */
export function AccentDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const accent = useAccent((s) => s.accent);
  const own = !ACCENTS.some(([, color]) => color === accent);
  useEffect(() => { if (!dialog.current?.open) dialog.current?.showModal(); }, []);
  return (
    <dialog ref={dialog} className="accents" onClose={onClose}>
      <div>
        <h2>Accent color</h2>
        <p className="hint">For buttons, faders and what you have chosen. It stays on this computer. Running scenes are always green, and warnings are always amber or red.</p>
        <div className="swatches" role="group" aria-label="Accent color">
          {ACCENTS.map(([name, color]) => (
            <button key={color} aria-pressed={accent === color} style={{ "--swatch": color } as CSSProperties} onClick={() => setAccent(color)}>
              <i>{accent === color && <Check size={16} />}</i>{name}
            </button>
          ))}
        </div>
        <label className={own ? "own chosen" : "own"}>
          <input type="color" value={accent} onChange={(e) => setAccent(e.target.value)} />Your own color
        </label>
        <footer><span /><button className="primary" onClick={() => dialog.current?.close()}>Done</button></footer>
      </div>
    </dialog>
  );
}
