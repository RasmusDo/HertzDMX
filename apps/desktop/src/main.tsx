import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { startAccent } from "./accent";
import { App } from "./App";
import { StageWindow } from "./StageWindow";
import { showError, start } from "./store";
import { isStageWindow, shareSelection } from "./windows";
import "./styles.css";

startAccent();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {isStageWindow ? <StageWindow /> : <App />}
  </StrictMode>,
);
start().then(shareSelection).catch(showError);
