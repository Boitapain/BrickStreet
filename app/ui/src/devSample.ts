// DEVELOPMENT ONLY: lets `npm run dev` show the screens in a plain browser,
// without Tauri and without a database, to work on the design.
// Everything here is MADE-UP SAMPLE DATA, and the window says so in a banner.
// main.tsx loads this file only in dev mode and only outside Tauri, so it is
// never part of the built app.

const day = (offset: number) => {
  const d = new Date();
  d.setDate(d.getDate() + offset);
  return d.toISOString().slice(0, 10);
};
const eur = (cents: number) => ({ minor_units: cents, currency: "EUR" });

const sets = [
  { setNum: "75192-1", name: "Millennium Falcon", year: 2017, theme: "Star Wars > Ultimate Collector Series", pieces: 7541, imageUrl: null },
  { setNum: "10294-1", name: "Titanic", year: 2021, theme: "Icons", pieces: 9090, imageUrl: null },
  { setNum: "10497-1", name: "Galaxy Explorer", year: 2022, theme: "Icons", pieces: 1254, imageUrl: null },
  { setNum: "21318-1", name: "Tree House", year: 2019, theme: "Ideas", pieces: 3036, imageUrl: null },
];

const history = Array.from({ length: 24 }, (_, i) => [
  { source: "bricklink", condition: "new", day: day(i - 24), avg: eur(71_000 + Math.round(Math.sin(i / 3) * 1500) + i * 180), sampleSize: 4 },
  { source: "bricklink", condition: "used", day: day(i - 24), avg: eur(52_000 + Math.round(Math.cos(i / 4) * 1200) + i * 60), sampleSize: 3 },
]).flat();

const snapshot = (source: string, condition: string, kind: string, avg: number, n: number) => ({
  setNum: "75192-1", source, condition, kind, currency: "EUR",
  min: eur(avg - 6_000), avg: eur(avg), max: eur(avg + 9_000), qtyAvg: eur(avg - 500),
  sampleSize: n, observedAt: day(-1), collectedAt: new Date().toISOString(),
});

const page = (setNum: string) => {
  const set = sets.find((s) => s.setNum === setNum) ?? { ...sets[0], setNum };
  const falcon = setNum === "75192-1";
  return {
    set,
    launchDate: "2017-10-01",
    exitDate: falcon ? day(70) : null,
    retailPrices: [
      { setNum, region: "US", price: { minor_units: 84_999, currency: "USD" }, firstAvailable: "2017-10-01", lastAvailable: null, source: "brickset" },
      { setNum, region: "UK", price: { minor_units: 73_499, currency: "GBP" }, firstAvailable: "2017-10-01", lastAvailable: null, source: "brickset" },
      { setNum, region: "DE", price: eur(84_999), firstAvailable: "2017-10-01", lastAvailable: null, source: "brickset" },
    ],
    latest: falcon
      ? [
          snapshot("bricklink", "new", "sold", 75_400, 14),
          snapshot("bricklink", "new", "stock", 79_900, 38),
          snapshot("bricklink", "used", "sold", 53_800, 9),
          snapshot("bricklink", "used", "stock", 57_500, 21),
          snapshot("brickowl", "new", "sold", 76_200, 5),
        ]
      : [],
    history: falcon ? history : [],
    recentSales: falcon
      ? [1, 3, 4, 8, 12, 15].map((ago, i) => ({
          setNum, source: "bricklink", condition: i % 3 ? "new" : "used",
          unitPrice: eur(i % 3 ? 74_000 + i * 900 : 52_500), quantity: 1,
          dateOrdered: `${day(-ago)}T10:00:00Z`, country: ["FR", "DE", "BE", "NL"][i % 4], collectedAt: "",
        }))
      : [],
    watch: falcon ? { setNum, setName: set.name, currency: "EUR", targetLow: null, targetHigh: null, createdAt: "" } : null,
  };
};

