// Sold-price history, drawn by hand in SVG: no chart library to download,
// audit or keep up to date. One line per (source, condition).
import type { HistoryPoint } from "./api";
import { CONDITION_LABEL, SOURCE_LABEL, formatDay, moneyValue, parseDay } from "./format";

const WIDTH = 1040;
const HEIGHT = 240;
const PAD = { top: 12, right: 16, bottom: 26, left: 64 };

interface Series {
  key: string;
  label: string;
  condition: "new" | "used";
  dashed: boolean;
  points: { t: number; v: number; day: string }[];
}

export function PriceChart({ history }: { history: HistoryPoint[] }) {
  // A chart mixing currencies would lie: show the most common one only.
  const currencies = new Map<string, number>();
  for (const p of history) currencies.set(p.avg.currency, (currencies.get(p.avg.currency) ?? 0) + 1);
  const currency = [...currencies.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
  const points = history.filter((p) => p.avg.currency === currency);
  if (!currency || points.length === 0) return null;

  const seriesByKey = new Map<string, Series>();
  for (const p of points) {
    const key = `${p.source}/${p.condition}`;
    let series = seriesByKey.get(key);
    if (!series) {
      series = {
        key,
        label: `${SOURCE_LABEL[p.source]}, ${CONDITION_LABEL[p.condition].toLowerCase()}`,
        condition: p.condition,
        dashed: p.source !== "bricklink",
        points: [],
      };
      seriesByKey.set(key, series);
    }
    series.points.push({ t: parseDay(p.day).getTime(), v: moneyValue(p.avg), day: p.day });
  }
  const series = [...seriesByKey.values()];

  const ts = points.map((p) => parseDay(p.day).getTime());
  const vs = series.flatMap((s) => s.points.map((p) => p.v));
  let [tMin, tMax] = [Math.min(...ts), Math.max(...ts)];
  let [vMin, vMax] = [Math.min(...vs), Math.max(...vs)];
  if (tMin === tMax) [tMin, tMax] = [tMin - 86_400_000, tMax + 86_400_000];
  const vPad = (vMax - vMin) * 0.1 || vMax * 0.05 || 1;
  [vMin, vMax] = [vMin - vPad, vMax + vPad];

  const x = (t: number) => PAD.left + ((t - tMin) / (tMax - tMin)) * (WIDTH - PAD.left - PAD.right);
  const y = (v: number) => PAD.top + (1 - (v - vMin) / (vMax - vMin)) * (HEIGHT - PAD.top - PAD.bottom);
  const money = new Intl.NumberFormat("fr-FR", { style: "currency", currency, maximumFractionDigits: 0 });
  const ticks = [0, 0.5, 1].map((f) => vMin + f * (vMax - vMin));
  const firstDay = points[0].day;
  const lastDay = points[points.length - 1].day;

  return (
    <figure style={{ margin: 0 }}>
      <svg
        className="chart"
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        role="img"
        aria-label={`Prix moyen vendu en ${currency}, du ${formatDay(firstDay)} au ${formatDay(lastDay)}`}
      >
        {ticks.map((v) => (
          <g key={v}>
            <line className="grid" x1={PAD.left} x2={WIDTH - PAD.right} y1={y(v)} y2={y(v)} />
            <text x={PAD.left - 8} y={y(v) + 4} textAnchor="end">
              {money.format(v)}
            </text>
          </g>
        ))}
        <text x={PAD.left} y={HEIGHT - 6}>
          {formatDay(firstDay)}
        </text>
        <text x={WIDTH - PAD.right} y={HEIGHT - 6} textAnchor="end">
          {formatDay(lastDay)}
        </text>
        {series.map((s) => {
          const color = s.condition === "new" ? "var(--blue)" : "var(--red)";
          const path = s.points.map((p, i) => `${i ? "L" : "M"}${x(p.t)},${y(p.v)}`).join(" ");
          const first = s.points[0];
          const last = s.points[s.points.length - 1];
          const bottom = HEIGHT - PAD.bottom;
          const area = `${path} L${x(last.t)},${bottom} L${x(first.t)},${bottom} Z`;
          const gradient = `fill-${s.key.replace(/[^a-z0-9]/gi, "")}`;
          return (
            <g key={s.key}>
              <defs>
                <linearGradient id={gradient} x1="0" x2="0" y1="0" y2="1">
                  <stop offset="0%" stopColor={color} stopOpacity="0.22" />
                  <stop offset="100%" stopColor={color} stopOpacity="0" />
                </linearGradient>
              </defs>
              {!s.dashed && <path className="area" d={area} fill={`url(#${gradient})`} />}
              {/* pathLength="1" lets the CSS draw the line from 0 to 1 whatever its real length. */}
              <path
                className={s.dashed ? "dashed" : "line"}
                d={path}
                pathLength={s.dashed ? undefined : 1}
                fill="none"
                stroke={color}
                strokeWidth="2.5"
                strokeLinejoin="round"
                strokeLinecap="round"
                strokeDasharray={s.dashed ? "6 4" : undefined}
              />
              {s.points.map((p) => (
                <circle key={p.day} cx={x(p.t)} cy={y(p.v)} r="3.5" fill="#fff" stroke={color} strokeWidth="2">
                  <title>{`${s.label} — ${formatDay(p.day)} : ${money.format(p.v)}`}</title>
                </circle>
              ))}
            </g>
          );
        })}
      </svg>
      <figcaption className="legend">
        {series.map((s) => (
          <span key={s.key}>
            <span className={`swatch ${s.condition}`} />
            {s.label}
            {s.dashed ? " (pointillés)" : ""}
          </span>
        ))}
        {currencies.size > 1 && <span>Seuls les prix en {currency} sont tracés.</span>}
      </figcaption>
    </figure>
  );
}
