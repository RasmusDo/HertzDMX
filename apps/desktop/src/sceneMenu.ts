import type { ContextItem } from "./ContextMenu";
import { isProgrammerEmpty, send, useApp } from "./store";
import type { Scene } from "./types";
import { showPanel } from "./workspace";

/** What a right-click on a scene offers. */
export function sceneMenu({ id }: Scene, running: boolean): ContextItem[] {
  const { show } = useApp.getState();
  return [
    running ? { label: "Stop", run: () => send({ type: "stop", scene: id }) } : { label: "Start", run: () => send({ type: "go", scene: id }) },
    { label: "Open and rename", run: () => { useApp.setState({ scene: id }); showPanel("scene"); } },
    { label: "Add the programmer as a step", disabled: !show || isProgrammerEmpty(show), run: () => send({ type: "addStep", scene: id }) },
    null,
    { label: "Delete", danger: true, run: () => send({ type: "deleteScene", scene: id }) },
  ];
}
