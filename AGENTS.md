# Instructions for coding agents (Codex / GPT Astra and others)

BrickStreet is a free, open-source, local desktop app for LEGO® collectors and resellers.
Product spec: `docs/PRD.md` (French). Read the sections your task points to before coding.

## Layout
- `crates/core`: pure domain types (Money, SetNum, Condition, Source). No I/O.
- `crates/store`: SQLCipher-encrypted SQLite, migrations in `src/migrations/NNNN_*.sql`, repos in `src/repo/`.
- `crates/sources`: HTTP clients (Rebrickable, Brickset, BrickLink, Brick Owl, ECB). Every request goes through `HttpContext` so it is recorded in the network log with secrets redacted.
- `crates/collector`: daily collection and OS scheduling.
- `crates/advisor`: local LLM advisor guardrails.
- `crates/cli`: the `brickstreet` binary (clap). One file per command in `src/commands/`.
- `app/`: Tauri 2 desktop app (own Cargo.lock, not in the workspace).

## Rules
- Only touch the files your task lists. Never commit, push or switch branches: the reviewer does that.
- The maintainer is learning Rust: write simple, idiomatic code and doc comments that explain *why*. No clever macros.
- Money is always integer minor units + ISO currency (`brickstreet_core::Money`), never floats.
- Dates and times use `jiff` (not chrono).
- Never call real external APIs (Brickset, BrickLink, Brick Owl, Rebrickable) and never read, print or log secrets. Use `wiremock` in tests. When running the CLI, set `BRICKSTREET_SECRET_STORE=memory` and `BRICKSTREET_DATA_DIR=<temp dir>`.
- Never edit a migration that already exists: add a new numbered one.
- Before finishing, all of these must pass:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
- End with a short report: files changed, test summary line, assumptions you could not verify.
