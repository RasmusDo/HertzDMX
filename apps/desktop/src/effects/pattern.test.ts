import { expect, test } from "vitest";
import shared from "../../../../crates/hertz-model/tests/patterns.json";
import type { Pattern } from "../types";
import { steps } from "./pattern";

test("lights take the same steps as in the engine", () => {
  const placed = (lights: (number | number[])[][]) => lights.map(([id, place]) => {
    const [x, y] = place as number[];
    return { id: id as number, x: x!, y: y! };
  });
  for (const { name, pattern, lights = shared.lights, closeness, steps: at, total } of shared.cases) {
    expect(steps(pattern as Pattern, placed(lights), closeness), name).toMatchObject({ at, total });
  }
  expect(steps({ direction: "around", mirror: false, together: 1, repeat: 0 }, [])).toMatchObject({ at: [], total: 1 });
});
