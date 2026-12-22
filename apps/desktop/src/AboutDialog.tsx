import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useRef, useState } from "react";
// Kept as a file, because the window's security policy blocks images written into the code.
import gdtf from "./assets/gdtf.svg?no-inline";
import { showError } from "./store";

export function AboutDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [version, setVersion] = useState("");
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
    getVersion().then(setVersion, showError);
  }, []);
  return (
    <dialog ref={dialog} className="about" onClose={onClose}>
      <div>
        <h2>Hertz {version}</h2>
        <p>Open-source DMX lighting control.</p>
        <p>The built-in fixtures come from the Open Fixture Library, made by its contributors under the MIT licence.</p>
        <p className="powered"><img src={gdtf} alt="GDTF" width={40} height={40} />Powered by GDTF</p>
        <footer><span /><button onClick={() => dialog.current?.close()}>Close</button></footer>
      </div>
    </dialog>
  );
}
