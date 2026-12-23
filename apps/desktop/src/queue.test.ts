import { expect, test } from "vitest";
import { createQueue } from "./queue";
import type { Command, StepPlace } from "./types";

const fader = (gesture: number, dimmer: number): Command => ({
  type: "setValues", fixtures: [1], values: { dimmer }, gesture,
});

test("a fast drag keeps only the newest waiting value and the order of commands", async () => {
  const sent: Command[] = [];
  const errors: unknown[] = [];
  const queue = createQueue(async (command) => {
    sent.push(command);
    await Promise.resolve();
    if (command.type === "undo") throw "nothing to undo";
  }, (error) => errors.push(error));

  const commands: Command[] = [fader(1, 0.1), fader(1, 0.2), fader(1, 0.3), { type: "undo" }, fader(2, 0.4), fader(3, 0.5)];
  commands.forEach(queue);
  await new Promise((resolve) => setTimeout(resolve, 10));

  expect(sent).toEqual([fader(1, 0.1), fader(1, 0.3), { type: "undo" }, fader(2, 0.4), fader(3, 0.5)]);
  expect(errors).toEqual(["nothing to undo"]);
});

test("while an effect is dragged, only its newest shape waits, and other effects are left alone", async () => {
  const sent: Command[] = [];
  const queue = createQueue(async (command) => { sent.push(command); await Promise.resolve(); }, () => {});
  const effect = (id: number, start: number, gesture?: number, step?: StepPlace): Command => ({
    type: "saveEffect", gesture, step,
    effect: { id, fixtures: [1], groups: [], zones: false, phase: { start, spread: 0 }, pattern: { direction: "picked", mirror: false, together: 1, repeat: 0 }, beatMaster: null, speedMaster: null, kind: { type: "colour", colours: [], delay: { unit: "ms", value: 0 }, fade: { unit: "ms", value: 0 } } },
  });
  // Two new effects are never the same one, even within one gesture.
  const commands = [effect(1, 0, 1), effect(1, 1, 1), effect(1, 2, 1), effect(2, 3, 1), effect(0, 4, 1), effect(0, 5, 1), effect(2, 6), effect(2, 7),
    // Numbers only differ within one step.
    effect(1, 8, 2, { scene: 1, step: 1 }), effect(1, 9, 2, { scene: 1, step: 2 }), effect(1, 10, 2, { scene: 1, step: 2 })];
  commands.forEach(queue);
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(sent).toEqual([effect(1, 0, 1), effect(1, 2, 1), effect(2, 3, 1), effect(0, 4, 1), effect(0, 5, 1), effect(2, 6), effect(2, 7),
    effect(1, 8, 2, { scene: 1, step: 1 }), effect(1, 10, 2, { scene: 1, step: 2 })]);
});

test("while a block is dragged, only the newest effects of the same drag wait", async () => {
  const sent: Command[] = [];
  const queue = createQueue(async (command) => { sent.push(command); await Promise.resolve(); }, () => {});
  const drag = (gesture: number, step?: StepPlace): Command => ({ type: "setEffects", effects: [], gesture, step });
  const from = (beat: number): Command => ({ type: "playEffectsFrom", beat });
  [drag(1), drag(1), drag(1), drag(2), drag(2, { scene: 1, step: 1 }), from(1), from(2)].forEach(queue);
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(sent).toEqual([drag(1), drag(1), drag(2), drag(2, { scene: 1, step: 1 }), from(2)]);
});

test("cutting the lasers goes before everything that waits, and cancels turning them on", async () => {
  const sent: string[] = [];
  let go = () => {};
  const queue = createQueue((command) => {
    sent.push(command.type === "setLasers" ? `lasers ${command.on}` : command.type);
    return new Promise<void>((done) => { go = done; });
  }, () => {});
  queue({ type: "undo" });
  queue({ type: "setLasers", on: true });
  queue({ type: "redo" });
  queue({ type: "setLasers", on: false });
  for (let i = 0; i < 4; i++) { go(); await new Promise((done) => setTimeout(done)); }
  expect(sent).toEqual(["undo", "lasers false", "redo"]);
});
