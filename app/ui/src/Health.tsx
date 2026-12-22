// Data health and network log: what BrickStreet collected, what is missing,
// and every request it sent. This is how the app earns trust.
import { useEffect, useState } from "react";
import { api, type AppInfo, type DataStatus, type NetworkEntry } from "./api";
import { SOURCE_LABEL, formatDay, formatTimestamp, plural } from "./format";

const STATUS_LABEL = {
  running: "en cours",
  ok: "réussie",
  partial: "partielle",
  skipped: "ignorée",
  failed: "en échec",
} as const;

export function HealthScreen() {
  const [status, setStatus] = useState<DataStatus | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.dataHealth().then(setStatus).catch((e) => setError(String(e)));
    api.appInfo().then(setInfo).catch(() => {});
  }, []);

  return (
    <>
      <div className="band blue studs">
        <h1>Santé des données</h1>
        <p>Ce que la collecte a ramené, ce qui manque, et pourquoi.</p>
      </div>
      {error && <p className="error">{error}</p>}
      {!status && !error && <p className="muted">Chargement…</p>}

      {status && (
        <>
          <section className="block">
            <div className="block-head">
              <h2>Dernière collecte par source</h2>
            </div>
            <p className="explain">
              Une source « ignorée » n'a pas de clé API : ajoute-la avec <code>brickstreet keys set</code>. Une collecte
              « partielle » a atteint le quota du jour et reprendra demain.
            </p>
            {status.lastRuns.length === 0 ? (
              <p className="muted">
                Aucune collecte pour l'instant. Lance <code>brickstreet collect</code>, ou installe la tâche quotidienne avec{" "}
                <code>brickstreet schedule install</code>.
              </p>
            ) : (
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Source</th>
                      <th>Résultat</th>
                      <th>Quand</th>
                      <th className="num">Appels</th>
                      <th>Détail</th>
                    </tr>
                  </thead>
                  <tbody>
                    {status.lastRuns.map((run) => (
                      <tr key={run.source}>
                        <td className="nowrap">{SOURCE_LABEL[run.source]}</td>
                        <td>
                          <span className={`status ${run.status}`}>{STATUS_LABEL[run.status]}</span>
                        </td>
                        <td className="nowrap">{formatTimestamp(run.startedAt)}</td>
                        <td className="num">{run.callsUsed}</td>
                        <td className="muted">{run.detail ?? ""}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <section className="block">
            <div className="block-head">
              <h2>Sets suivis</h2>
              <span className="muted">{plural(status.catalogSets, "set", "sets")} au catalogue</span>
            </div>
            <p className="explain">
              Les jours manquants comptent les jours sans relevé sur les 30 derniers jours (Mac éteint, quota atteint, clé absente).
              BrickStreet ne comble jamais un trou par un chiffre inventé.
            </p>
            {status.watched.length === 0 ? (
              <p className="muted">Aucun set suivi.</p>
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
                    {status.watched.map((w) => (
                      <tr key={w.setNum}>
                        <td>
                          {w.setName} <span className="muted num">{w.setNum}</span>
                        </td>
                        <td className="num">{w.snapshots}</td>
                        <td className="num">{w.sales}</td>
                        <td>{w.lastSnapshot ? formatDay(w.lastSnapshot) : "jamais"}</td>
                        <td className="num">
                          {w.missingDays} / {w.windowDays}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <section className="block">
            <div className="block-head">
              <h2>Requêtes des dernières 24 heures</h2>
            </div>
            {status.networkLast24h.length === 0 ? (
              <p className="muted">Aucune requête sortante.</p>
            ) : (
              <table>
                <tbody>
                  {status.networkLast24h.map((h) => (
                    <tr key={h.host}>
                      <td className="path">{h.host}</td>
                      <td className="num">{plural(h.requests, "requête", "requêtes")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        </>
      )}

      {info && (
        <section className="block">
          <div className="block-head">
            <h2>Cette installation</h2>
          </div>
          <dl className="facts">
            <div>
              <dt>Version</dt>
              <dd>{info.version}</dd>
            </div>
            <div>
              <dt>Système</dt>
              <dd>
                {info.os} {info.arch}
              </dd>
            </div>
            <div>
              <dt>Télémétrie</dt>
              <dd>{info.telemetry ? "activée" : "aucune"}</dd>
            </div>
          </dl>
        </section>
      )}
    </>
  );
}

/** French labels for the purposes the Rust side records (sources::Purpose). */
const PURPOSE_LABEL: Record<string, string> = {
  login: "connexion",
  "catalog sync": "catalogue",
  "collection import": "import de collection",
  "price snapshot": "relevé de prix",
  "id lookup": "recherche d'identifiant",
  "exchange rates": "taux de change",
};

export function NetworkScreen() {
  const [entries, setEntries] = useState<NetworkEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.networkLog(300).then(setEntries).catch((e) => setError(String(e)));
  }, []);

  return (
    <>
      <div className="band yellow studs">
        <h1>Journal réseau</h1>
        <p>Chaque requête que BrickStreet a envoyée, la plus récente en premier. Les clés API sont masquées.</p>
      </div>
      {error && <p className="error">{error}</p>}
      {entries && entries.length === 0 && <p className="muted">Aucune requête enregistrée.</p>}
      {entries && entries.length > 0 && (
        <section className="block">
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
                    <td style={{ whiteSpace: "nowrap" }}>{formatTimestamp(e.at)}</td>
                    <td className="nowrap">{PURPOSE_LABEL[e.purpose] ?? e.purpose}</td>
                    <td className="path">
                      {e.method} {e.host}
                      {e.pathRedacted}
                    </td>
                    <td className={`num status ${e.status && e.status < 400 ? "ok" : "failed"}`}>
                      {e.status ?? "aucune"}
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

