import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useApp } from "./store";
import type { Command, Planned } from "./types";

const pad = (n: number) => String(n).padStart(3, "0");
const NONE: Planned[] = [];

/** Shows where lights will go before the user agrees. The universe panel marks the same channels. */
export function Plan({ command }: { command: Command | null }) {
  const project = useApp((s) => s.show?.project);
  const [problem, setProblem] = useState("");
  const [lights, setLights] = useState(NONE);
  const wanted = JSON.stringify(command);
  useEffect(() => {
    let current = true;
    const show = (planned: Planned[], error = "") => {
      if (!current) return;
      setLights(planned);
      setProblem(error);
    };
    if (wanted === "null") show(NONE);
    else invoke<Planned[]>("plan", { command: JSON.parse(wanted) }).then((planned) => show(planned), (error) => show(NONE, String(error)));
    return () => { current = false; };
  }, [wanted, project]);

  // A panel behind another tab still exists, but its plan should not be marked.
  const root = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const observer = new IntersectionObserver((entries) => setVisible(entries.at(-1)!.isIntersecting));
    observer.observe(root.current!);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!visible) return;
    useApp.setState({ planned: lights });
    return () => useApp.setState({ planned: NONE });
  }, [visible, lights]);

  const clashes = lights.filter((light) => light.clash).length;
  return (
    <div className="plan" role="status" ref={root}>
      {problem && <p className="conflict">{problem}</p>}
      {clashes > 0 && <p className="conflict">{clashes === 1 ? "1 light shares" : `${clashes} lights share`} channels with another light.</p>}
      <ul>
        {lights.map((light) => (
          <li key={light.id} className={light.clash ? "conflict" : ""}>
            <span>{light.name}</span>{light.universe}.{pad(light.address)}{light.channels > 1 && ` to ${pad(light.address + light.channels - 1)}`}
          </li>
        ))}
      </ul>
    </div>
  );
}