const health = {
  catalogSets: 28_953,
  watched: [
    { setNum: "75192-1", setName: "Millennium Falcon", snapshots: 96, sales: 41, lastSnapshot: day(-1), windowDays: 30, missingDays: 6 },
    { setNum: "10294-1", setName: "Titanic", snapshots: 0, sales: 0, lastSnapshot: null, windowDays: 30, missingDays: 30 },
  ],
  lastRuns: [
    { source: "ecb", status: "ok", startedAt: `${day(-1)}T08:00:02Z`, finishedAt: null, callsUsed: 1, detail: null },
    { source: "brickset", status: "ok", startedAt: `${day(-1)}T08:00:03Z`, finishedAt: null, callsUsed: 1, detail: null },
    { source: "bricklink", status: "partial", startedAt: `${day(-1)}T08:00:04Z`, finishedAt: null, callsUsed: 120, detail: "BrickLink: daily quota used up, will continue tomorrow" },
    { source: "brickowl", status: "skipped", startedAt: `${day(-1)}T08:00:09Z`, finishedAt: null, callsUsed: 0, detail: "no API key (brickowl_api_key)" },
  ],
  networkLast24h: [
    { host: "api.bricklink.com", requests: 120 },
    { host: "brickset.com", requests: 1 },
    { host: "www.ecb.europa.eu", requests: 1 },
  ],
};

const network = Array.from({ length: 12 }, (_, i) => ({
  at: new Date(Date.now() - i * 61_000).toISOString(),
  host: i % 4 === 0 ? "brickset.com" : "api.bricklink.com",
  method: i % 4 === 0 ? "POST" : "GET",
  pathRedacted: i % 4 === 0 ? "/api/v3.asmx/getSets?apiKey=REDACTED" : "/api/store/v1/items/SET/75192-1/price?guide_type=sold&new_or_used=N",
  status: i === 5 ? 429 : 200,
  purpose: "price snapshot",
}));

// A made-up catalog of a few hundred sets, to try the catalog screen.
const THEMES = ["Star Wars", "City", "Technic", "Friends", "Ninjago", "Creator", "Icons", "Harry Potter", "Ideas", "Speed Champions"];
const NAMES = ["Starter Set", "Headquarters", "Rescue Truck", "Castle", "Race Car", "Space Shuttle", "Treehouse", "Market", "Dragon", "Fighter"];
const catalog = [
  ...sets,
  ...Array.from({ length: 420 }, (_, i) => ({
    setNum: `${60000 + i * 7}-1`,
    name: `${NAMES[i % NAMES.length]} ${Math.floor(i / NAMES.length) + 1}`,
    year: 2026 - (i % 18),
    theme: THEMES[(i * 7) % THEMES.length],
    pieces: (i * 137) % 4200,
    imageUrl: null,
  })),
  ...["Flower Bouquet", "Bonsai Tree", "Orchid", "Succulents", "Wildflower Bouquet", "Bird of Paradise"].map((name, i) => ({
    setNum: `${10280 + i * 9}-1`,
    name,
    year: 2021 + (i % 5),
    theme: "Icons > Botanical Collection",
    pieces: 600 + i * 113,
    imageUrl: null,
  })),
];
const followed = new Set(["75192-1", "10294-1"]);

type Filter = { query?: string | null; theme?: string | null; yearFrom?: number | null; yearTo?: number | null; minPieces?: number | null; watchedOnly?: boolean };
const matches = (f: Filter) =>
  catalog.filter((s) => {
    const top = (s.theme ?? "").split(" > ")[0];
    return (
      (!f.query ||
        f.query.toLowerCase().split(/\s+/).every((w) => `${s.name} ${s.setNum} ${s.theme}`.toLowerCase().includes(w))) &&
      (!f.theme || top === f.theme || s.theme === f.theme || (s.theme ?? "").startsWith(`${f.theme} > `)) &&
      (!f.yearFrom || (s.year ?? 0) >= f.yearFrom) &&
      (!f.yearTo || (s.year ?? 0) <= f.yearTo) &&
      (!f.minPieces || (s.pieces ?? 0) >= f.minPieces) &&
      (!f.watchedOnly || followed.has(s.setNum))
    );
  });

