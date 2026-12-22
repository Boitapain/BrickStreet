// The set page: official price, dates, market prices and their history.
// Every number says where it comes from and when it was read; a missing one
// says why and what to do, and is never guessed.
import { useCallback, useEffect, useState } from "react";
import { api, type Money, type RetailPrice, type SetPage, type Snapshot } from "./api";
import { Brick, brickColor } from "./Brick";
import { PriceChart } from "./Chart";
import { ClockIcon, StoreIcon, TagIcon, TrendIcon } from "./Icons";
import { CountUp, useCountUp } from "./Motion";
import {
  CONDITION_LABEL,
  SOURCE_LABEL,
  daysUntil,
  formatDay,
  formatMoney,
  moneyValue,
  plural,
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

  useEffect(() => {
    load();
  }, [load]);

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
    <button className="back" onClick={onBack}>
      ← Retour
    </button>
  );

  if (error) return <>{back}<p className="error">{error}</p></>;
  if (page === undefined) return <>{back}<p className="muted">Chargement…</p></>;
  if (page === null) return <>{back}<p>Ce set n'est pas dans ton catalogue local.</p></>;

  const { set } = page;

  return (
    <>
      {back}
      <header className="greeting">
        <div style={{ display: "flex", gap: 18, alignItems: "center" }}>
          <Brick color={brickColor(set.setNum)} size={56} />
          <div>
            <p className="kicker num">
              {[set.setNum, set.theme, set.year, set.pieces ? plural(set.pieces, "pièce", "pièces") : null]
                .filter(Boolean)
                .join(" · ")}
            </p>
            <h1>{set.name}</h1>
          </div>
        </div>
        <button className={page.watch ? "button ghost" : "button"} onClick={toggleWatch} disabled={busy}>
          {page.watch ? "Ne plus suivre" : "Suivre ce set"}
        </button>
      </header>

      <div className="bento">
        <MarketHero page={page} onFollow={toggleWatch} busy={busy} />
        <RetirementCard exitDate={page.exitDate} launchDate={page.launchDate} />
        <RetailCard prices={page.retailPrices} />
        <MarketCard latest={page.latest} />

        {page.history.length > 0 && (
          <section className="card span-12">
            <div className="card-head">
              <h2>Historique des prix vendus</h2>
              <span className="context">{plural(page.history.length, "relevé", "relevés")}, un par jour de collecte</span>
            </div>
            <PriceChart history={page.history} />
          </section>
        )}

        {page.recentSales.length > 0 && (
          <section className="card span-12">
            <div className="card-head">
              <h2>Dernières ventes</h2>
              <span className="context">BrickLink, 6 derniers mois</span>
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
                      <td className="nowrap">{formatDay(s.dateOrdered)}</td>
                      <td>
                        <ConditionPill condition={s.condition} />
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
      </div>

      <p className="footer-note">Catalogue : Rebrickable.com. Prix : BrickLink, Brick Owl, Brickset.</p>
    </>
  );
}

function ConditionPill({ condition }: { condition: "new" | "used" }) {
  return (
    <span className={`pill ${condition === "new" ? "blue" : "red"}`}>
      <span className="dot" />
      {CONDITION_LABEL[condition]}
    </span>
  );
}

/** The sold snapshot to headline: BrickLink new first, then any new, then any used. */
function headline(latest: Snapshot[]): Snapshot | undefined {
  const sold = latest.filter((s) => s.kind === "sold" && s.avg);
  return (
    sold.find((s) => s.source === "bricklink" && s.condition === "new") ??
    sold.find((s) => s.condition === "new") ??
    sold[0]
  );
}

/** Money as "754" + "€" so the number can be large and the unit small. */
function splitMoney(money: Money): { value: string; unit: string } {
  const parts = new Intl.NumberFormat("fr-FR", {
    style: "currency",
    currency: money.currency,
    maximumFractionDigits: 0,
  }).formatToParts(moneyValue(money));
  const unit = parts.find((p) => p.type === "currency")?.value ?? money.currency;
  const value = parts
    .filter((p) => p.type !== "currency")
    .map((p) => p.value)
    .join("")
    .trim();
  return { value, unit };
}

function MarketHero({ page, onFollow, busy }: { page: SetPage; onFollow: () => void; busy: boolean }) {
  const top = headline(page.latest);
  if (!top || !top.avg) {
    return (
      <section className="card span-7">
        <div className="card-head">
          <div className="icon">
            <TrendIcon />
          </div>
        </div>
        <p className="label">Prix de revente</p>
        <div className="empty">
          <p>
            <strong>Aucun prix relevé pour l'instant.</strong>{" "}
            {page.watch
              ? "Ce set est suivi : la collecte quotidienne remplira cette page."
              : "Suis ce set pour que la collecte quotidienne relève ses prix sur BrickLink et Brick Owl."}
          </p>
          {page.watch ? (
            <code>brickstreet collect</code>
          ) : (
            <button className="button" onClick={onFollow} disabled={busy}>
              Suivre ce set
            </button>
          )}
        </div>
      </section>
    );
  }

  const avg = top.avg;
  // The premium over the official price, only when both are in the same currency.
  const retail = page.retailPrices.find((r) => r.price.currency === avg.currency);
  const ratio = retail ? avg.minor_units / retail.price.minor_units : null;

  return (
    <section className="card span-7">
      <div className="card-head">
        <div className="icon blue">
          <TrendIcon />
        </div>
        <span className="context">
          {SOURCE_LABEL[top.source]} · relevé le {formatDay(top.observedAt)}
        </span>
      </div>
      <p className="label">Vendu en moyenne, {CONDITION_LABEL[top.condition].toLowerCase()}</p>
      <div className="big-row">
        <BigMoney money={avg} />
        <div className="delta">
          {ratio !== null && retail && (
            <span className={`value ${ratio >= 1 ? "up" : "down"}`}>
              {ratio >= 1 ? "+" : "−"}
              {Math.abs((ratio - 1) * 100).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} % vs prix public
            </span>
          )}
          <span className="context">
            <strong>{plural(top.sampleSize, "vente", "ventes")}</strong> sur 6 mois · de {formatMoney(top.min)} à{" "}
            {formatMoney(top.max)}
          </span>
          {retail && (
            <span className="context">
              Prix public {REGION_LABEL[retail.region]} : {formatMoney(retail.price)}
            </span>
          )}
        </div>
      </div>
      {ratio !== null && <PremiumBands ratio={ratio} />}
    </section>
  );
}

/** A price that counts up to its real value; the unit stays small. */
function BigMoney({ money }: { money: Money }) {
  const shown = useCountUp(money.minor_units);
  const { value, unit } = splitMoney({ ...money, minor_units: Math.round(shown) });
  return (
    <p className="big">
      {value}
      <span className="unit">{unit}</span>
    </p>
  );
}

/**
 * Where the resale price sits compared with the official price, in three
 * bands. This shows a fact (the premium), not an advice: signals come later.
 */
function PremiumBands({ ratio }: { ratio: number }) {
  // Each band takes a third of the bar: [0.5, 1), [1, 1.5), [1.5, 2.5].
  const bands = [
    { from: 0.5, to: 1, label: "Sous le prix public" },
    { from: 1, to: 1.5, label: "Jusqu'à +50 %" },
    { from: 1.5, to: 2.5, label: "Au-delà de +50 %" },
  ];
  const index = ratio < 1 ? 0 : ratio < 1.5 ? 1 : 2;
  const band = bands[index];
  const within = Math.min(1, Math.max(0, (ratio - band.from) / (band.to - band.from)));
  const position = ((index + within) / 3) * 100;
  return (
    <div>
      <div className="bands" aria-label={`Écart au prix public : ${band.label}`}>
        {bands.map((b, i) => (
          <div key={b.label} className={`segment${i === index ? " on" : ""}`} />
        ))}
        <div className="marker" style={{ left: `calc(${position}% - 1px)` }} />
      </div>
      <div className="band-labels" style={{ marginTop: 8 }}>
        {bands.map((b) => (
          <span key={b.label}>{b.label}</span>
        ))}
      </div>
    </div>
  );
}

function RetirementCard({ exitDate, launchDate }: { exitDate: string | null; launchDate: string | null }) {
  const days = exitDate ? daysUntil(exitDate) : null;
  // Under 6 months the window to buy at the official price is closing: red.
  const soon = days !== null && days >= 0 && days < 183;
  const tone = days === null ? "" : soon ? "alert" : "accent";
  const months = days !== null && Math.abs(days) >= 120;
  const amount = days === null ? null : months ? Math.round(Math.abs(days) / 30.4) : Math.abs(days);

  return (
    <section className={`card span-5 ${tone}`}>
      <div className="card-head">
        <div className="icon">
          <ClockIcon />
        </div>
        <span className="context">Source : Brickset</span>
      </div>
      <p className="label">{days === null ? "Retrait du catalogue LEGO" : days >= 0 ? "Retrait dans" : "Retiré depuis"}</p>
      {amount === null ? (
        <p className="big medium">Date inconnue</p>
      ) : (
        <p className="big">
          <CountUp value={amount} />
          <span className="unit">{months ? "mois" : amount > 1 ? "jours" : "jour"}</span>
        </p>
      )}
      <p className="context">
        {exitDate ? `Retrait ${days !== null && days >= 0 ? "prévu le" : "le"} ${formatDay(exitDate)}` : "Brickset n'a pas encore de date."}
        {launchDate ? ` · en vente depuis le ${formatDay(launchDate)}` : ""}
      </p>
      {soon && (
        <span className="pill solid-yellow" style={{ alignSelf: "flex-start" }}>
          Bientôt retiré du catalogue LEGO
        </span>
      )}
    </section>
  );
}

function RetailCard({ prices }: { prices: RetailPrice[] }) {
  return (
    <section className="card span-4">
      <div className="card-head">
        <div className="icon yellow">
          <StoreIcon />
        </div>
        <span className="context">Source : Brickset</span>
      </div>
      <p className="label">Prix public LEGO</p>
      {prices.length === 0 ? (
        <p className="context">
          Pas encore connu. Il arrive avec la collecte si le set est suivi et si ta clé Brickset est enregistrée.
        </p>
      ) : (
        <ul className="rows">
          {prices.map((r) => (
            <li key={r.region} className="row" style={{ gridTemplateColumns: "1fr auto" }}>
              <span>
                <span className="title">{REGION_LABEL[r.region]}</span>
                {r.lastAvailable && (
                  <>
                    <br />
                    <span className="sub">Vendu jusqu'au {formatDay(r.lastAvailable)}</span>
                  </>
                )}
              </span>
              <span className="num title">{formatMoney(r.price)}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function MarketCard({ latest }: { latest: Snapshot[] }) {
  // One row per source and condition, sold and in stock side by side.
  const rows = new Map<string, { sold?: Snapshot; stock?: Snapshot; first: Snapshot }>();
  for (const s of latest) {
    const key = `${s.source}/${s.condition}`;
    const row = rows.get(key) ?? { first: s };
    row[s.kind] = s;
    rows.set(key, row);
  }

  return (
    <section className="card span-8">
      <div className="card-head">
        <div className="icon red">
          <TagIcon />
        </div>
        <span className="context">Dernier relevé de chaque source</span>
      </div>
      <p className="label">Prix du marché</p>
      {rows.size === 0 ? (
        <p className="context">Rien pour l'instant : les relevés arrivent avec la collecte quotidienne.</p>
      ) : (
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>Source</th>
                <th>État</th>
                <th className="num">Vendu, moyenne</th>
                <th className="num">Ventes</th>
                <th className="num">En vente, moyenne</th>
                <th className="num">Lots</th>
                <th>Relevé</th>
              </tr>
            </thead>
            <tbody>
              {[...rows.values()].map(({ sold, stock, first }) => (
                <tr key={`${first.source}/${first.condition}`}>
                  <td className="nowrap">{SOURCE_LABEL[first.source]}</td>
                  <td>
                    <ConditionPill condition={first.condition} />
                  </td>
                  <td className="num">{formatMoney(sold?.avg)}</td>
                  <td className="num">{sold ? sold.sampleSize : "—"}</td>
                  <td className="num">{formatMoney(stock?.avg)}</td>
                  <td className="num">{stock ? stock.sampleSize : "—"}</td>
                  <td className="nowrap">{formatDay((sold ?? stock ?? first).observedAt)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

