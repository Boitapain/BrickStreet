// Data health and network log: what BrickStreet collected, what is missing,
// and every request it sent. This is how the app earns trust.
import { useEffect, useState } from "react";
import { api, type AppInfo, type DataStatus, type NetworkEntry } from "./api";
import { BoxIcon, ClockIcon, GlobeIcon, PulseIcon } from "./Icons";
import { CountUp } from "./Motion";
import { SOURCE_LABEL, formatDay, formatTimestamp, plural } from "./format";

type RunStatus = DataStatus["lastRuns"][number]["status"];

const STATUS_LABEL: Record<RunStatus, string> = {
  running: "En cours",
  ok: "Réussie",
  partial: "Partielle",
  skipped: "Ignorée",
  failed: "En échec",
};

/** Blue when all is well, yellow to keep an eye on, red when it failed. */
const STATUS_TONE: Record<RunStatus, string> = {
  running: "blue",
  ok: "blue",
  partial: "yellow",
  skipped: "",
  failed: "red",
};

export function HealthScreen() {
  const [status, setStatus] = useState<DataStatus | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.dataHealth().then(setStatus).catch((e) => setError(String(e)));
    api.appInfo().then(setInfo).catch(() => {});
  }, []);

  const runs = status?.lastRuns ?? [];
  const okSources = runs.filter((r) => r.status === "ok").length;
  const lastRun = runs.map((r) => r.startedAt).sort().pop();
  const missing = status?.watched.reduce((sum, w) => sum + w.missingDays, 0) ?? 0;
  const window = status?.watched.reduce((sum, w) => sum + w.windowDays, 0) ?? 0;
  // With thousands of followed sets, show the 50 with the most missing days.
  const worstWatched = [...(status?.watched ?? [])].sort((a, b) => b.missingDays - a.missingDays).slice(0, 50);

  // All sources fine: blue. Some partial or skipped: yellow. One failed: red.
  const sourcesTone = runs.some((r) => r.status === "failed")
    ? "alert"
    : runs.length > 0 && okSources < runs.length
      ? "sun"
      : "accent";
  const requests = status?.networkLast24h.reduce((sum, h) => sum + h.requests, 0) ?? 0;

  return (
    <>
      <header className="greeting">
        <div>
          <p className="kicker">Ce que la collecte a ramené, ce qui manque, et pourquoi</p>
          <h1>
            Santé des données{lastRun ? <span className="soft">, dernière collecte {formatTimestamp(lastRun)}</span> : null}
          </h1>
        </div>
      </header>

      {error && <p className="error">{error}</p>}
      {!status && !error && <p className="muted">Chargement…</p>}

      {status && (
        <div className="bento">
          <section className={`card span-3 ${sourcesTone}`}>
            <div className="icon">
              <PulseIcon />
            </div>
            <p className="label">Sources réussies</p>
            <p className="big medium">
              <CountUp value={okSources} />
              <span className="unit">/ {runs.length}</span>
            </p>
          </section>
          <section className="card span-3">
            <div className={`icon ${missing > 0 ? "red" : "blue"}`}>
              <ClockIcon />
            </div>
            <p className="label">Jours sans relevé, 30 derniers jours</p>
            <p className={`big medium ${missing > 0 ? "down" : ""}`}>
              <CountUp value={missing} />
              <span className="unit">/ {window}</span>
            </p>
          </section>
          <section className="card span-3">
            <div className="icon yellow">
              <BoxIcon />
            </div>
            <p className="label">Sets au catalogue</p>
            <p className="big medium">
              <CountUp value={status.catalogSets} />
            </p>
          </section>
          <section className="card span-3">
            <div className="icon blue">
              <GlobeIcon />
            </div>
            <p className="label">Requêtes, dernières 24 h</p>
            <p className="big medium">
              <CountUp value={requests} />
            </p>
          </section>

          <section className="card span-7">
            <div className="card-head">
              <h2>Dernière collecte par source</h2>
            </div>
            {runs.length === 0 ? (
              <div className="empty">
                <p>
                  Aucune collecte pour l'instant. Lance <code>brickstreet collect</code>, ou installe la tâche quotidienne
                  avec <code>brickstreet schedule install</code>.
                </p>
              </div>
            ) : (
              <ul className="rows">
                {runs.map((run) => (
                  <li key={run.source} className="row" style={{ gridTemplateColumns: "1fr auto" }}>
                    <span>
                      <span className="title">{SOURCE_LABEL[run.source]}</span>
                      <br />
                      <span className="sub">
                        {formatTimestamp(run.startedAt)} · {plural(run.callsUsed, "appel", "appels")}
                        {run.detail ? ` · ${run.detail}` : ""}
                      </span>
                    </span>
                    <span className={`pill ${STATUS_TONE[run.status]}${run.status === "running" ? " live" : ""}`}>
                      <span className="dot" />
                      {STATUS_LABEL[run.status]}
                    </span>
                  </li>
                ))}
              </ul>
            )}
            <p className="context">
              « Ignorée » : la source n'a pas de clé API, ajoute-la avec <code>brickstreet keys set</code>. « Partielle » : le
              quota du jour est atteint, la collecte reprendra demain.
            </p>
          </section>

          <section className="card span-5">
            <div className="card-head">
              <h2>Requêtes des dernières 24 heures</h2>
            </div>
            {status.networkLast24h.length === 0 ? (
              <p className="context">Aucune requête sortante.</p>
            ) : (
              <ul className="rows">
                {status.networkLast24h.map((h) => (
                  <li key={h.host} className="row" style={{ gridTemplateColumns: "1fr auto" }}>
                    <span className="path">{h.host}</span>
                    <span className="num title">{h.requests}</span>
                  </li>
                ))}
              </ul>
            )}
            {info && (
              <p className="context">
                BrickStreet {info.version} · {info.os} {info.arch} · télémétrie : {info.telemetry ? "activée" : "aucune"}
              </p>
            )}
          </section>

          <section className="card span-12">
            <div className="card-head">
              <h2>Sets suivis</h2>
              <span className="context">
                {status.watched.length > worstWatched.length
                  ? `Les ${worstWatched.length} sets avec le plus de jours manquants, sur ${status.watched.length.toLocaleString("fr-FR")}`
                  : "BrickStreet ne comble jamais un jour manquant par un chiffre inventé"}
              </span>
            </div>
            {status.watched.length === 0 ? (
              <p className="context">Aucun set suivi.</p>
            ) : (
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Set</th>
                      <th className="num">Relevés</th>
                      <th className="num">Ventes</th>
                      <th>Dernier relevé</th>
                      <th className="num">Jours manquants</th>
                    </tr>
                  </thead>
                  <tbody>
                    {worstWatched.map((w) => (
                      <tr key={w.setNum}>
                        <td>
                          <strong>{w.setName}</strong> <span className="muted num">{w.setNum}</span>
                        </td>
                        <td className="num">{w.snapshots}</td>
                        <td className="num">{w.sales}</td>
                        <td className="nowrap">{w.lastSnapshot ? formatDay(w.lastSnapshot) : "jamais"}</td>
                        <td className="num">
                          <span className={`pill ${w.missingDays === 0 ? "blue" : w.missingDays < w.windowDays / 2 ? "yellow" : "red"}`}>
                            {w.missingDays} / {w.windowDays}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>
        </div>
      )}
    </>
  );
}

/** French labels for the purposes the Rust side records (sources::Purpose). */
const PURPOSE_LABEL: Record<string, string> = {
  login: "Connexion",
  "catalog sync": "Catalogue",
  "collection import": "Import de collection",
  "price snapshot": "Relevé de prix",
  "id lookup": "Recherche d'identifiant",
  "exchange rates": "Taux de change",
};

export function NetworkScreen() {
  const [entries, setEntries] = useState<NetworkEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.networkLog(300).then(setEntries).catch((e) => setError(String(e)));
  }, []);

  const failed = entries?.filter((e) => !e.status || e.status >= 400).length ?? 0;
  const hosts = new Set(entries?.map((e) => e.host)).size;

  return (
    <>
      <header className="greeting">
        <div>
          <p className="kicker">Chaque requête envoyée par BrickStreet, la plus récente en premier. Les clés sont masquées.</p>
          <h1>
            Journal réseau{" "}
            {entries && entries.length > 0 && (
              <span className="soft">
                · {plural(entries.length, "requête", "requêtes")} vers {plural(hosts, "site", "sites")}
              </span>
            )}
          </h1>
        </div>
        {entries && entries.length > 0 && (
          <span className={`pill ${failed > 0 ? "red" : "blue"}`}>
            <span className="dot" />
            {failed > 0 ? plural(failed, "échec", "échecs") : "Aucun échec"}
          </span>
        )}
      </header>

      {error && <p className="error">{error}</p>}
      {entries && entries.length === 0 && (
        <section className="card">
          <p className="context">Aucune requête enregistrée.</p>
        </section>
      )}
      {entries && entries.length > 0 && (
        <section className="card">
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th>Quand</th>
                  <th>Pourquoi</th>
                  <th>Requête</th>
                  <th className="num">Réponse</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((e, i) => (
                  <tr key={`${e.at}-${i}`}>
                    <td className="nowrap">{formatTimestamp(e.at)}</td>
                    <td className="nowrap">{PURPOSE_LABEL[e.purpose] ?? e.purpose}</td>
                    <td className="path">
                      {e.method} {e.host}
                      {e.pathRedacted}
                    </td>
                    <td className="num">
                      <span className={`pill ${e.status && e.status < 400 ? "blue" : "red"}`}>{e.status ?? "aucune"}</span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}
    </>
  );
}
