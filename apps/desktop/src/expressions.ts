/** A light's value from 0 to 1, and what its ends mean in degrees if that is known. */
export interface Current { value: number; degrees?: [number, number] }

const NUMBER = String.raw`(\d+(?:[.,]\d+)?|[.,]\d+)\s*(%|°|deg)?`;
const TERM = new RegExp(`^(-?)${NUMBER}(?:\\s*([+*/])\\s*(\\d+(?:[.,]\\d+)?))?$`, "i");
const CHANGE = new RegExp(`^([+\\-*/])\\s*${NUMBER}$`, "i");
const read = (text: string) => Number(text.replace(",", "."));

/** One written value, such as 128, 50%, 90° or 255/2. */
function term(text: string, { degrees }: Current): number | null {
  const match = TERM.exec(text.trim());
  if (!match) return null;
  const [, minus, digits, unit, operator, other] = match;
  let number = read(digits!) * (minus ? -1 : 1);
  if (operator === "+") number += read(other!);
  if (operator === "*") number *= read(other!);
  if (operator === "/") number /= read(other!);
  if (unit === "%") return number / 100;
  if (!unit) return number / 255;
  return degrees && degrees[0] !== degrees[1] ? (number - degrees[0]) / (degrees[1] - degrees[0]) : null;
}

/** "+10" and the like, which change what each light already has. */
function change(text: string, { value, degrees }: Current): number | null {
  const match = CHANGE.exec(text.trim());
  if (!match) return null;
  const [, operator, digits, unit] = match;
  const number = read(digits!);
  if (operator === "*") return unit ? null : value * number;
  if (operator === "/") return unit ? null : value / number;
  if (unit && unit !== "%" && !degrees) return null;
  const range = !unit ? 255 : unit === "%" ? 100 : Math.abs(degrees![1] - degrees![0]);
  return value + (operator === "+" ? number : -number) / range;
}

/**
 * Turns what someone typed into a value for each light, or null if it makes no sense.
 * "0 to 255" and "0..100%..0" spread over the lights in the order they were picked.
 */
export function evaluate(text: string, lights: Current[]): number[] | null {
  const parts = text.trim().split(/\s*(?:\.\.+|\bto\b|\bthru\b)\s*|(?<=[\d%°])\s*-\s*(?=\d)/i);
  const values = lights.map((light, i) => {
    if (parts.length === 1) return change(text, light) ?? term(text, light);
    const points = parts.map((part) => term(part, light));
    if (points.some((point) => point === null)) return null;
    const at = lights.length > 1 ? (i / (lights.length - 1)) * (points.length - 1) : 0;
    const from = Math.min(points.length - 2, Math.floor(at));
    return points[from]! + (points[from + 1]! - points[from]!) * (at - from);
  });
  if (values.some((value) => value === null || !Number.isFinite(value))) return null;
  return values.map((value) => Math.min(1, Math.max(0, value!)));
}
