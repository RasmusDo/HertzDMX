import { useEffect, useRef, useState } from "react";

export interface MenuItem {
  label: string;
  shortcut?: string;
  disabled?: boolean;
  run: () => void;
}

export function Menu({ label, items }: { label: string; items: MenuItem[] }) {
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
    <div className="menu" ref={root}>
      <button aria-expanded={open} onClick={() => setOpen(!open)}>{label}</button>
      {open && (
        <div>
          {items.map((item) => (
            <button key={item.label} disabled={item.disabled} onClick={() => { setOpen(false); item.run(); }}>
              <span>{item.label}</span><kbd>{item.shortcut}</kbd>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
