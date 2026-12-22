import { invoke } from "@tauri-apps/api/core";
import { controlsOf } from "./attributes";
import { shape, words } from "./mappings";
import { applyPreset } from "./Presets";
import { programmed } from "./programmer";
import { send, showError, useApp } from "./store";
import type { Action, Attribute, LiveFrame, Snapshot } from "./types";

// The same as `Mapper` in hertz-control does for MIDI, so that a touch button and a MIDI button never differ.

export type Now = Pick<ReturnType<typeof useApp.getState>, "show" | "live" | "controls" | "selection">;

/** Lights of an action. A preset without its own is for the selected ones. */
export function lightsOf(action: Action, { show, selection }: Pick<Now, "show" | "selection">): number[] {
  if (action.type !== "level" && action.type !== "preset") return [];
  if (action.type === "preset" && !action.fixtures.length && !action.groups.length) return selection;
  const groups = show?.project.groups.filter((g) => action.groups.includes(g.id)) ?? [];
  return [...new Set([...action.fixtures, ...groups.flatMap((g) => g.fixtures)])];
}

const running = (live: LiveFrame | null, id: number) => live?.scenes.find((s) => s.scene === id && s.phase !== "fadeOut");

/** The level of an action, or 1 and 0 for on and off. null when it has nothing to act on. */
export function valueOf(action: Action, now: Now): number | null {
  const { show, live, controls } = now;
  if (!show) return null;
  switch (action.type) {
    case "blackout": return Number(show.blackout);
    case "blind": return Number(show.blind);
    case "palette": return Number((show.palette ?? 0) === action.palette);
    case "layer": return Number(controls?.layers.includes(action.layer) ?? false);
    case "preset": {
      const kind = show.project.presets.find((p) => p.id === action.preset)?.kind.type;
      if (!kind) return null;
      const lights = lightsOf(action, now);
      if (kind === "selection") return 0;
      if (kind === "values" && !lights.length) return null;
      return Number(show.programmerPresets.some((u) => u.preset === action.preset && (kind === "look" || lights.every((id) => u.fixtures.includes(id)))));
    }
    case "scene": return Number(!!running(live, action.scene));
    case "pauseScene": { const scene = running(live, action.scene); return scene ? Number(scene.paused) : null; }
    case "nextStep": return running(live, action.scene) ? 0 : null;
    case "sceneLevel": return running(live, action.scene)?.level ?? null;
    case "timeline": return Number(live?.timelines.some((t) => t.timeline === action.timeline && !t.fadingOut) ?? false);
    case "pauseTimeline": { const playing = live?.timelines.find((t) => !t.fadingOut); return playing ? Number(playing.paused) : null; }
    case "grandMaster": return show.grandMaster;
    case "groupMaster": return show.groupMasters[action.master] ?? 1;
    // As a speed, not as a place on the fader.
    case "speed": return show.speeds[action.master] ?? 1;
    case "level": {
      const { project } = show;
      for (const id of lightsOf(action, now)) {
        const fixture = project.fixtures.find((f) => f.id === id);
        const mode = project.profiles.find((p) => p.id === fixture?.profileId)?.modes[fixture?.mode ?? 0];
        const control = mode && controlsOf(mode).find((c) => c.attribute === action.attribute);
        if (control) return programmed(show, id)[action.attribute] ?? control.default;
      }
      return null;
    }
    default: return 0;
  }
}

/**
 * Sets a level, or switches something on with 1 and off with 0. Anything else simply happens. A scene that is on only
 * while a button is held lies on top, so what was running comes back afterwards.
 */
