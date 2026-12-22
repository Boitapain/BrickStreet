-- Migration 3: launch and exit dates of a set (sprint 2).
--
-- Brickset sends them with each set (`launchDate`, `exitDate`), and the set
-- page shows them: "on sale since", "retiring on". Sprint 1 called
-- `update_set_dates`, which silently did nothing because these columns did
-- not exist yet. Dates are 'YYYY-MM-DD' text, like everywhere else.
-- Nullable: most sets in the Rebrickable catalog have no known dates.
ALTER TABLE sets ADD COLUMN launch_date TEXT;
ALTER TABLE sets ADD COLUMN exit_date TEXT;
