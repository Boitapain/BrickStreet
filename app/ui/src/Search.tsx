// The home screen: search the local catalog, and see the sets you follow.
import { useEffect, useRef, useState } from "react";
import { api, type CatalogSet, type CatalogStatus, type WatchedSetHealth } from "./api";
import { Brick, brickColor } from "./Brick";
import { daysUntil, formatTimestamp, plural, relativeDays } from "./format";

export function SearchScreen({ onOpen }: { onOpen: (setNum: string) => void }) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<CatalogSet[] | null>(null);
  const [catalog, setCatalog] = useState<CatalogStatus | null>(null);
  const [watched, setWatched] = useState<WatchedSetHealth[]>([]);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    api.catalogStatus().then(setCatalog).catch((e) => setError(String(e)));
    api
      .dataHealth()
      .then((status) => setWatched(status.watched))
      .catch(() => {});
  }, []);

  // Search as you type, after a short pause.
  useEffect(() => {
    const text = query.trim();
    if (!text) {
      setResults(null);
      return;
    }
    const timer = setTimeout(() => {
      api
        .search(text)
        .then((sets) => {
          setResults(sets);
          setError(null);
        })
        .catch((e) => setError(String(e)));
    }, 180);
    return () => clearTimeout(timer);
  }, [query]);

  const catalogEmpty = catalog !== null && catalog.sets === 0;

  return (
    <>
      <header className="greeting">
        <div>
          <p className="kicker">
            {catalog && !catalogEmpty
              ? `${plural(catalog.sets, "set", "sets")} au catalogue local · mis à jour le ${formatTimestamp(catalog.lastSync)}`
              : "Catalogue local"}
          </p>
          <h1>
            Quel set regardes-tu <span className="soft">aujourd'hui ?</span>
          </h1>
        </div>
      </header>

      <form
        className="search"
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (results && results.length > 0) onOpen(results[0].setNum);
        }}
      >
        <label htmlFor="search" className="sr-only">
          Numéro ou nom du set
        </label>
        <input
          id="search"
          ref={input}
          type="search"
          placeholder="Numéro ou nom : 75192, millennium falcon…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          disabled={catalogEmpty}
          autoComplete="off"
        />
        <button className="button" type="submit" disabled={!results || results.length === 0}>
          Ouvrir
        </button>
      </form>

      {error && <p className="error">{error}</p>}

      {catalogEmpty && (
        <section className="card">
          <div className="empty">
            <p>
              <strong>Le catalogue est vide.</strong> Il se télécharge une fois depuis Rebrickable (moins de 1 Mo), puis se
              met à jour au plus une fois par jour. Dans un terminal :
            </p>
            <code>brickstreet catalog sync</code>
          </div>
        </section>
      )}

      {results !== null && (
        <section className="card" aria-label="Résultats">
          <div className="card-head">
            <h2>Résultats</h2>
            <span className="context">{plural(results.length, "set", "sets")}</span>
          </div>
          {results.length === 0 ? (
            <p className="muted">Aucun set ne correspond à « {query.trim()} ».</p>
          ) : (
            <ul className="rows">
              {results.map((set) => (
                <li key={set.setNum}>
                  <button className="row" onClick={() => onOpen(set.setNum)}>
                    <Brick color={brickColor(set.setNum)} size={34} />
                    <span>
                      <span className="title">{set.name}</span>
                      <br />
                      <span className="sub">{[set.theme, set.year].filter(Boolean).join(" · ")}</span>
                    </span>
                    <span className="end">
                      <span className="num">{set.setNum}</span>
                      {set.pieces ? <span className="sub">{plural(set.pieces, "pièce", "pièces")}</span> : null}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      )}

      {results === null && !catalogEmpty && (
        <>
          <div className="card-head" style={{ padding: "4px 4px 0" }}>
            <h2>Sets suivis</h2>
            <span className="context">La collecte quotidienne relève leurs prix</span>
          </div>
          {watched.length === 0 ? (
            <section className="card">
              <p className="muted">
                Aucun set suivi. Cherche un set, ouvre-le et choisis « Suivre » : ses prix seront relevés chaque jour.
              </p>
            </section>
          ) : (
            <div className="set-grid">
              {watched.map((w) => (
                <button
                  key={w.setNum}
                  className="set-card"
                  onClick={() => onOpen(w.setNum)}
                  style={{ "--tint": brickColor(w.setNum) } as React.CSSProperties}
                >
                  <Brick color={brickColor(w.setNum)} size={40} />
                  <span>
                    <span className="name">{w.setName}</span>
                    <br />
                    <span className="sub num">{w.setNum}</span>
                  </span>
                  <span className="foot">
                    {w.lastSnapshot ? (
                      <span className="pill blue">
                        <span className="dot" />
                        Relevé {relativeDays(daysUntil(w.lastSnapshot))}
                      </span>
                    ) : (
                      <span className="pill yellow">
                        <span className="dot" />
                        Pas encore relevé
                      </span>
                    )}
                  </span>
                </button>
              ))}
            </div>
          )}
        </>
      )}
    </>
  );
}

