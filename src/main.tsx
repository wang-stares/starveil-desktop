import React from "react";
import ReactDOM from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import { IslandApp } from "./components/IslandApp";
import "./styles/app.css";

const tauri = isTauri();
let isIsland = new URLSearchParams(window.location.search).has("island");
if (tauri) {
  try {
    isIsland = getCurrentWindow().label === "island";
  } catch {
    isIsland = false;
  }
}
if (isIsland) {
  document.documentElement.classList.add("island-root");
  if (!tauri) document.documentElement.classList.add("island-preview");
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isIsland ? <IslandApp /> : <App />}</React.StrictMode>
);
