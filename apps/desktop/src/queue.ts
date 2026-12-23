import type { Command } from "./types";

/** True when `next` makes `previous` pointless, as with two positions of the same fader or playhead. */
export function replaces(next: Command, previous: Command): boolean {
  if (next.type === "setGrandMaster") return previous.type === "setGrandMaster";
  if (next.type === "setTrial") return previous.type === "setTrial";
  if (next.type === "setLimits") return previous.type === "setLimits" && String(previous.fixtures) === String(next.fixtures);
  if (next.type === "seekTimeline") return previous.type === "seekTimeline" && previous.timeline === next.timeline;
  if (next.type === "saveEffect") {
    return previous.type === "saveEffect" && next.effect.id !== 0 && next.effect.id === previous.effect.id
      && next.step?.scene === previous.step?.scene && next.step?.step === previous.step?.step
      && next.gesture !== undefined && next.gesture === previous.gesture;
  }
  if (next.type === "playEffectsFrom") return previous.type === "playEffectsFrom";
  if (next.type === "setEffects") {
    return previous.type === "setEffects" && next.step?.scene === previous.step?.scene && next.step?.step === previous.step?.step
      && next.gesture !== undefined && next.gesture === previous.gesture;
  }
  return (
    next.type === "setValues" &&
    previous.type === "setValues" &&
    next.gesture === previous.gesture &&
    Object.keys(previous.values).every((key) => key in next.values)
  );
}

/**
 * Sends commands one at a time and in order. While one is on its way, newer positions of the same
 * fader replace the waiting one, so a fast drag never builds up a backlog. Cutting the lasers goes
 * before everything that waits.
 */
export function createQueue(send: (command: Command) => Promise<unknown>, onError: (error: unknown) => void) {
  const waiting: Command[] = [];
  let busy = false;

  async function drain() {
    busy = true;
    for (let command = waiting.shift(); command; command = waiting.shift()) {
      try {
        await send(command);
      } catch (error) {
        onError(error);
      }
    }
    busy = false;
  }

  return (command: Command) => {
    if (command.type === "setLasers" && !command.on) {
      waiting.splice(0, waiting.length, command, ...waiting.filter((c) => c.type !== "setLasers"));
      if (!busy) void drain();
      return;
    }
    const last = waiting.at(-1);
    if (last && replaces(command, last)) waiting.pop();
    waiting.push(command);
    if (!busy) void drain();
  };
}
