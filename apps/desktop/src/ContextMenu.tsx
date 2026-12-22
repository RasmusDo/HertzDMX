import { Fragment, type KeyboardEvent, type ReactNode, type SyntheticEvent, useEffect, useLayoutEffect, useRef } from "react";
import { create } from "zustand";
import type { MenuItem } from "./Menu";

/** `null` draws a line between two parts of the menu. A `node` leaves the menu open while it is used. */
export type ContextItem = MenuItem | { node: ReactNode } | null;

const useMenu = create<{ items: ContextItem[]; x: number; y: number; at: Element | null }>(() => ({ items: [], x: 0, y: 0, at: null }));
const close = () => useMenu.setState({ items: [] });

type Point = SyntheticEvent & { clientX: number; clientY: number };

/** Call from `onContextMenu`, which a right-click, the menu key and Shift+F10 all trigger. */
export function openContextMenu(event: Point, items: ContextItem[]) {
  event.preventDefault();
  event.stopPropagation();
  // The keyboard has no position, so the menu opens at the element instead.
  const at = event.currentTarget.getBoundingClientRect();
  const pointed = event.clientX > 0 || event.clientY > 0;
  useMenu.setState({ items, at: event.target as Element, x: pointed ? event.clientX : at.left + 8, y: pointed ? event.clientY : at.top + 8 });
}

/** Mounted once for the whole window. */
export function ContextMenu() {
  const { items, x, y, at } = useMenu();
  const root = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const menu = root.current;
    if (!menu) return;
    // Stays inside the window.
    menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - menu.offsetWidth - 4))}px`;
    menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - menu.offsetHeight - 4))}px`;
    const before = document.activeElement as HTMLElement | null;
    menu.focus();
    return () => { if (menu.contains(document.activeElement) || document.activeElement === document.body) before?.focus(); };
  }, [items, x, y]);
  useLayoutEffect(() => {
    if (!items.length) return;
    // On Linux a tooltip can cover the open menu and catch the click, so they wait until it closes.
    const titles: [Element, string][] = [];
    for (let element = at; element; element = element.parentElement) {
      const title = element.getAttribute("title");
      if (title === null) continue;
      titles.push([element, title]);
      element.removeAttribute("title");
    }
    return () => titles.forEach(([element, title]) => { if (!element.hasAttribute("title")) element.setAttribute("title", title); });
  }, [items, at]);
  useEffect(() => {
    // Text fields keep the menu of the system, with copy and paste.
    const block = (event: MouseEvent) => {
      if (!(event.target as HTMLElement).matches("input:not([type=range]):not([type=checkbox]):not([type=color]), textarea")) event.preventDefault();
    };
    const outside = (event: Event) => { if (!root.current?.contains(event.target as Node)) close(); };
    document.addEventListener("contextmenu", block);
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("wheel", outside, { capture: true, passive: true });
    window.addEventListener("blur", close);
    return () => {
      document.removeEventListener("contextmenu", block);
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("wheel", outside, true);
      window.removeEventListener("blur", close);
    };
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    // Keys must not also reach the lights or the shortcuts behind the menu.
    event.stopPropagation();
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      close();
    }
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const buttons = [...root.current!.querySelectorAll<HTMLElement>("button:not(:disabled), input")];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    buttons[at < 0 ? (step > 0 ? 0 : buttons.length - 1) : (at + step + buttons.length) % buttons.length]?.focus();
  };

  if (!items.length) return null;
  return (
    <div className="context-menu" role="menu" tabIndex={-1} ref={root} onKeyDown={onKeyDown}>
      {items.map((item, i) => (
        <Fragment key={i}>
          {item && "node" in item ? item.node : item ? (
            <button role="menuitem" className={item.danger ? "danger" : undefined} disabled={item.disabled} onClick={(event) => { close(); item.run(event); }}>
              <span>{item.label}</span><kbd>{item.shortcut}</kbd>
            </button>
          ) : <hr />}
        </Fragment>
      ))}
    </div>
  );
}
