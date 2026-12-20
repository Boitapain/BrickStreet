-- Migration 2: what the daily collector needs (sprint 1).
--
-- Same conventions as 0001_initial.sql: money in integer minor units, dates as
-- 'YYYY-MM-DD', timestamps as ISO-8601 UTC text, STRICT tables.

-- 1. Sales must never be stored twice. BrickLink returns the sales of the
--    last 6 months on every call, so each daily run sees mostly the same
--    rows again. A sale has no id in the API: two rows are "the same sale"
--    when every field matches. COALESCE because NULLs are never equal in a
--    UNIQUE index, so a sale without a country would escape the check.
CREATE UNIQUE INDEX sales_dedup ON sales (
    set_num, source, condition, date_ordered, unit_price_minor, currency, quantity,
    COALESCE(country, '')
);

-- 2. collection_runs: add the 'skipped' status (a source without API keys is
--    skipped, not failed) and a `detail` column for the reason or the error.
--    SQLite cannot change a CHECK constraint in place, so the table is rebuilt
--    (the documented "create, copy, drop, rename" recipe).
CREATE TABLE collection_runs_new (
    id          INTEGER PRIMARY KEY,
    started_at  TEXT NOT NULL,
    finished_at TEXT,
    source      TEXT NOT NULL,
    calls_used  INTEGER NOT NULL DEFAULT 0 CHECK (calls_used >= 0),
    status      TEXT NOT NULL
                CHECK (status IN ('running', 'ok', 'partial', 'skipped', 'failed')),
    detail      TEXT                          -- why skipped / what failed, for people
) STRICT;

INSERT INTO collection_runs_new (id, started_at, finished_at, source, calls_used, status)
    SELECT id, started_at, finished_at, source, calls_used, status FROM collection_runs;

DROP TABLE collection_runs;
ALTER TABLE collection_runs_new RENAME TO collection_runs;
CREATE INDEX collection_runs_source ON collection_runs (source, started_at);

-- 3. Daily ECB reference rates: units of `currency` for 1 EUR, as an integer
--    scaled by 10^8 (the ECB publishes at most 5 decimals: nothing is lost).
CREATE TABLE exchange_rates (
    rate_date    TEXT NOT NULL,               -- the day the ECB rates apply to
    currency     TEXT NOT NULL CHECK (length(currency) = 3),
    per_eur_e8   INTEGER NOT NULL CHECK (per_eur_e8 > 0),
    source       TEXT NOT NULL,               -- 'ecb'
    collected_at TEXT NOT NULL,
    PRIMARY KEY (rate_date, currency, source)
) STRICT;

-- 4. Identifiers of a set on other sites (e.g. Brick Owl BOIDs). Brick Owl
--    asks to look them up only occasionally, and its terms require a link to
--    the BOID page next to any Brick Owl price.
CREATE TABLE external_ids (
    set_num      TEXT NOT NULL REFERENCES sets (set_num) ON UPDATE CASCADE,
    source       TEXT NOT NULL,               -- 'brickowl'
    external_id  TEXT NOT NULL,
    looked_up_at TEXT NOT NULL,
    PRIMARY KEY (set_num, source)
) STRICT;

-- 5. Small pieces of collector state kept between runs (the collector is a
--    short-lived process): daily call budgets (JSON) and "already checked
--    today" markers. Keys are documented in the collector crate.
CREATE TABLE collector_state (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;
