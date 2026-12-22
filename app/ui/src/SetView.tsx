// The set page: official price, dates, market prices and their history.
// Every number says where it comes from and when it was read.
import { useCallback, useEffect, useState } from "react";
import { api, type SetPage, type Snapshot } from "./api";
import { Brick, brickColor } from "./Brick";
import { PriceChart } from "./Chart";
import {
  CONDITION_LABEL,
  SOURCE_LABEL,
  daysUntil,
  formatDay,
  formatMoney,
  plural,
  relativeDays,
} from "./format";

/** Watched sets are priced in euros for now; the setting arrives with the Settings screen. */
const WATCH_CURRENCY = "EUR";

const REGION_LABEL = { US: "États-Unis", UK: "Royaume-Uni", CA: "Canada", DE: "Allemagne" } as const;

export function SetView({ setNum, onBack }: { setNum: string; onBack: () => void }) {
  const [page, setPage] = useState<SetPage | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    api
      .setPage(setNum)
      .then(setPage)
      .catch((e) => setError(String(e)));
  }, [setNum]);

  useEffect(load, [load]);

  const toggleWatch = async () => {
    if (!page) return;
    setBusy(true);
    try {
      if (page.watch) await api.watchRemove(setNum);
      else await api.watchAdd(setNum, WATCH_CURRENCY);
      load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const back = (
    <button className="button link" onClick={onBack}>
      ← Recherche
    </button>
  );

  if (error) return <>{back}<p className="error">{error}</p></>;
  if (page === undefined) return <>{back}<p className="muted">Chargement…</p></>;
  if (page === null) return <>{back}<p>Ce set n'est pas dans ton catalogue local.</p></>;

  const { set } = page;
  const hasMarket = page.latest.length > 0;

  return (
    <>
      {back}
      <header className="band red studs set-head">
        <Brick color={brickColor(set.setNum) === "#d01012" ? "#ffcf00" : brickColor(set.setNum)} size={72} />
        <div>
          <h1>{set.name}</h1>
          <p className="num">
            {[set.setNum, set.theme, set.year, set.pieces ? plural(set.pieces, "pièce", "pièces") : null]
              .filter(Boolean)
              .join(" · ")}
          </p>
        </div>
        <button className="button on-color" onClick={toggleWatch} disabled={busy}>
          {page.watch ? "Ne plus suivre" : "Suivre"}
        </button>
      </header>

      <section className="block">
        <div className="block-head">
          <h2>En boutique LEGO</h2>
          <span className="muted">Source : Brickset</span>
        </div>
        <dl className="facts">
          <div>
            <dt>Sortie</dt>
            <dd>{formatDay(page.launchDate)}</dd>
          </div>
          <div>
            <dt>Retrait</dt>
            <RetirementDate exitDate={page.exitDate} />
          </div>
          {page.retailPrices.map((r) => (
            <div key={r.region}>
              <dt>Prix public, {REGION_LABEL[r.region]}</dt>
              <dd className="num">
                {formatMoney(r.price)}
                {r.lastAvailable && <small>Vendu jusqu'au {formatDay(r.lastAvailable)}</small>}
              </dd>
            </div>
          ))}
        </dl>
        {page.retailPrices.length === 0 && !page.launchDate && (
          <p className="explain">
            Pas encore d'information Brickset. Elles arrivent à la prochaine collecte si le set est suivi et si ta clé
            Brickset est enregistrée (<code>brickstreet keys set brickset_api_key</code>).
          </p>
        )}
      </section>

      <section className="block red-edge">
        <div className="block-head">
          <h2>Prix du marché</h2>
          <span className="muted">Dernier relevé de chaque source</span>
        </div>
        {hasMarket ? (
          <MarketTable latest={page.latest} />
        ) : (
          <div className="empty">
            <p>
              <strong>Aucun prix relevé pour l'instant.</strong>{" "}
              {page.watch
                ? "Ce set est suivi : la collecte quotidienne remplira cette page. Tu peux aussi lancer "
                : "Suis ce set pour que la collecte quotidienne relève ses prix sur BrickLink et Brick Owl."}
              {page.watch && <code>brickstreet collect</code>}
            </p>
            {!page.watch && (
              <button className="button" onClick={toggleWatch} disabled={busy}>
                Suivre ce set
              </button>
            )}
          </div>
        )}
      </section>

      {page.history.length > 0 && (
        <section className="block">
          <div className="block-head">
            <h2>Historique des prix vendus</h2>
            <span className="muted">{plural(page.history.length, "relevé", "relevés")}</span>
          </div>
          <p className="explain">Prix moyen des ventes, un point par jour de collecte. L'historique s'allonge chaque jour.</p>
          <PriceChart history={page.history} />
        </section>
      )}

      {page.recentSales.length > 0 && (
        <section className="block">
          <div className="block-head">
            <h2>Dernières ventes</h2>
            <span className="muted">Source : BrickLink, 6 derniers mois</span>
          </div>
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th>Date</th>
                  <th>État</th>
                  <th className="num">Prix unitaire</th>
                  <th className="num">Quantité</th>
                  <th>Pays de l'acheteur</th>
                </tr>
              </thead>
              <tbody>
                {page.recentSales.map((s, i) => (
                  <tr key={`${s.dateOrdered}-${i}`}>
                    <td>{formatDay(s.dateOrdered)}</td>
                    <td>
                      <span className={`dot ${s.condition}`} />
                      {CONDITION_LABEL[s.condition]}
                    </td>
                    <td className="num">{formatMoney(s.unitPrice)}</td>
                    <td className="num">{s.quantity}</td>
                    <td>{s.country ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      <p className="footer-note">Données du catalogue : Rebrickable.com. Prix : BrickLink, Brick Owl, Brickset.</p>
    </>
  );
}

function RetirementDate({ exitDate }: { exitDate: string | null }) {
  if (!exitDate) return <dd>inconnue</dd>;
  const days = daysUntil(exitDate);
  // Under 6 months: the window to buy at retail price is closing.
  const className = days < 0 ? "retired" : days < 183 ? "retire-soon" : undefined;
  return (
    <dd className={className}>
      {formatDay(exitDate)}
      <small>{days < 0 ? `Retiré ${relativeDays(days)}` : `Retrait ${relativeDays(days)}`}</small>
    </dd>
  );
}

function MarketTable({ latest }: { latest: Snapshot[] }) {
  // One row per source and condition, sold and in stock side by side.
  const rows = new Map<string, { sold?: Snapshot; stock?: Snapshot; first: Snapshot }>();
  for (const s of latest) {
    const key = `${s.source}/${s.condition}`;
    const row = rows.get(key) ?? { first: s };
    row[s.kind] = s;
    rows.set(key, row);
  }
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th>Source</th>
            <th>État</th>
            <th className="num">Vendu (moy.)</th>
            <th className="num">Vendu (min – max)</th>
            <th className="num">Ventes</th>
            <th className="num">En vente (moy.)</th>
            <th className="num">Lots</th>
            <th>Relevé le</th>
          </tr>
        </thead>
        <tbody>
          {[...rows.values()].map(({ sold, stock, first }) => (
            <tr key={`${first.source}/${first.condition}`}>
              <td className="nowrap">{SOURCE_LABEL[first.source]}</td>
              <td className="nowrap">
                <span className={`dot ${first.condition}`} />
                {CONDITION_LABEL[first.condition]}
              </td>
              <td className="num">{formatMoney(sold?.avg)}</td>
              <td className="num">
                {sold?.min || sold?.max ? `${formatMoney(sold?.min)} – ${formatMoney(sold?.max)}` : "—"}
              </td>
              <td className="num">{sold ? sold.sampleSize : "—"}</td>
              <td className="num">{formatMoney(stock?.avg)}</td>
              <td className="num">{stock ? stock.sampleSize : "—"}</td>
              <td className="nowrap">{formatDay((sold ?? stock ?? first).observedAt)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
