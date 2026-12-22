import { invoke } from "@tauri-apps/api/core";

// Mirrors of the Rust types sent by `src-tauri/src/lib.rs` (camelCase JSON).
// Dates are "YYYY-MM-DD" strings, timestamps ISO-8601 UTC strings.

/** Money as stored: integer minor units (cents) + ISO currency. */
export interface Money {
  minor_units: number;
  currency: string;
}

export type Source = "rebrickable" | "brickset" | "bricklink" | "brickowl" | "ecb";
export type Condition = "new" | "used";
export type Region = "US" | "UK" | "CA" | "DE";

export interface AppInfo {
  name: string;
  version: string;
  tauriVersion: string;
  os: string;
  arch: string;
  /** Always `false`: BrickStreet sends no telemetry (docs/PRD.md §1). */
  telemetry: boolean;
}

export interface CatalogStatus {
  sets: number;
  lastSync: string | null;
}

export interface CatalogSet {
  setNum: string;
  name: string;
  year: number | null;
  theme: string | null;
  pieces: number | null;
  imageUrl: string | null;
}

export interface RetailPrice {
  setNum: string;
  region: Region;
  price: Money;
  firstAvailable: string | null;
  lastAvailable: string | null;
  source: Source;
}

export interface Snapshot {
  setNum: string;
  source: Source;
  condition: Condition;
  kind: "sold" | "stock";
  currency: string;
  min: Money | null;
  avg: Money | null;
  max: Money | null;
  qtyAvg: Money | null;
  sampleSize: number;
  observedAt: string;
  collectedAt: string;
}

export interface HistoryPoint {
  source: Source;
  condition: Condition;
  day: string;
  avg: Money;
  sampleSize: number;
}

export interface Sale {
  setNum: string;
  source: Source;
  condition: Condition;
  unitPrice: Money;
  quantity: number;
  dateOrdered: string;
  country: string | null;
  collectedAt: string;
}

export interface WatchEntry {
  setNum: string;
  setName: string;
  currency: string;
  targetLow: Money | null;
  targetHigh: Money | null;
  createdAt: string;
}

export interface SetPage {
  set: CatalogSet;
  launchDate: string | null;
  exitDate: string | null;
  retailPrices: RetailPrice[];
  latest: Snapshot[];
  history: HistoryPoint[];
  recentSales: Sale[];
  watch: WatchEntry | null;
}

export interface WatchedSetHealth {
  setNum: string;
  setName: string;
  snapshots: number;
  sales: number;
  lastSnapshot: string | null;
  windowDays: number;
  missingDays: number;
}

export interface RunSummary {
  source: Source;
  status: "running" | "ok" | "partial" | "skipped" | "failed";
  startedAt: string;
  finishedAt: string | null;
  callsUsed: number;
  detail: string | null;
}

export interface DataStatus {
  catalogSets: number;
  watched: WatchedSetHealth[];
  lastRuns: RunSummary[];
  networkLast24h: { host: string; requests: number }[];
}

export interface NetworkEntry {
  at: string;
  host: string;
  method: string;
  pathRedacted: string;
  status: number | null;
  purpose: string;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  catalogStatus: () => invoke<CatalogStatus>("catalog_status"),
  search: (query: string) => invoke<CatalogSet[]>("catalog_search", { query }),
  setPage: (setNum: string) => invoke<SetPage | null>("set_page", { setNum }),
  watchAdd: (setNum: string, currency: string) => invoke<void>("watch_add", { setNum, currency }),
  watchRemove: (setNum: string) => invoke<boolean>("watch_remove", { setNum }),
  dataHealth: () => invoke<DataStatus>("data_health"),
  networkLog: (limit: number) => invoke<NetworkEntry[]>("network_log", { limit }),
};
