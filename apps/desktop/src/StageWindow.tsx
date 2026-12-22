import { useEffect } from "react";
import { ContextMenu } from "./ContextMenu";
import { ErrorBar } from "./ErrorBar";
import { forwardKeys, stopLearning } from "./keys";
import { StageView } from "./StageView";
import { select, send, useApp } from "./store";

/** The window with only the stage view. It works like the panel, but lights cannot be deleted here. */
export function StageWindow() {
  useEffect(forwardKeys, []);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if (event.ctrlKey || event.metaKey) {
        if (key === "y" || (key === "z" && event.shiftKey)) send({ type: "redo" });
        else if (key === "z") send({ type: "undo" });
        else if (key === "a") select(useApp.getState().show?.project.fixtures.map((f) => f.id) ?? []);
        else return;
      } else if (key !== "escape") return;
      else if (!stopLearning()) select([]);
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <div className="stage-window">
      <ErrorBar />
      <StageView />
      <ContextMenu />
    </div>
  );
}
