import { Plus } from "lucide-react";
import { isProgrammerEmpty, startSaving, useApp } from "./store";

/** Stands in every panel about scenes, because any of them may be closed. */
export function NewScene() {
  const show = useApp((s) => s.show);
  if (!show) return null;
  const empty = isProgrammerEmpty(show);
  return (
    <button disabled={empty} title={empty ? "Set some lights first, then store them as a scene" : "Saves what you have set as a new scene"} onClick={startSaving}><Plus size={13} /> Scene</button>
  );
}