export function perform(action: Action, value: number, gesture: number, held = false) {
  const now = useApp.getState();
  const on = value >= 0.5;
  switch (action.type) {
    case "clearProgrammer": case "undo": case "redo": case "stopAll": return send({ type: action.type });
    case "nextStep": return send({ type: "next", scene: action.scene });
    case "tapTempo": case "syncBeat": return send({ type: action.type, master: action.master });
    case "doubleTempo": return send({ type: "scaleTempo", master: action.master, factor: 2 });
    case "halfTempo": return send({ type: "scaleTempo", master: action.master, factor: 0.5 });
    case "blackout": return send({ type: "setBlackout", on });
    case "blind": return send({ type: "setBlind", on });
    // Letting go of a button must not switch off a palette that came after it.
    case "palette": return on || valueOf(action, now) ? send({ type: "usePalette", palette: (on && action.palette) || null }) : undefined;
    case "layer": return void invoke("set_control_layer", { layer: action.layer, on }).catch(showError);
    case "preset": {
      const preset = now.show?.project.presets.find((p) => p.id === action.preset);
      if (preset?.kind.type === "selection") return on ? applyPreset(preset) : undefined;
      return send(on ? { type: "usePreset", preset: action.preset, fixtures: lightsOf(action, now) } : { type: "releasePreset", preset: action.preset });
    }
    case "scene": return send(on ? { type: "go", scene: action.scene, onTop: held } : { type: "stop", scene: action.scene });
    // Going again carries on where it was paused.
    case "pauseScene": return send({ type: on ? "pause" : "go", scene: action.scene });
    case "sceneLevel": return send({ type: "setSceneLevel", scene: action.scene, value });
    case "timeline": {
      if (on) return send({ type: "playTimeline", timeline: action.timeline });
      // Another timeline may have taken over.
      if (valueOf(action, now)) send({ type: "stopTimeline" });
      return;
    }
    case "pauseTimeline": {
      const playing = now.live?.timelines.find((t) => !t.fadingOut);
      if (playing) send(on ? { type: "pauseTimeline" } : { type: "playTimeline", timeline: playing.timeline });
      return;
    }
    case "grandMaster": return send({ type: "setGrandMaster", value });
    case "groupMaster": return send({ type: "setGroupMaster", master: action.master, value });
    case "speed": return send({ type: "setSpeed", master: action.master, value });
    case "level": return send({ type: "setValues", fixtures: lightsOf(action, now), values: { [action.attribute]: value }, gesture });
  }
}

/** Why `valueOf` found nothing to act on. */
export const reasonOff = (action: Action) => (action.type === "preset" ? "Select lights first" : action.type === "level" ? "None of its lights can do this"
  : action.type === "pauseTimeline" ? "No timeline is playing" : "Start the scene first");

const NAMES: Partial<Record<Action["type"], string>> = {
  blackout: "Blackout", grandMaster: "Grand", clearProgrammer: "Clear", blind: "Blind", stopAll: "Stop all", pauseTimeline: "Pause timeline",
  tapTempo: "Tap", syncBeat: "Sync beat", doubleTempo: "Tempo x2", halfTempo: "Tempo ÷2", speed: "Speed", undo: "Undo", redo: "Redo",
};

/** What a button or fader is called when it has no label of its own. */
export function nameOf(action: Action, project: Snapshot["project"]): string {
  const find = (list: { id: number; name: string }[], id: number) => list.find((item) => item.id === id)?.name ?? "";
  switch (action.type) {
    case "scene": return find(project.scenes, action.scene);
    case "nextStep": return `${find(project.scenes, action.scene)}: next`;
    case "pauseScene": return `${find(project.scenes, action.scene)}: pause`;
    case "sceneLevel": return find(project.scenes, action.scene);
    case "timeline": return find(project.timelines, action.timeline);
    case "preset": return find(project.presets, action.preset);
    case "groupMaster": return find(project.masters, action.master);
    case "palette": return action.palette ? find(project.palettes, action.palette) : "Own colors";
    case "layer": return find(project.controls.layers, action.layer);
    case "level": return words(action.attribute);
    default: return "master" in action && action.master ? `${NAMES[action.type]} ${find(project.masters, action.master)}` : NAMES[action.type] ?? words(action.type);
  }
}

/** Everything a fader can set on at least one of these lights. */
export function levelsOf(project: Snapshot["project"], fixtures: number[]): Attribute[] {
  const found = new Set<Attribute>();
  for (const fixture of project.fixtures.filter((f) => fixtures.includes(f.id))) {
    const mode = project.profiles.find((p) => p.id === fixture.profileId)?.modes[fixture.mode];
    for (const control of mode ? controlsOf(mode) : []) found.add(control.attribute);
  }
  return [...found];
}

export const isFader = (action: Action) => shape(action) === "level";
