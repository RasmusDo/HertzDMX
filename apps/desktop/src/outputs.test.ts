import { expect, test } from "vitest";
import { following, PROTOCOLS, summarize, withProtocol } from "./outputs";
import type { OutputConfig, OutputStatus } from "./types";

const artNet: OutputConfig = { enabled: false, universe: 3, protocol: "artNet", ip: "2.0.0.10", portAddress: 7 };

test("new universes continue from the last output and stop at 256", () => {
  expect(following([artNet], 2)).toEqual([
    { ...artNet, enabled: true, universe: 4, portAddress: 8 },
    { ...artNet, enabled: true, universe: 5, portAddress: 9 },
  ]);
  expect(following([], 1)).toEqual([PROTOCOLS.artNet.blank]);
  expect(following([{ ...artNet, universe: 254 }], 10).map((o) => o.universe)).toEqual([255, 256]);
});

test("another protocol keeps the light universe", () => {
  expect(withProtocol(artNet, "sacn")).toMatchObject({ enabled: false, universe: 3, sacnUniverse: 3 });
  expect(withProtocol(withProtocol(artNet, "sacn"), "artNet")).toMatchObject({ universe: 3, portAddress: 2 });
});

test("the summary shows the worst news first", () => {
  const output = (universe: number, state: OutputStatus["state"]): OutputStatus =>
    ({ label: `Output ${universe}`, universe, state, message: `is ${state}` });
  expect(summarize([]).state).toBe(null);
  expect(summarize([output(1, "sending")]).text).toBe("Sending universe 1 to Output 1");
  expect(summarize([output(1, "sending"), output(2, "sending")]).text).toBe("Sending 2 universes to 2 outputs");
  expect(summarize([output(1, "connecting"), output(2, "warning"), output(3, "error")]))
    .toEqual({ state: "error", text: "Output 3: is error" });
  expect(summarize([output(1, "warning"), output(2, "warning")]).text).toBe("Output 1: is warning (and 1 more)");
});
