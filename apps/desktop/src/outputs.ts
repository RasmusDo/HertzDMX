import type { ArtNetConfig, FoundDevice, OutputConfig, OutputStatus } from "./types";

const base = { enabled: true, universe: 1 };

export const PROTOCOLS: Record<OutputConfig["protocol"], { name: string; blank: OutputConfig }> = {
  artNet: { name: "Art-Net", blank: { ...base, protocol: "artNet", ip: "", portAddress: 0 } },
  sacn: { name: "sACN", blank: { ...base, protocol: "sacn", sacnUniverse: 1, priority: 100, ip: null, network: null } },
};

/** The same light universe over another protocol. */
export function withProtocol(output: OutputConfig, protocol: OutputConfig["protocol"]): OutputConfig {
  const { enabled, universe } = output;
  const { blank } = PROTOCOLS[protocol];
  // Art-Net counts from 0 and sACN from 1.
  return blank.protocol === "artNet"
    ? { ...blank, enabled, universe, portAddress: universe - 1 }
    : { ...blank, enabled, universe, sacnUniverse: universe };
}

/** Continues the list, so that a whole rig is set up from its first output. */
export function following(outputs: OutputConfig[], count: number): OutputConfig[] {
  const last = outputs.at(-1) ?? { ...PROTOCOLS.artNet.blank, universe: 0, portAddress: -1 };
  const room = Math.min(count, 256 - last.universe);
  return Array.from({ length: Math.max(room, 0) }, (_, i) => {
    const step = i + 1;
    const next = { ...last, enabled: true, universe: last.universe + step };
    return next.protocol === "artNet"
      ? { ...next, portAddress: next.portAddress + step }
      : { ...next, sacnUniverse: next.sacnUniverse + step };
  });
}

/** Sends an output to a device that was found, on a universe of the device that no other output uses. */
export function toDevice(output: ArtNetConfig, device: FoundDevice, others: OutputConfig[]): ArtNetConfig {
  const { ip, universes } = device;
  const used = others.flatMap((o) => (o.protocol === "artNet" && o.ip === ip ? [o.portAddress] : []));
  const free = universes.filter((universe) => !used.includes(universe));
  const portAddress = free.includes(output.portAddress) ? output.portAddress : free[0] ?? universes[0] ?? output.portAddress;
  return { ...output, ip, portAddress };
}

export interface Summary { state: OutputStatus["state"] | null; text: string }

/** One line for all outputs, worst news first. */
export function summarize(outputs: OutputStatus[]): Summary {
  for (const state of ["error", "warning", "connecting"] as const) {
    const affected = outputs.filter((o) => o.state === state);
    const [first] = affected;
    if (!first) continue;
    const others = affected.length > 1 ? ` (and ${affected.length - 1} more)` : "";
    return { state, text: `${first.label}: ${first.message}${others}` };
  }
  const [first] = outputs;
  if (!first) return { state: null, text: "No DMX output set up" };
  const universes = new Set(outputs.map((o) => o.universe)).size;
  return {
    state: "sending",
    text: outputs.length === 1 ? `Sending universe ${first.universe} to ${first.label}`
      : `Sending ${universes} ${universes === 1 ? "universe" : "universes"} to ${outputs.length} outputs`,
  };
}
