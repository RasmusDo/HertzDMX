import { AudioLines, Settings2 } from "lucide-react";
import { MappedTo, openMapMenu } from "./MapControl";
import { Meters, openMicrophone } from "./MicrophoneDialog";
import { LOOKS, PARTS } from "./music";
import { stripes } from "./palettes";
import { send, useApp } from "./store";

/** Lets the lights listen to the room, and shows what they hear and do. */
export function LiveVisuals() {
  const on = useApp((s) => s.show!.visuals);
  const error = useApp((s) => s.microphone.error);
  return (
    <section className="live-visuals" aria-label="Live visuals">
      <div className="touch-control" onContextMenu={(e) => openMapMenu(e, { name: "Live visuals", action: { type: "visuals" } })}>
        <button aria-pressed={on} onClick={() => send({ type: "setVisuals", on: !on })}><AudioLines size={20} /> Live visuals</button>
        <MappedTo action={{ type: "visuals" }} />
      </div>
      {!on ? <p className="hint">The lights listen to the music and pick effects that suit it: calm when it is calm, strobes when it drops.</p>
        : error ? <p className="error">{error}</p> : <Heard />}
      <button className="edit" onClick={openMicrophone}><Settings2 size={14} /> Microphone</button>
    </section>
  );
}

/** The tempo, the part of the song and the effect that goes with it. */
function Heard() {
  const music = useApp((s) => s.live?.music);
  const bpm = useApp((s) => s.live?.musicBpm);
  const visuals = useApp((s) => s.live?.visuals);
  const lit = useApp((s) => ((s.live?.beats.find((b) => b.master === 0)?.beat ?? 0) % 1) < 0.25);
  if (!music || !visuals) return <p className="hint">Starting to listen</p>;
  const playing = music.part !== "quiet";
  return (
    <div className="heard">
      <Meters music={music} />
      <output className={bpm && lit ? "bpm lit" : "bpm"} aria-label="Tempo of the music">{bpm ? `${bpm.toFixed(1)} BPM` : playing ? "Finding the beat" : "No beat"}</output>
      <strong className={music.part}>{PARTS[music.part]}</strong>
      {playing && <span className="look"><i className="stripes" style={{ background: stripes(visuals.colours) }} />{LOOKS[visuals.look]}</span>}
    </div>
  );
}
