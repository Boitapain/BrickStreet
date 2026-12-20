# Phase 0 — Bilan des spikes (2026-12-20)

Branche : `phase-0/foundations`. Détail par chantier dans les fichiers de ce dossier.

## Ce qui est vérifié en local (Mac Apple Silicon)

| Chantier | Rapport | Résultat |
|---|---|---|
| Stockage chiffré | [store.md](store.md) | SQLite + SQLCipher 4.21 (OpenSSL 4.1 compilé avec le projet) : base **et** journal WAL chiffrés, mauvaise clé refusée, schéma v1 (9 tables, montants en entiers), clé dans le trousseau du système, dérivation Argon2id. 21 tests. |
| Sources de données | [sources.md](sources.md) | Clients Brickset, BrickLink (signature OAuth 1.0a validée sur 3 vecteurs officiels), Brick Owl, Rebrickable (CSV + API), BCE ; budget d'appels par source ; journal réseau avec secrets masqués. 54 tests. **BCE testée en réel** (1 EUR = 1,0704 USD, cours du 18/12). |
| Conseiller IA | [advisor.md](advisor.md) | Garde-fous « zéro chiffre inventé » : repères `{{fact:…}}`, validateur (chiffres, symboles monétaires, « achète / vends »), une nouvelle tentative puis réponse de repli. 28 tests avec un faux serveur d'IA. Script de test réel prêt, **non lancé**. |
| App Tauri | [app.md](app.md) | Tauri 2.13 + React/Vite, CSP stricte, premier écran qui appelle du Rust. `.app` de 38,5 Mio construit et lancé sur ce Mac. |
| CI et licences | [ci.md](ci.md) | Workflows 3 OS (`ci.yml`, `app.yml`), cargo-deny (licences + failles), Dependabot, double licence MIT/Apache. **Jamais exécutés** (rien n'est poussé). |

Total : `cargo test --workspace` → **103 tests OK, 0 échec, 4 ignorés** (tests réels qui demandent des clés, le trousseau ou le modèle). `cargo clippy -D warnings` et `cargo fmt --check` propres.

## Ce qui reste à faire pour clore la phase 0

| # | Action | Qui | Pourquoi |
|---|---|---|---|
| 1 | Pousser la branche pour lancer la CI | toi (accord) puis Claude | Seule façon de vérifier Windows (OpenSSL + Perl, `aws-lc-rs`) et Linux |
| 2 | Créer tes clés Brickset, Brick Owl, Rebrickable (+ BrickLink si compte vendeur) | **toi** | Vérifier les vraies réponses : beaucoup de champs viennent de la doc et pas de réponses capturées (liste dans `sources.md`) |
| 3 | Lancer `scripts/spike-llm.sh` (environ 2,8 Go de téléchargement) | toi (accord) | Mesurer la fiabilité des appels d'outils de Qwen3.5-4B en vrai |
| 4 | Lire les conditions Rebrickable et BrickLink dans un navigateur | toi ou Claude (navigateur intégré) | Pages bloquées aux outils automatiques |
| 5 | Lancer le test du trousseau réel : `cargo test -p brickstreet-store -- --ignored` | toi | Écrit une entrée « brickstreet » dans ton trousseau |

Les clés d'API ne passent jamais par Claude : tu les saisis toi-même. La commande prévue pour ça arrive en phase 1.

## Décisions et écarts pris pendant la phase 0

- **Rust minimum** : 1.89 pour le workspace (exigé par `rusqlite` 0.44), 1.92 pour l'app (exigé par Tauri 2.13).
- **`llama-server`** refuse les outils et le format de réponse imposé dans la même requête : chaque réponse du conseiller se fait donc en deux appels (outils, puis réponse au format JSON).
- **Port par défaut de `llama-server`** : 9931.
- **Mac Intel** : `llama.cpp` ne publie aucun binaire précompilé. Le script s'arrête sur cette plateforme ; la décision reste ouverte (PRD §11).
- **`Money`** vit provisoirement dans `crates/sources` ; il passera dans `crates/core` en phase 1.
- **Limite connue du validateur** : il garantit que les chiffres viennent de la base, pas que le raisonnement est juste. Piste pour la phase 4 : calculer les comparaisons (« sous le prix public ») dans l'app et les exposer comme des faits.
- **Non testé** : écritures simultanées de l'app et du collecteur dans la base (phase 2), demandes répétées d'accès au trousseau sur macOS après chaque mise à jour d'une app non signée.

## Pour apprendre en parallèle

[../LEARNING.md](../LEARNING.md) : parcours Rust calé sur chaque phase du projet.
