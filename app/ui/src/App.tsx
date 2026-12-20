import { useEffect, useState } from "react";
import { getAppInfo, type AppInfo } from "./api";

function HealthPanel() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getAppInfo()
      .then(setInfo)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  return (
    <section className="panel" aria-labelledby="health-title">
      <h2 id="health-title">Santé de l'app</h2>
      {error && <p className="error">Impossible de joindre le cœur Rust : {error}</p>}
      {!error && !info && <p className="muted">Chargement…</p>}
      {info && (
        <dl className="facts">
          <dt>Version</dt>
          <dd>{info.version}</dd>
          <dt>Tauri</dt>
          <dd>{info.tauriVersion}</dd>
          <dt>Système</dt>
          <dd>{info.os}</dd>
          <dt>Architecture</dt>
          <dd>{info.arch}</dd>
          <dt>Télémétrie</dt>
          <dd>
            <span className={info.telemetry ? "badge badge-warn" : "badge badge-ok"}>
              {info.telemetry ? "activée" : "aucune"}
            </span>
          </dd>
        </dl>
      )}
    </section>
  );
}

export default function App() {
  return (
    <div className="shell">
      <header className="header">
        <h1 className="title">BrickStreet</h1>
        <p className="muted">Signaux de marché pour sets de briques, 100 % en local.</p>
      </header>

      <main className="main">
        <form className="search" role="search" onSubmit={(e) => e.preventDefault()}>
          <label htmlFor="search-input" className="sr-only">
            Rechercher un set
          </label>
          <input
            id="search-input"
            type="search"
            placeholder="Rechercher un set (ex. 10294) — bientôt disponible"
            disabled
          />
        </form>

        <HealthPanel />
      </main>

      <footer className="footer muted">
        LEGO® est une marque du groupe LEGO, qui ne parraine ni n'approuve ce projet.
      </footer>
    </div>
  );
}
