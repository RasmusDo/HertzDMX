import { NumberField, TimeField } from "./fields";
import { clipName } from "./ClipView";
import type { Clip, Project, Time, Wait } from "./types";

const DAY = 86_400;

/** Exact times of one clip, and the timing of its steps. */
export function ClipDetails({ clip, project, onChange }: { clip: Clip; project: Project; onChange: (clip: Clip) => void }) {
  const { content } = clip;
  const scene = content.type === "scene" ? project.scenes.find((s) => s.id === content.scene) : undefined;
  const seconds = (label: string, value: number, set: (ms: number) => Partial<Clip>, min = 0) => (
    <label>{label}<NumberField label={`${label} in seconds`} value={value / 1000} min={min} max={DAY} onChange={(s) => onChange({ ...clip, ...set(s * 1000) })} /></label>
  );
  const time = (step: number, part: { fade?: Time | null; wait?: Wait | null }) => {
    if (content.type !== "scene") return;
    const old = content.timing.find((t) => t.step === step) ?? { step, fade: null, wait: null };
    const own = { ...old, ...part };
    const others = content.timing.filter((t) => t.step !== step);
    onChange({ ...clip, content: { ...content, timing: own.fade || own.wait ? [...others, own] : others } });
  };
  return (
    <aside className="clip-details">
      <h3>{clipName(clip, project)}</h3>
      <div className="times">
        {seconds("Start", clip.startMs, (startMs) => ({ startMs }))}
        {seconds("Length", clip.lengthMs, (lengthMs) => ({ lengthMs }), 0.05)}
        {seconds("Skip", clip.offsetMs, (offsetMs) => ({ offsetMs }))}
      </div>
      {content.type === "scene" && scene && <>
        <p className="hint">Step timing for this clip only</p>
        {scene.steps.map((step, i) => {
          const own = content.timing.find((t) => t.step === step.id);
          const wait = own?.wait ?? step.wait;
          return (
            <div key={step.id} className={own ? "step-timing changed" : "step-timing"}>
              <strong>{step.name || `Step ${i + 1}`}</strong>
              {own && <button title="Uses the timing of the scene again" onClick={() => time(step.id, { fade: null, wait: null })}>Reset</button>}
              <span className="hint">Fade</span><TimeField label={`Fade of step ${i + 1}`} value={own?.fade ?? step.fade} onChange={(fade) => time(step.id, { fade })} />
              <span className="hint">Wait</span>
              {wait.unit === "user"
                ? <button title="In the scene this step waits for Next. Here it stays on until the clip ends." onClick={() => time(step.id, { wait: { unit: "beats", value: 4 } })}>Rest of the clip</button>
                : <TimeField label={`Wait of step ${i + 1}`} value={wait} onChange={(next) => time(step.id, { wait: next })} />}
            </div>
          );
        })}
      </>}
    </aside>
  );
}
