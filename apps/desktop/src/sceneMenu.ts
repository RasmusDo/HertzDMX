import type { ContextItem } from "./ContextMenu";
import { changeStep, isProgrammerEmpty, send, useApp } from "./store";
import type { Scene } from "./types";
import { showPanel } from "./workspace";

/** What a right-click on a scene offers. */
export function sceneMenu({ id, steps }: Scene, running: boolean): ContextItem[] {
  const { show } = useApp.getState();
  return [
    running ? { label: "Stop", run: () => send({ type: "stop", scene: id }) } : { label: "Start", run: () => send({ type: "go", scene: id }) },
    ...(steps.length === 1 ? [{ label: "Change it", run: () => { useApp.setState({ scene: id }); changeStep({ scene: id, step: steps[0]!.id }); showPanel("effects"); } }] : []),
    { label: "Open and rename", run: () => { useApp.setState({ scene: id }); showPanel("scene"); } },
    { label: "Add the programmer as a step", disabled: !show || isProgrammerEmpty(show), run: () => send({ type: "addStep", scene: id }) },
    null,
    { label: "Delete", danger: true, run: () => send({ type: "deleteScene", scene: id }) },
  ];
}
