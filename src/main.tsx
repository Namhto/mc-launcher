import "@fontsource-variable/inter/index.css";
import "@fontsource-variable/jetbrains-mono/index.css";
import "@fontsource/jersey-20/index.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./tokens.css";
import "./styles.css";
import { App } from "./App";
import { reportProblems } from "./core/problems";
import { keepBrowserMenuAway } from "./shell/contextMenu";

reportProblems();
// While developing, that menu is the way to the inspector.
if (!import.meta.env.DEV) keepBrowserMenuAway();

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no element with the id root");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
