import { type MouseEvent, useEffect, useRef, useState } from "react";

export interface MenuItem {
  label: string;
  shortcut?: string;
  disabled?: boolean;
  /** For deleting things. */
  danger?: boolean;
  /** Opens on a right-click on the item. */
  onContextMenu?: (event: MouseEvent) => void;
  run: (event: MouseEvent) => void;
}

export function Menu({ label, items, up, disabled, title }: { label: string; items: MenuItem[]; up?: boolean; disabled?: boolean; title?: string }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (event: Event) => {
      if (event instanceof KeyboardEvent ? event.key === "Escape" : !root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", close, true);
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("pointerdown", close, true);
      document.removeEventListener("keydown", close);
    };
  }, [open]);

  return (
    <div className={up ? "menu up" : "menu"} ref={root}>
      <button title={title} disabled={disabled} aria-expanded={open} onClick={() => setOpen(!open)}>{label}</button>
      {open && (
        <div>
          {items.map((item, i) => (
            <button key={i} disabled={item.disabled} onContextMenu={item.onContextMenu} onClick={(event) => { setOpen(false); item.run(event); }}>
              <span>{item.label}</span><kbd>{item.shortcut}</kbd>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
