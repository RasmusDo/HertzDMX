import { useState } from "react";
import type { Time } from "./types";

/** A text box that keeps what is typed to itself until Enter or a click elsewhere. */
export function TextField({ label, value, onChange, numeric }: {
  label: string; value: string; onChange: (value: string) => void; numeric?: boolean;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <input aria-label={label} title={label} inputMode={numeric ? "decimal" : undefined} className={numeric ? "number" : undefined}
      value={typed ?? value} onFocus={(e) => e.target.select()} onChange={(e) => setTyped(e.target.value)}
      onBlur={() => { if (typed?.trim() && typed.trim() !== value) onChange(typed.trim()); setTyped(null); }}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />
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
