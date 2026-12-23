import React from "react";
import ReactDOM from "react-dom/client";
import "../App.css";
import { LibraryApp } from "./LibraryApp";
import { markOwnWindow } from "./ownWindow";

// This page is the library's own window (popped out of the main window).
markOwnWindow();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <LibraryApp />
  </React.StrictMode>,
);
