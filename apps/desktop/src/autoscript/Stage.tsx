import { useEffect, useRef } from "react";
import { useApp } from "../store";
import type { Preview } from "./types";

const PARTS = 6;
const EDGE = 26;
/** Fast flashing can be harmful to look at, so looks with a strobe play this much slower here. */
export const SLOW = 0.2;

/** Plays a look on a small copy of the stage view. The real lights stay as they are. */
export function Stage({ preview, slow }: { preview: Preview | null; slow: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const element = canvas.current!;
    const context = element.getContext("2d")!;
    const started = performance.now();
    let request = 0;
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
      const seconds = Math.max(0, now - started) / 1000 * (slow ? SLOW : 1);
      const frame = preview?.frames[Math.floor(seconds * preview.framesPerSecond) % preview.frames.length];
      for (const fixture of fixtures) {
        const x = width / 2 + (fixture.x - (left + right) / 2) * scale;
        const y = height / 2 + (fixture.y - (top + bottom) / 2) * scale;
        const at = (preview?.fixtures.indexOf(fixture.id) ?? -1) * PARTS;
        const [red = 0, green = 0, blue = 0, pan = 128, tilt = 128, strobe = 0] = at < 0 || !frame ? [] : frame.slice(at, at + PARTS);
        const on = !strobe || (seconds * 8) % 1 < 0.5;
        const color = on ? `${red} ${green} ${blue}` : "0 0 0";
        if (on && red + green + blue > 0) {
          const [toX, toY] = [x + (pan / 255 - 0.5) * radius * 4, y + (tilt / 255 - 0.5) * radius * 4];
          const glow = context.createRadialGradient(toX, toY, 0, toX, toY, radius * 2.4);
          glow.addColorStop(0, `rgb(${color} / 0.6)`);
          glow.addColorStop(1, `rgb(${color} / 0)`);
          context.fillStyle = glow;
          context.fillRect(toX - radius * 2.4, toY - radius * 2.4, radius * 4.8, radius * 4.8);
        }
        context.beginPath();
        context.arc(x, y, radius, 0, Math.PI * 2);
        context.fillStyle = `rgb(${color})`;
        context.fill();
        context.lineWidth = 1;
        context.strokeStyle = "#8d95a3";
        context.stroke();
      }
    };
    request = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(request);
  }, [preview, slow]);
  return <canvas ref={canvas} aria-label="Preview of the look" role="img" />;
}
