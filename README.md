# BrickStreet

**A free, open-source, 100 % local desktop app that helps LEGO® collectors and resellers decide when to buy and when to sell — from real, sourced market data, with a local AI advisor that only gives signals and never invents a number.**

> 🚧 Early development (0.x). Nothing to install yet: the first public release is planned at the end of the roadmap's phase 5.

## Principles

- **No user data leaves your machine.** No account, no telemetry, no BrickStreet server. The app only talks to the APIs you configure, with your own keys.
- **Every number shows its source, date and sample size.** Sold prices and asking prices are never mixed up.
- **The AI advisor cannot invent figures.** It runs locally (llama.cpp) and can only cite facts computed by the app.
- **Signals, not orders.** No "buy" or "sell" instructions.
- **Legal data only.** No scraping: Rebrickable, Brickset, BrickLink, Brick Owl and ECB through their official APIs and downloads.

## Stack

Rust workspace (`crates/`) + Tauri 2 desktop app (`app/`, React + TypeScript), SQLite encrypted with SQLCipher, secrets in the OS keychain. Targets macOS, Windows and Linux.

## Documentation (French)

| | |
|---|---|
| [docs/PRD.md](docs/PRD.md) | Product spec: vision, scope, data sources, architecture, roadmap |
| [docs/VERSIONING.md](docs/VERSIONING.md) | Versioning and release process |
| [docs/LEARNING.md](docs/LEARNING.md) | Rust learning path mapped to the project |
| [docs/spikes/](docs/spikes/README.md) | Phase 0 technical spikes |

## Develop

```bash
cargo test --workspace            # Rust crates
cd app && npm install && npm run tauri dev   # desktop app
```

## History

The original Python/Streamlit prototype is archived under the git tag `python-draft`.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

LEGO® is a trademark of the LEGO Group, which does not sponsor, authorize or endorse this project.
