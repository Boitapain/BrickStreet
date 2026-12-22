// The home screen: search the local catalog, and see the sets you follow.
import { useEffect, useRef, useState } from "react";
import { api, type CatalogFilter, type CatalogSet, type CatalogStatus, type ThemeCount, type WatchedSetHealth } from "./api";
import { brickColor } from "./Brick";
import { SetPicture } from "./Picture";
import { featuredThemes } from "./themes";
import { daysUntil, formatTimestamp, plural, relativeDays } from "./format";

/** Followed sets shown on the home screen; the catalog screen lists them all. */
const HOME_WATCHED = 12;
const TILE_TONES = ["accent", "alert", "sun"] as const;

export function SearchScreen({
  onOpen,
  onBrowse,
}: {
  onOpen: (setNum: string) => void;
  onBrowse: (filter: CatalogFilter) => void;
}) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<CatalogSet[] | null>(null);
  const [catalog, setCatalog] = useState<CatalogStatus | null>(null);
  const [watched, setWatched] = useState<WatchedSetHealth[]>([]);
  const [themes, setThemes] = useState<ThemeCount[]>([]);
  const [subThemes, setSubThemes] = useState<ThemeCount[]>([]);
  const [error, setError] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    input.current?.focus();
    api.catalogStatus().then(setCatalog).catch((e) => setError(String(e)));
    api
      .dataHealth()
      .then((status) => setWatched(status.watched))
      .catch(() => {});
    api.themes().then(setThemes).catch(() => {});
    api.subThemes().then(setSubThemes).catch(() => {});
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
                    <SetPicture setNum={set.setNum} variant="thumb" />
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
          {themes.length > 0 && (
            <>
              <div className="card-head" style={{ padding: "4px 4px 0" }}>
                <h2>Explorer par thème</h2>
                <button className="link" onClick={() => onBrowse({})}>
                  Tout le catalogue →
                </button>
              </div>
              <div className="theme-tiles">
                {featuredThemes(themes, subThemes).map((f) => (
                  <button key={f.label} className="card theme-tile featured" onClick={() => onBrowse(f.filter)}>
                    <span className="label">✿ {f.label}</span>
                    <span className="big medium">{f.sets === null ? "→" : f.sets.toLocaleString("fr-FR")}</span>
                    <span className="context">fleurs et plantes en briques</span>
                  </button>
                ))}
                {themes.slice(0, 5).map((t, i) => (
                  <button key={t.theme} className={`card theme-tile ${TILE_TONES[i % 3]}`} onClick={() => onBrowse({ theme: t.theme })}>
                    <span className="label">{t.theme}</span>
                    <span className="big medium">{t.sets.toLocaleString("fr-FR")}</span>
                    <span className="context">
                      {t.watched > 0 ? `${t.watched.toLocaleString("fr-FR")} suivis` : "sets"}
                      {t.firstYear && t.lastYear ? ` · ${t.firstYear}–${t.lastYear}` : ""}
                    </span>
                  </button>
                ))}
              </div>
            </>
          )}

          <div className="card-head" style={{ padding: "4px 4px 0" }}>
            <h2>
              Sets suivis{" "}
              {watched.length > 0 && <span className="muted">({watched.length.toLocaleString("fr-FR")})</span>}
            </h2>
            {watched.length > HOME_WATCHED ? (
              <button className="link" onClick={() => onBrowse({ watchedOnly: true })}>
                Voir les {watched.length.toLocaleString("fr-FR")} sets suivis →
              </button>
            ) : (
              <span className="context">La collecte quotidienne relève leurs prix</span>
            )}
          </div>
          {watched.length === 0 ? (
            <section className="card">
              <p className="muted">
                Aucun set suivi. Ouvre le <strong>Catalogue</strong> pour suivre un thème entier en un clic, ou ouvre un set
                et choisis « Suivre ».
              </p>
            </section>
          ) : (
            <div className="set-grid">
              {watched.slice(0, HOME_WATCHED).map((w) => (
                <button
                  key={w.setNum}
                  className="set-card"
                  onClick={() => onOpen(w.setNum)}
                  style={{ "--tint": brickColor(w.setNum) } as React.CSSProperties}
                >
                  <SetPicture setNum={w.setNum} />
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

