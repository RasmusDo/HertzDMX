import { useMemo } from "react";
import { pictureOf } from "./sceneColours";
import { useApp } from "./store";
import type { Scene } from "./types";

/** Keeps a single row of lights from filling the whole picture. */
const LEAST = { across: 5, down: 3 };

/** The stage with the lights of a scene lit, and the others dark. */
export function ScenePicture({ scene }: { scene: Scene }) {
  const project = useApp((s) => s.show!.project);
  const { fixtures } = project;
  const swaps = useApp((s) => s.show!.swaps[scene.id]);
  const look = scene.steps[0]?.look;
  const lit = useMemo(() => (look ? pictureOf(project, look, swaps) : new Map<number, string>()), [project, look, swaps]);
  if (!fixtures.length) return null;
  const range = (along: number[], least: number) => {
    const [low, high] = [Math.min(...along), Math.max(...along)];
    const size = Math.max(least, high - low + 1);
    return [(low + high - size) / 2, size] as const;
  };
  const [left, width] = range(fixtures.map((f) => f.x), LEAST.across);
  const [top, height] = range(fixtures.map((f) => f.y), LEAST.down);
  // Lights on a large stage would be too small to see at their real size.
  const radius = Math.max(0.36, Math.max(width / 1.6, height) * 0.045);
  return (
    <svg className="scene-picture" viewBox={`${left} ${top} ${width} ${height}`} aria-hidden>
      {[...fixtures].sort((a, b) => Number(lit.has(a.id)) - Number(lit.has(b.id))).map((f) => (
        <circle key={f.id} cx={f.x} cy={f.y} r={lit.has(f.id) ? radius : radius * 0.7} fill={lit.get(f.id)} />
      ))}
    </svg>
  );
}
