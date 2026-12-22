import { expect, test } from "vitest";
import shared from "../../../../crates/hertz-model/tests/patterns.json";
import type { Pattern } from "../types";
import { steps } from "./pattern";

test("lights take the same steps as in the engine", () => {
  const lights = shared.lights.map(([id, place]) => {
    const [x, y] = place as number[];
    return { id: id as number, x: x!, y: y! };
  });
  for (const { name, pattern, steps: at, total } of shared.cases) expect(steps(pattern as Pattern, lights), name).toEqual({ at, total });
  expect(steps({ direction: "around", mirror: false, together: 1, repeat: 0 }, [])).toEqual({ at: [], total: 1 });
});
