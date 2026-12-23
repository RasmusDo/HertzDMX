import { useEffect, useRef } from "react";
import { useApp } from "../store";
import type { Project } from "../types";
import type { Preview } from "./types";

const PARTS = 6;
/** What most moving heads can do, for lights that do not say it. */
const USUAL = { pan: 540, tilt: 270 };

/** How far moving heads can turn, in degrees. */
function reaches({ fixtures, profiles }: Pick<Project, "fixtures" | "profiles">) {
  return new Map(fixtures.flatMap((fixture) => {
    const channels = profiles.find((p) => p.id === fixture.profileId)?.modes[fixture.mode]?.channels ?? [];
    const [pan, tilt] = (["pan", "tilt"] as const).map((attribute) => {
      const channel = channels.find((c) => c.attribute === attribute);
      return channel && (channel.degrees ? Math.abs(channel.degrees[1] - channel.degrees[0]) : USUAL[attribute]);
    });
    // Some lights only tilt.
    return pan || tilt ? [[fixture.id, [pan ?? 0, tilt ?? 0] as const] as const] : [];
  }));
}
const EDGE = 26;
/** Plays a look on a small copy of the stage view. The real lights stay as they are. */
export function Stage({ preview }: { preview: Preview | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const element = canvas.current!;
    const context = element.getContext("2d")!;
    const started = performance.now();
    let request = 0;
    const project = useApp.getState().show?.project;
    const heads = project ? reaches(project) : new Map<number, readonly [number, number]>();
    const draw = (now: number) => {
      request = requestAnimationFrame(draw);
      const { clientWidth: width, clientHeight: height } = element;
      const ratio = window.devicePixelRatio;
      if (element.width !== Math.round(width * ratio) || element.height !== Math.round(height * ratio)) {
        element.width = Math.round(width * ratio);
        element.height = Math.round(height * ratio);
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);

      const fixtures = useApp.getState().show?.project.fixtures ?? [];
      const [xs, ys] = [fixtures.map((f) => f.x), fixtures.map((f) => f.y)];
      const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
      const scale = Math.min(64, (width - 2 * EDGE) / Math.max(right - left, 0.01), (height - 2 * EDGE) / Math.max(bottom - top, 0.01));
      const radius = Math.min(16, Math.max(3, scale * 0.3));
      const seconds = Math.max(0, now - started) / 1000;
      const frame = preview?.frames[Math.floor(seconds * preview.framesPerSecond) % preview.frames.length];
      const colorAt = (index: number) => {
        const at = index * PARTS;
        const [red = 0, green = 0, blue = 0, pan = 128, tilt = 128, strobe = 0] = index < 0 || !frame ? [] : frame.slice(at, at + PARTS);
        const on = !strobe || (seconds * 8) % 1 < 0.5;
        return { color: on ? `${red} ${green} ${blue}` : "0 0 0", isLit: on && red + green + blue > 0, pan, tilt };
      };
      const zoned = new Set(preview?.zones.map((zone) => zone.fixture));
      for (const fixture of fixtures) {
        const x = width / 2 + (fixture.x - (left + right) / 2) * scale;
        const y = height / 2 + (fixture.y - (top + bottom) / 2) * scale;
        const { color, isLit, pan, tilt } = colorAt(preview?.fixtures.indexOf(fixture.id) ?? -1);
        const reach = heads.get(fixture.id);
        if (isLit) {
          // Seen from above. A beam that points straight up stays where the light is.
          const [turn, lean] = [pan, tilt].map((value, axis) => (value / 255 - 0.5) * (reach?.[axis] ?? 0) * Math.PI / 180);
          const long = Math.sin(lean!) * Math.max(radius * 8, height * 0.4);
          const [toX, toY] = [x + Math.sin(turn!) * long, y + Math.cos(turn!) * long];
          if (Math.abs(long) > radius) {
            const [sideX, sideY] = [(toY - y) / long, (x - toX) / long];
            const beam = context.createLinearGradient(x, y, toX, toY);
            beam.addColorStop(0, `rgb(${color} / 0.8)`);
            beam.addColorStop(1, `rgb(${color} / 0.1)`);
            context.fillStyle = beam;
            context.beginPath();
            for (const [atX, atY, wide] of [[x, y, 0.3], [toX, toY, 0.7], [toX, toY, -0.7], [x, y, -0.3]] as const) context.lineTo(atX + sideX * wide * radius, atY + sideY * wide * radius);
            context.fill();
          }
          const glow = context.createRadialGradient(toX, toY, 0, toX, toY, radius * 2.4);
          glow.addColorStop(0, `rgb(${color} / 0.6)`);
          glow.addColorStop(1, `rgb(${color} / 0)`);
          context.fillStyle = glow;
          context.fillRect(toX - radius * 2.4, toY - radius * 2.4, radius * 4.8, radius * 4.8);
        }
        if (zoned.has(fixture.id)) continue;
        context.beginPath();
        context.arc(x, y, radius, 0, Math.PI * 2);
        context.fillStyle = `rgb(${color})`;
        context.fill();
        context.lineWidth = 1;
        context.strokeStyle = "#8d95a3";
        context.stroke();
      }
      preview?.zones.forEach(({ middle, half }, i) => {
        const [halfWidth, halfHeight] = [Math.max(1, half[0] * scale), Math.max(1, half[1] * scale)];
        const x = width / 2 + (middle[0] - (left + right) / 2) * scale - halfWidth;
        const y = height / 2 + (middle[1] - (top + bottom) / 2) * scale - halfHeight;
        context.fillStyle = `rgb(${colorAt(preview.fixtures.length + i).color})`;
        context.fillRect(x, y, halfWidth * 2, halfHeight * 2);
        context.strokeStyle = "#5b6270";
        context.lineWidth = 1;
        context.strokeRect(x, y, halfWidth * 2, halfHeight * 2);
      });
    };
    request = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(request);
  }, [preview]);
  return <canvas ref={canvas} aria-label="Preview of the look" role="img" />;
}
