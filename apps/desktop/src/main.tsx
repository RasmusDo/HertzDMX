import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { showError, start } from "./store";
import "./styles.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
start().catch(showError);
