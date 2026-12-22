import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
// Fredoka (OFL), bundled into the app: no request to a font service.
import "@fontsource-variable/fredoka";
import "./styles.css";

async function start() {
  // `npm run dev` in a plain browser (no Tauri): show made-up sample data so
  // the screens can be designed. Never included in the built app.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installSample } = await import("./devSample");
    installSample();
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}

void start();
