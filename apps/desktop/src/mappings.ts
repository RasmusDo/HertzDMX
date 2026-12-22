import type { Action, Attribute, Control, ControlMap, Mapping } from "./types";

/** "colourWheel2" becomes "Colour wheel 2". */
export function words(name: string) {
  const text = name.replace(/([A-Z]|\d+)/g, " $1").toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function describe(control: Control): string {
  if (control.type === "key") return `Key ${control.code.replace(/^(Key|Digit)/, "")}`;
  const { address } = control;
  const what =
    address.type === "note" ? `note ${address.note}` : address.type === "pitchBend" ? "pitch bend" : `controller ${address.controller}`;
  return `${control.device}, ${words(control.kind.type).toLowerCase()}, ${what}, channel ${address.channel}`;
}

const nextId = (items: { id: number }[]) => Math.max(0, ...items.map((i) => i.id)) + 1;

export function addMapping(map: ControlMap, control: Control): ControlMap {
  const level = control.type === "midi" && control.kind.type !== "button";
  const mapping: Mapping = {
    id: nextId(map.mappings), layer: null, control, action: { type: level ? "grandMaster" : "blackout" },
    button: "toggle", low: 0, high: 1, pickup: true, feedback: control.type === "midi" ? { off: 0, on: 127, blink: false } : null,
  };
  return { ...map, mappings: [...map.mappings, mapping] };
}

export const changeMapping = (map: ControlMap, id: number, change: Partial<Mapping>): ControlMap => ({
  ...map, mappings: map.mappings.map((m) => (m.id === id ? { ...m, ...change } : m)),
});

export const removeMapping = (map: ControlMap, id: number): ControlMap => ({ ...map, mappings: map.mappings.filter((m) => m.id !== id) });

export function addLayer(map: ControlMap): ControlMap {
  const id = nextId(map.layers);
  return { ...map, layers: [...map.layers, { id, name: `Layer ${id}` }] };
}

/** Mappings on the layer, and mappings that switch it, go with it. */
export const removeLayer = (map: ControlMap, id: number): ControlMap => ({
  layers: map.layers.filter((l) => l.id !== id),
  mappings: map.mappings.filter((m) => m.layer !== id && !(m.action.type === "layer" && m.action.layer === id)),
});

/** The choices in the action list, as text values for a <select>. */
export function actionFrom(value: string, fixtures: number[], attribute: Attribute): Action {
  const [type, id] = value.split(" ");
  if (type === "level") return { type: "level", fixtures, groups: [], attribute };
  if (id === undefined) return { type } as Action;
  const target = type === "layer" || type === "timeline" ? type : ["scene", "nextStep", "pauseScene", "sceneLevel"].includes(type!) ? "scene" : "master";
  return { type, [target]: Number(id) } as Action;
}

export function actionValue(action: Action) {
  if ("layer" in action) return `layer ${action.layer}`;
  if ("scene" in action) return `${action.type} ${action.scene}`;
  if ("timeline" in action) return `timeline ${action.timeline}`;
  if ("master" in action) return `${action.type} ${action.master}`;
  return action.type;
}

const SWITCHES: Action["type"][] = ["blackout", "blind", "preset", "scene", "pauseScene", "timeline", "pauseTimeline", "layer"];
const LEVELS: Action["type"][] = ["grandMaster", "level", "sceneLevel", "groupMaster", "speed"];

/** What kind of control suits an action, as in `Action::shape` in hertz-model. */
export const shape = (action: Action) => (SWITCHES.includes(action.type) ? "switch" : LEVELS.includes(action.type) ? "level" : "trigger");
