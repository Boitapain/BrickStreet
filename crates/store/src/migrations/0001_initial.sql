-- Migration 1: initial schema.
--
-- Conventions (read these once, they apply to every table):
-- * Money is an INTEGER number of minor units (cents, pence...) plus an ISO 4217
--   currency code. Never REAL: floats cannot represent 0.10 exactly.
-- * Dates are TEXT 'YYYY-MM-DD'. Timestamps are TEXT ISO-8601 in UTC,
--   e.g. '2026-12-20T08:30:00Z'. Both sort correctly as plain text.
-- * condition: 'N' = new (sealed), 'U' = used.
-- * STRICT tables make SQLite reject values of the wrong type, like Rust does.
-- * Once released, this file must never change. Schema changes go in a new
--   migration file.

-- Catalog of LEGO sets (filled from the Rebrickable CSV and Brickset).
CREATE TABLE sets (
    set_num    TEXT PRIMARY KEY NOT NULL,     -- e.g. '75192-1'
    name       TEXT NOT NULL,
    year       INTEGER,
    theme      TEXT,
    pieces     INTEGER CHECK (pieces >= 0),
    minifigs   INTEGER CHECK (minifigs >= 0),
    image_url  TEXT,
    updated_at TEXT NOT NULL
) STRICT;

CREATE INDEX sets_theme_year ON sets (theme, year);

-- Official retail price (RRP) per region, plus regional availability dates.
-- Retirement estimates use first_available / last_available.
CREATE TABLE retail_prices (
    set_num         TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    region          TEXT NOT NULL,            -- 'US', 'UK', 'CA', 'DE'
    amount_minor    INTEGER NOT NULL CHECK (amount_minor >= 0),
    currency        TEXT NOT NULL CHECK (length(currency) = 3),
    first_available TEXT,
    last_available  TEXT,
    source          TEXT NOT NULL,            -- e.g. 'brickset'
    PRIMARY KEY (set_num, region, source)
) STRICT;

-- Aggregated market prices, one row per set / source / condition / kind / day.
-- kind = 'sold' (completed sales) or 'stock' (current listings): sold and
-- asking prices are never mixed (PRD principle 2).
CREATE TABLE price_snapshots (
    id            INTEGER PRIMARY KEY,
    set_num       TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    source        TEXT NOT NULL,              -- 'bricklink', 'brickowl'
    condition     TEXT NOT NULL CHECK (condition IN ('N', 'U')),
    kind          TEXT NOT NULL CHECK (kind IN ('sold', 'stock')),
    currency      TEXT NOT NULL CHECK (length(currency) = 3),
    min_minor     INTEGER CHECK (min_minor >= 0),
    avg_minor     INTEGER CHECK (avg_minor >= 0),
    max_minor     INTEGER CHECK (max_minor >= 0),
    qty_avg_minor INTEGER CHECK (qty_avg_minor >= 0), -- quantity-weighted average
    sample_size   INTEGER NOT NULL CHECK (sample_size >= 0),
    observed_at   TEXT NOT NULL,              -- day the market data describes
    collected_at  TEXT NOT NULL,              -- when BrickStreet fetched it
    -- One snapshot per day and combination: re-running the collector is safe.
    UNIQUE (set_num, source, condition, kind, currency, observed_at)
) STRICT;

-- Individual dated sales, when a source provides them (BrickLink price guide
-- detail gives date_ordered for the last 6 months).
CREATE TABLE sales (
    id               INTEGER PRIMARY KEY,
    set_num          TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    source           TEXT NOT NULL,
    condition        TEXT NOT NULL CHECK (condition IN ('N', 'U')),
    unit_price_minor INTEGER NOT NULL CHECK (unit_price_minor >= 0),
    currency         TEXT NOT NULL CHECK (length(currency) = 3),
    quantity         INTEGER NOT NULL CHECK (quantity > 0),
    date_ordered     TEXT NOT NULL,
    country          TEXT,                    -- ISO 3166 code of the seller, if known
    collected_at     TEXT NOT NULL
) STRICT;

CREATE INDEX sales_set_date ON sales (set_num, condition, date_ordered);

-- Portfolio: one row per purchase lot. A lot is closed when sold_on is set.
-- sold_price_minor is the sale price per unit, in the lot's currency.
-- Selling only part of a lot = split it into two rows first.
CREATE TABLE lots (
    id               INTEGER PRIMARY KEY,
    set_num          TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    condition        TEXT NOT NULL CHECK (condition IN ('N', 'U')),
    qty              INTEGER NOT NULL CHECK (qty > 0),
    unit_cost_minor  INTEGER NOT NULL CHECK (unit_cost_minor >= 0),
    fees_minor       INTEGER NOT NULL DEFAULT 0 CHECK (fees_minor >= 0), -- whole lot
    currency         TEXT NOT NULL CHECK (length(currency) = 3),
    purchased_on     TEXT NOT NULL,
    sold_on          TEXT,
    sold_price_minor INTEGER CHECK (sold_price_minor >= 0),
    notes            TEXT,
    -- Both sale fields are set together, or neither is.
    CHECK ((sold_on IS NULL) = (sold_price_minor IS NULL))
) STRICT;

CREATE INDEX lots_set ON lots (set_num);

-- Watchlist with optional low/high price targets.
CREATE TABLE watchlist (
    set_num           TEXT PRIMARY KEY NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    target_low_minor  INTEGER CHECK (target_low_minor >= 0),
    target_high_minor INTEGER CHECK (target_high_minor >= 0),
    currency          TEXT NOT NULL CHECK (length(currency) = 3),
    created_at        TEXT NOT NULL,
    CHECK (target_low_minor IS NULL OR target_high_minor IS NULL
           OR target_low_minor <= target_high_minor)
) STRICT;

-- Alerts raised by the collector. threshold is in minor units for price
-- alerts, and in months for 'retiring_soon'.
CREATE TABLE alerts (
    id           INTEGER PRIMARY KEY,
    set_num      TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    kind         TEXT NOT NULL CHECK (kind IN ('price_below', 'price_above', 'retiring_soon')),
    threshold    INTEGER NOT NULL,
    triggered_at TEXT NOT NULL,
    seen         INTEGER NOT NULL DEFAULT 0 CHECK (seen IN (0, 1))
) STRICT;

CREATE INDEX alerts_unseen ON alerts (seen, triggered_at);

-- Every outgoing request, for the "Network log" screen (PRD principle 1).
-- path_redacted never contains API keys, tokens or signatures.
CREATE TABLE network_log (
    id            INTEGER PRIMARY KEY,
    at            TEXT NOT NULL,
    host          TEXT NOT NULL,
    method        TEXT NOT NULL,
    path_redacted TEXT NOT NULL,
    status        INTEGER,                    -- NULL if no HTTP response (timeout...)
    purpose       TEXT NOT NULL               -- e.g. 'daily price snapshot'
) STRICT;

CREATE INDEX network_log_at ON network_log (at);

-- One row per collector run and source: powers the "Data health" screen and
-- the daily call budget per source.
CREATE TABLE collection_runs (
    id          INTEGER PRIMARY KEY,
    started_at  TEXT NOT NULL,
    finished_at TEXT,
    source      TEXT NOT NULL,
    calls_used  INTEGER NOT NULL DEFAULT 0 CHECK (calls_used >= 0),
    status      TEXT NOT NULL CHECK (status IN ('running', 'ok', 'partial', 'failed'))
) STRICT;

CREATE INDEX collection_runs_source ON collection_runs (source, started_at);
