import { ChevronDown, ChevronRight } from "lucide-react";
import { useId, useState } from "react";
import type { Time } from "./types";

/** A text box that keeps what is typed to itself until Enter or a click elsewhere. */
export function TextField({ label, value, onChange, numeric, empty, options, placeholder }: {
  label: string; value: string; onChange: (value: string) => void; numeric?: boolean;
  /** Whether it may be cleared. */
  empty?: boolean;
  /** Suggestions to pick from. */
  options?: string[]; placeholder?: string;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const list = useId();
  return (
    <>
      <input list={options && list} placeholder={placeholder} aria-label={label} title={label} inputMode={numeric ? "decimal" : undefined} className={numeric ? "number" : undefined}
        value={typed ?? value} onFocus={(e) => e.target.select()} onChange={(e) => setTyped(e.target.value)}
        onBlur={() => { if (typed !== null && (typed.trim() || empty) && typed.trim() !== value) onChange(typed.trim()); setTyped(null); }}
        onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />
      {options && <datalist id={list}>{options.map((option) => <option key={option} value={option} />)}</datalist>}
    </>
  );
}

/** The folder something is listed in. Typing a new name makes a new folder. */
export function FolderField({ value, folders, onChange }: { value: string; folders: string[]; onChange: (folder: string) => void }) {
  return <TextField empty label="Folder" placeholder="No folder" value={value} options={[...new Set(folders.filter(Boolean))].sort()} onChange={onChange} />;
}

/** Splits a list into its folders by name, with what is in no folder first. */
export function byFolder<T>(items: T[], folderOf: (item: T) => string): [folder: string, items: T[]][] {
  const folders = new Map<string, T[]>();
  for (const item of items) folders.set(folderOf(item), [...(folders.get(folderOf(item)) ?? []), item]);
  return [...folders].sort(([a], [b]) => Number(!!a) - Number(!!b) || a.localeCompare(b, undefined, { numeric: true }));
}

/** Which folders are closed. */
export function useClosed() {
  const [closed, setClosed] = useState<string[]>([]);
  return {
    isClosed: (folder: string) => closed.includes(folder),
    toggle: (folder: string) => setClosed(closed.includes(folder) ? closed.filter((f) => f !== folder) : [...closed, folder]),
  };
}

export function FolderButton({ name, count, closed, onClick }: { name: string; count: number; closed: boolean; onClick: () => void }) {
  return (
    <button className="folder" aria-expanded={!closed} onClick={onClick}>
      {closed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}{name}<span className="hint">{count}</span>
    </button>
  );
}

export function NumberField({ label, value, min, max, onChange }: {
  label: string; value: number; min: number; max: number; onChange: (value: number) => void;
}) {
  return (
    <TextField numeric label={label} value={String(Math.round(value * 100) / 100)} onChange={(text) => {
      const number = Number(text.replace(",", "."));
      if (Number.isFinite(number)) onChange(Math.min(max, Math.max(min, number)));
    }} />
  );
}

/** Seconds or beats. Changing the unit keeps the number. */
export function TimeField({ label, value, onChange }: { label: string; value: Time; onChange: (value: Time) => void }) {
  const shown = value.unit === "ms" ? value.value / 1000 : value.value;
  const time = (unit: Time["unit"], number: number): Time => ({ unit, value: unit === "ms" ? number * 1000 : number });
  return (
    <span className="time">
      <NumberField label={label} value={shown} min={0} max={3600} onChange={(number) => onChange(time(value.unit, number))} />
      <select aria-label={`${label} unit`} value={value.unit} onChange={(e) => onChange(time(e.target.value as Time["unit"], shown))}>
        <option value="ms">s</option>
        <option value="beats">beats</option>
      </select>
    </span>
  );
}
