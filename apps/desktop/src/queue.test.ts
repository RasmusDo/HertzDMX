import { expect, test } from "vitest";
import { createQueue } from "./queue";
import type { Command } from "./types";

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
