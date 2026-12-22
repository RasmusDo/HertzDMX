import { Plus } from "lucide-react";
import { isProgrammerEmpty, send, useApp } from "./store";
import { showPanel } from "./workspace";

/** Stands in every panel about scenes, because any of them may be closed. */
export function NewScene() {
  const show = useApp((s) => s.show);
  if (!show) return null;
  const empty = isProgrammerEmpty(show);
  return (
    <button disabled={empty} title={empty ? "Set some lights first, then store them as a scene" : "Stores the programmer as a new scene"}
      onClick={() => { send({ type: "createScene", name: `Scene ${show.project.scenes.length + 1}` }); showPanel("scene"); }}><Plus size={13} /> Scene</button>
  );
}
