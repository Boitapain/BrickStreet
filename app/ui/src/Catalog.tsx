// The catalog screen: browse the ~25,000 sets by theme, years and size, and
// follow a whole selection in one click (within the watchlist limit).
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  MAX_WATCHED,
  api,
  type BrowseItem,
  type BulkOutcome,
  type CatalogFilter,
  type ThemeCount,
} from "./api";
import { brickColor } from "./Brick";
import { SetPicture } from "./Picture";
import { featuredThemes, shortTheme } from "./themes";
import { CountUp } from "./Motion";
import { plural } from "./format";

const PAGE = 60;
/** Watched sets are priced in euros for now; the setting arrives with the Settings screen. */
const WATCH_CURRENCY = "EUR";
const CHIP_TONES = ["blue", "red", "yellow"] as const;

const PIECES = [
  { value: 1, label: "Tous les sets" },
  { value: 100, label: "100 pièces et plus" },
  { value: 500, label: "500 pièces et plus" },
  { value: 1000, label: "1 000 pièces et plus" },
  { value: 3000, label: "3 000 pièces et plus" },
];

type Confirm = { action: "watch" | "unwatch"; count: number } | null;

export function CatalogScreen({
  initial,
  onOpen,
}: {
  initial?: CatalogFilter;
  onOpen: (setNum: string) => void;
}) {
  const [filter, setFilter] = useState<CatalogFilter>({ minPieces: 1, ...initial });
  const [typed, setTyped] = useState(initial?.query ?? "");
  const [themes, setThemes] = useState<ThemeCount[]>([]);
  const [subThemes, setSubThemes] = useState<ThemeCount[]>([]);
  const [items, setItems] = useState<BrowseItem[]>([]);
  const [total, setTotal] = useState<number | null>(null);
  const [watchedHere, setWatchedHere] = useState(0);
  const [watchedAll, setWatchedAll] = useState(0);
  const [catalogSize, setCatalogSize] = useState(0);
  const [confirm, setConfirm] = useState<Confirm>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // The typed words reach the filter after a short pause.
  useEffect(() => {
    const timer = setTimeout(() => setFilter((f) => ({ ...f, query: typed.trim() || null })), 220);
    return () => clearTimeout(timer);
  }, [typed]);

  const refreshCounts = useCallback(() => {
    api.themes().then(setThemes).catch(() => {});
    api.subThemes().then(setSubThemes).catch(() => {});
    api.catalogStatus().then((s) => setCatalogSize(s.sets)).catch(() => {});
    api
      .browse({ watchedOnly: true }, 0, 0)
      .then((p) => setWatchedAll(p.total))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshCounts();
  }, [refreshCounts]);

  // A new filter starts again from the first page.
  const load = useCallback(() => {
    setConfirm(null);
    api
      .browse(filter, PAGE, 0)
      .then((page) => {
        setItems(page.items);
        setTotal(page.total);
        setError(null);
      })
      .catch((e) => setError(String(e)));
    api
      .browse({ ...filter, watchedOnly: true }, 0, 0)
      .then((p) => setWatchedHere(p.total))
      .catch(() => {});
  }, [filter]);

  useEffect(() => {
    load();
  }, [load]);

  const more = () => {
    api
      .browse(filter, PAGE, items.length)
      .then((page) => setItems((current) => [...current, ...page.items]))
      .catch((e) => setError(String(e)));
  };

  const toggle = async (item: BrowseItem) => {
    try {
      if (item.watched) await api.watchRemove(item.setNum);
      else await api.watchAdd(item.setNum, WATCH_CURRENCY);
      setItems((list) => list.map((i) => (i.setNum === item.setNum ? { ...i, watched: !i.watched } : i)));
      setWatchedHere((n) => n + (item.watched ? -1 : 1));
      setWatchedAll((n) => n + (item.watched ? -1 : 1));
    } catch (e) {
      setError(String(e));
    }
  };

  const apply = async (action: "watch" | "unwatch") => {
    setBusy(true);
    try {
      const outcome: BulkOutcome =
        action === "watch" ? await api.watchMatching(filter, WATCH_CURRENCY) : await api.unwatchMatching(filter);
      setNotice(
        action === "watch"
          ? `${plural(outcome.changed, "set ajouté", "sets ajoutés")} au suivi. Ils seront relevés à la prochaine collecte.`
          : `${plural(outcome.changed, "set retiré", "sets retirés")} du suivi. Leur historique est gardé.`,
      );
      refreshCounts();
      load();
    } catch (e) {
      setError(String(e));
      setConfirm(null);
    } finally {
      setBusy(false);
    }
  };

  const toFollow = total === null ? 0 : total - watchedHere;
  const room = MAX_WATCHED - watchedAll;
  const tooMany = toFollow > room;
  const wholeCatalog = !filter.query && !filter.theme && !filter.yearFrom && !filter.yearTo && !filter.watchedOnly;
  const topThemes = useMemo(() => themes.slice(0, 14), [themes]);
  const featured = useMemo(() => featuredThemes(themes, subThemes), [themes, subThemes]);
  // Sub-themes listed under their top-level theme in the theme menu.
  const subsByTop = useMemo(() => {
    const map = new Map<string, ThemeCount[]>();
    for (const sub of subThemes) {
      const top = sub.theme.split(" > ")[0];
      map.set(top, [...(map.get(top) ?? []), sub]);
    }
    return map;
  }, [subThemes]);

  const set = (patch: Partial<CatalogFilter>) => {
    setNotice(null);
    setFilter((f) => ({ ...f, ...patch }));
  };

  return (
    <>
      <header className="greeting">
        <div>
          <p className="kicker">
            {catalogSize.toLocaleString("fr-FR")} sets au catalogue · {watchedAll.toLocaleString("fr-FR")} suivis sur{" "}
            {MAX_WATCHED.toLocaleString("fr-FR")} possibles
          </p>
          <h1>
            Parcourir le catalogue <span className="soft">et tout suivre</span>
          </h1>
        </div>
      </header>

      <section className="card filters" aria-label="Filtres">
        <div className="search compact">
          <label htmlFor="catalog-query" className="sr-only">
            Nom ou numéro
          </label>
          <input
            id="catalog-query"
            type="search"
            placeholder="Nom ou numéro : falcon, 75…"
            value={typed}
            onChange={(e) => setTyped(e.target.value)}
            autoComplete="off"
          />
        </div>
        <div className="field-row">
          <label className="field">
            <span>Thème</span>
            <select value={filter.theme ?? ""} onChange={(e) => set({ theme: e.target.value || null })}>
              <option value="">Tous les thèmes</option>
              {themes.map((t) => {
                const subs = subsByTop.get(t.theme) ?? [];
                const whole = (
                  <option key={t.theme} value={t.theme}>
                    {subs.length > 0 ? `Tout ${t.theme}` : t.theme} ({t.sets.toLocaleString("fr-FR")})
                  </option>
                );
                if (subs.length === 0) return whole;
                return (
                  <optgroup key={t.theme} label={t.theme}>
                    {whole}
                    {subs.map((sub) => (
                      <option key={sub.theme} value={sub.theme}>
                        {shortTheme(sub.theme)} ({sub.sets.toLocaleString("fr-FR")})
                      </option>
                    ))}
                  </optgroup>
                );
              })}
            </select>
          </label>
          <label className="field small">
            <span>De</span>
            <input
              type="number"
              inputMode="numeric"
              placeholder="Année"
              value={filter.yearFrom ?? ""}
              onChange={(e) => set({ yearFrom: e.target.value ? Number(e.target.value) : null })}
            />
          </label>
          <label className="field small">
            <span>À</span>
            <input
              type="number"
              inputMode="numeric"
              placeholder="Année"
              value={filter.yearTo ?? ""}
              onChange={(e) => set({ yearTo: e.target.value ? Number(e.target.value) : null })}
            />
          </label>
          <label className="field">
            <span>Taille</span>
            <select value={filter.minPieces ?? 1} onChange={(e) => set({ minPieces: Number(e.target.value) })}>
              {PIECES.map((p) => (
                <option key={p.value} value={p.value}>
                  {p.label}
                </option>
              ))}
            </select>
          </label>
          <label className="switch">
            <input
              type="checkbox"
              checked={filter.watchedOnly ?? false}
              onChange={(e) => set({ watchedOnly: e.target.checked })}
            />
            <span>Seulement mes sets suivis</span>
          </label>
        </div>
        {topThemes.length > 0 && (
          <div className="chips" aria-label="Thèmes les plus fournis">
            {featured.map((f) => {
              const on = f.filter.theme ? filter.theme === f.filter.theme : filter.query === f.filter.query;
              return (
                <button
                  key={f.label}
                  className={`chip featured${on ? " on" : ""}`}
                  onClick={() => {
                    if (on) {
                      set({ theme: null });
                      if (f.filter.query) setTyped("");
                    } else if (f.filter.theme) {
                      set({ theme: f.filter.theme });
                    } else {
                      setTyped(f.filter.query ?? "");
                    }
                  }}
                >
                  ✿ {f.label}
                  {f.sets !== null && <span className="count">{f.sets.toLocaleString("fr-FR")}</span>}
                </button>
              );
            })}
            {topThemes.map((t, i) => (
              <button
                key={t.theme}
                className={`chip ${CHIP_TONES[i % 3]}${filter.theme === t.theme ? " on" : ""}`}
                onClick={() => set({ theme: filter.theme === t.theme ? null : t.theme })}
              >
                {t.theme}
                <span className="count">{t.sets.toLocaleString("fr-FR")}</span>
              </button>
            ))}
          </div>
        )}
      </section>

      <div className="result-bar">
        <p className="result-count">
          {total === null ? (
            "…"
          ) : (
            <>
              <strong>
                <CountUp value={total} />
              </strong>{" "}
              {total > 1 ? "sets" : "set"}
              {watchedHere > 0 && <span className="muted"> · {watchedHere.toLocaleString("fr-FR")} déjà suivis</span>}
            </>
          )}
        </p>
        <div className="actions">
          {watchedHere > 0 && (
            <button className="button ghost" onClick={() => setConfirm({ action: "unwatch", count: watchedHere })} disabled={busy}>
              Ne plus suivre ces sets
            </button>
          )}
          {toFollow > 0 && !wholeCatalog && (
            <button className="button" onClick={() => setConfirm({ action: "watch", count: toFollow })} disabled={busy}>
              Suivre les {toFollow.toLocaleString("fr-FR")} sets
            </button>
          )}
        </div>
      </div>

      {wholeCatalog && toFollow > 0 && (
        <p className="context">Choisis au moins un thème, des années ou des mots pour suivre une sélection.</p>
      )}

      {confirm && (
        <section className={`card confirm ${confirm.action === "watch" && tooMany ? "alert" : "sun"}`} role="alertdialog">
          {confirm.action === "watch" && tooMany ? (
            <>
              <p>
                <strong>C'est trop pour un seul jour de collecte.</strong> Tu suis déjà {watchedAll.toLocaleString("fr-FR")}{" "}
                sets, il reste de la place pour {Math.max(0, room).toLocaleString("fr-FR")}. Au-delà de{" "}
                {MAX_WATCHED.toLocaleString("fr-FR")}, Brick Owl ne pourrait plus relever chaque set tous les jours. Resserre
                le filtre (années, taille, thème).
              </p>
              <div className="actions">
                <button className="button ghost" onClick={() => setConfirm(null)}>
                  D'accord
                </button>
              </div>
            </>
          ) : (
            <>
              <p>
                {confirm.action === "watch" ? (
                  <>
                    <strong>Suivre {plural(confirm.count, "set", "sets")} ?</strong> La collecte quotidienne relèvera leurs prix
                    à partir de demain. Tu en suivras {(watchedAll + confirm.count).toLocaleString("fr-FR")} au total.
                  </>
                ) : (
                  <>
                    <strong>Ne plus suivre {plural(confirm.count, "set", "sets")} ?</strong> Les prix déjà relevés restent dans
                    ta base.
                  </>
                )}
              </p>
              <div className="actions">
                <button className="button ghost" onClick={() => setConfirm(null)} disabled={busy}>
                  Annuler
                </button>
                <button className="button" onClick={() => apply(confirm.action)} disabled={busy}>
                  {busy ? "Un instant…" : "Confirmer"}
                </button>
              </div>
            </>
          )}
        </section>
      )}

      {notice && <p className="notice">{notice}</p>}
      {error && <p className="error">{error}</p>}

      {total === 0 && (
        <section className="card">
          <p className="context">
            {catalogSize === 0 ? (
              <>
                Le catalogue est vide. Lance <code>brickstreet catalog sync</code> dans un terminal.
              </>
            ) : (
              "Aucun set ne correspond à ces filtres."
            )}
          </p>
        </section>
      )}

      <div className="set-grid">
        {items.map((item) => (
          <article
            key={item.setNum}
            className="set-card"
            style={{ "--tint": brickColor(item.setNum) } as React.CSSProperties}
          >
            <button className="set-open" onClick={() => onOpen(item.setNum)} aria-label={`Ouvrir ${item.name}`}>
              <SetPicture setNum={item.setNum} />
              <span>
                <span className="name">{item.name}</span>
                <br />
                <span className="sub num">
                  {item.setNum}
                  {item.year ? ` · ${item.year}` : ""}
                </span>
              </span>
              <span className="sub">
                {[item.theme, item.pieces ? plural(item.pieces, "pièce", "pièces") : null].filter(Boolean).join(" · ")}
              </span>
            </button>
            <button className={`follow${item.watched ? " on" : ""}`} onClick={() => toggle(item)}>
              {item.watched ? "✓ Suivi" : "+ Suivre"}
            </button>
          </article>
        ))}
      </div>

      {total !== null && items.length < total && (
        <button className="button ghost more" onClick={more}>
          Afficher {Math.min(PAGE, total - items.length)} sets de plus ({(total - items.length).toLocaleString("fr-FR")}{" "}
          restants)
        </button>
      )}
    </>
  );
}