const handlers: Record<string, (args: Record<string, unknown>) => unknown> = {
  catalog_themes: () =>
    [...new Set(catalog.map((s) => (s.theme ?? "").split(" > ")[0]))]
      .map((theme) => {
        const inTheme = catalog.filter((s) => (s.theme ?? "").split(" > ")[0] === theme);
        const years = inTheme.map((s) => s.year ?? 0);
        return {
          theme,
          sets: inTheme.length * 37, // look like a real catalog
          watched: inTheme.filter((s) => followed.has(s.setNum)).length,
          firstYear: Math.min(...years),
          lastYear: Math.max(...years),
        };
      })
      .sort((a, b) => b.sets - a.sets),
  catalog_sub_themes: () =>
    [...new Set(catalog.map((s) => s.theme ?? "").filter((t) => t.includes(" > ")))].map((theme) => {
      const inTheme = catalog.filter((s) => s.theme === theme);
      return {
        theme,
        sets: inTheme.length * 9,
        watched: inTheme.filter((s) => followed.has(s.setNum)).length,
        firstYear: Math.min(...inTheme.map((s) => s.year ?? 0)),
        lastYear: Math.max(...inTheme.map((s) => s.year ?? 0)),
      };
    }),
  catalog_browse: ({ filter, limit, offset }) => {
    const found = matches(filter as Filter).sort((a, b) => (b.year ?? 0) - (a.year ?? 0));
    const start = Number(offset);
    return {
      total: found.length,
      items: found.slice(start, start + Number(limit)).map((s) => ({ ...s, watched: followed.has(s.setNum) })),
    };
  },
  watch_matching: ({ filter }) => {
    const found = matches(filter as Filter);
    const before = followed.size;
    found.forEach((s) => followed.add(s.setNum));
    return { matched: found.length, changed: followed.size - before, watchedTotal: followed.size };
  },
  unwatch_matching: ({ filter }) => {
    const found = matches(filter as Filter);
    const before = followed.size;
    found.forEach((s) => followed.delete(s.setNum));
    return { matched: found.length, changed: before - followed.size, watchedTotal: followed.size };
  },
  app_info: () => ({ name: "BrickStreet", version: "dev", tauriVersion: "—", os: "browser", arch: "—", telemetry: false }),
  catalog_status: () => ({ sets: 28_953, lastSync: new Date().toISOString() }),
  catalog_search: ({ query }) =>
    sets.filter((s) => `${s.setNum} ${s.name}`.toLowerCase().includes(String(query).toLowerCase())),
  set_page: ({ setNum }) => page(String(setNum)),
  watch_add: ({ setNum }) => {
    followed.add(String(setNum));
    return null;
  },
  watch_remove: ({ setNum }) => followed.delete(String(setNum)),
  data_health: () => health,
  network_log: () => network,
};

/** A made-up picture (an SVG box), so the cards look like the real thing. */
function samplePicture(setNum: string): string {
  const hue = [...setNum].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
    <rect x="70" y="40" width="260" height="210" rx="14" fill="hsl(${hue} 70% 55%)"/>
    <rect x="70" y="40" width="260" height="56" rx="14" fill="hsl(${hue} 70% 40%)"/>
    <text x="200" y="168" font-family="system-ui" font-size="40" font-weight="700" fill="#fff" text-anchor="middle">${setNum}</text>
  </svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Installs a fake Tauri bridge answering with the sample data above. */
export function installSample() {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args: Record<string, unknown>) => {
      const handler = handlers[cmd];
      if (!handler) throw new Error(`sample mode: no data for ${cmd}`);
      return structuredClone(handler(args ?? {}));
    },
    transformCallback: () => 0,
    // No app to serve pictures here: draw a placeholder box with the number.
    convertFileSrc: (setNum: string) => samplePicture(setNum),
  };
  document.body.dataset.sample = "true";
}
