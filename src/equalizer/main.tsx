import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "../App.css";
import { roleOfWindow } from "../ipc/equalizer";
import { EqualizerApp } from "./EqualizerApp";

// This page is an equalizer window: Rust names it after its output.
const role = roleOfWindow(getCurrentWindow().label);

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <EqualizerApp role={role} />
  </React.StrictMode>,
);
