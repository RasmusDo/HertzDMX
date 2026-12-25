import { keyName } from "./keyNames";
import type { Action, Attribute, Control, ControlMap, Mapping, Snapshot } from "./types";

/** "colourWheel2" becomes "Colour wheel 2". */
export function words(name: string) {
  const text = name.replace(/([A-Z]|\d+)/g, " $1").toLowerCase();
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function describe(control: Control): string {
  if (control.type === "key") return `Key ${keyName(control.code)}`;
  const { address } = control;
  const what =
    address.type === "note" ? `note ${address.note}` : address.type === "pitchBend" ? "pitch bend" : `controller ${address.controller}`;
  return `${control.device}, ${words(control.kind.type).toLowerCase()}, ${what}, channel ${address.channel}`;
}

/** Short enough for the corner of a button. */
export function brief(control: Control): string {
  if (control.type === "key") return keyName(control.code);
  const { address } = control;
  return address.type === "note" ? `Note ${address.note}` : address.type === "pitchBend" ? `Bend ${address.channel}` : `CC ${address.controller}`;
}

/** For a control that already has a job, where its kind and channel no longer matter. */
export const called = (control: Control) => (control.type === "key" ? describe(control) : `${brief(control)} on ${control.device}`);

const nextId = (items: { id: number }[]) => Math.max(0, ...items.map((i) => i.id)) + 1;

/** The action can also be chosen later. Until then it is one that suits the control. */
export function addMapping(map: ControlMap, control: Control, action?: Action, button: Mapping["button"] = "toggle"): ControlMap {
  const level = control.type === "midi" && control.kind.type !== "button";
  const mapping: Mapping = {
    id: nextId(map.mappings), layer: null, control, action: action ?? { type: level ? "grandMaster" : "blackout" },
    button, low: 0, high: 1, pickup: true, feedback: control.type === "midi" ? { off: 0, on: 127, blink: false } : null,
  };
  return { ...map, mappings: [...map.mappings, mapping] };
}

export const changeMapping = (map: ControlMap, id: number, change: Partial<Mapping>): ControlMap => ({
  ...map, mappings: map.mappings.map((m) => (m.id === id ? { ...m, ...change } : m)),
});

/** The engine may write the parts of a control or an action in another order. */
const text = (value: object): string => JSON.stringify(value, (_, part: unknown) =>
  (part && typeof part === "object" && !Array.isArray(part) ? Object.fromEntries(Object.entries(part).sort(([a], [b]) => (a < b ? -1 : 1))) : part));

const place = (control: Control) => (control.type === "key" ? control.code : text([control.device, control.address]));

/** Whether it is the same key, button or fader, even if it was learned as another kind. */
export const samePlace = (a: Control, b: Control) => place(a) === place(b);

/** A preset for whichever lights are selected. Keys and MIDI do not know the selection. */
export const needsLights = (action: Action, project: Pick<Snapshot["project"], "presets">) =>
  action.type === "preset" && !action.fixtures.length && !action.groups.length && project.presets.find((p) => p.id === action.preset)?.kind.type === "values";

/** The mappings that do what a button on the screen does. */
export const controlsFor = (map: ControlMap, action: Action): Mapping[] => {
  const any = action.type === "preset" && !action.fixtures.length && !action.groups.length;
  return map.mappings.filter((m) => (any ? m.action.type === "preset" && m.action.preset === action.preset : text(m.action) === text(action)));
};

/** Mappings that make the same control do something else. Those on a layer do not count, because a layer is meant to do that. */
export const clashes = (map: ControlMap, control: Control, action: Action): Mapping[] =>
  map.mappings.filter((m) => m.layer === null && samePlace(m.control, control) && text(m.action) !== text(action));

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
  const target = type === "layer" || type === "timeline" || type === "palette" ? type : ["scene", "nextStep", "pauseScene", "sceneLevel"].includes(type!) ? "scene" : "master";
  return { type, [target]: Number(id) } as Action;
}

export function actionValue(action: Action) {
  if ("layer" in action) return `layer ${action.layer}`;
  if ("palette" in action) return `palette ${action.palette}`;
  if ("scene" in action) return `${action.type} ${action.scene}`;
  if ("timeline" in action) return `timeline ${action.timeline}`;
  if ("master" in action) return `${action.type} ${action.master}`;
  return action.type;
}

const SWITCHES: Action["type"][] = ["blackout", "blind", "palette", "preset", "scene", "pauseScene", "timeline", "pauseTimeline", "layer", "visuals"];
const LEVELS: Action["type"][] = ["grandMaster", "level", "sceneLevel", "groupMaster", "speed"];

/** What kind of control suits an action, as in `Action::shape` in hertz-model. */
export const shape = (action: Action) => (SWITCHES.includes(action.type) ? "switch" : LEVELS.includes(action.type) ? "level" : "trigger");
