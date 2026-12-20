# Apprendre Rust avec BrickStreet

Un parcours pour partir de zéro, à temps plein, calé sur la feuille de route (PRD §9).
L'idée : apprendre **juste avant** d'en avoir besoin, puis pratiquer tout de suite sur le vrai code du projet.
Toutes les ressources sont gratuites.

## Les ressources

| Ressource | Lien | Pour quoi |
|---|---|---|
| The Rust Programming Language (« le Book ») | <https://doc.rust-lang.org/book/> | La base. À lire dans l'ordre. |
| Rustlings | <https://github.com/rust-lang/rustlings> | Petits exercices qui compilent (ou pas) : `cargo install rustlings`, puis `rustlings init` |
| Rust by Example | <https://doc.rust-lang.org/rust-by-example/> | Des exemples courts quand un chapitre du Book reste flou |
| Tutoriel Tokio | <https://tokio.rs/tokio/tutorial> | L'asynchrone (requêtes HTTP, tâches en parallèle) |
| Serde | <https://serde.rs/> | Lire et écrire du JSON / CSV dans des structs |
| Docs Tauri 2 | <https://v2.tauri.app/> | L'application de bureau |
| Liste des lints Clippy | <https://rust-lang.github.io/rust-clippy/master/> | Comprendre un avertissement de Clippy |

Le Book existe aussi hors ligne : `rustup doc --book`.

## La méthode, chaque jour

1. **Matin** : un ou deux chapitres du Book, en tapant les exemples (ne pas copier-coller).
2. **Après-midi** : les exercices Rustlings du même thème, puis l'exercice BrickStreet de la phase.
3. **Fin de journée** : relire le code écrit par Claude dans le repo (voir la dernière section) et noter 3 questions.

Bloqué plus de 30 minutes ? Relire le message d'erreur en entier : le compilateur Rust explique souvent la solution.
`rustc --explain E0382` donne la page complète pour un code d'erreur.

---

## Phase 0 — Spikes + apprentissage (2 semaines)

**Lire** : Book chap. 1 à 10 (le PRD le prévoit). **Rustlings** : `00_intro` à `16_lifetimes` (plus les quiz).
En parallèle, lis les comptes rendus des spikes dans `docs/spikes/` pour voir à quoi sert chaque crate.

| Semaine | Book | Rustlings |
|---|---|---|
| 1 | 1–6 : installation, variables, possession (*ownership*), structs, enums, `match` | `00` à `08` |
| 2 | 7–10 : modules, collections, erreurs, génériques, traits, durées de vie | `09` à `16` |

**Concepts que nos crates utilisent déjà**
- **Possession et emprunt** (`&`, `&mut`, `.clone()`) : chap. 4. C'est LE concept de Rust ; prendre son temps.
- **Structs et enums** : `Set`, `Lot`, `Snapshot`, `Signal` dans `crates/core` sont des structs ; un signal « acheter / attendre / éviter » est un enum.
- **`Result` et l'opérateur `?`** : chap. 9. Toute lecture de fichier ou de base peut échouer.
- **Modules et workspace** : chap. 7 et 14.3. Le repo est un *workspace* : un `Cargo.toml` racine, six crates dans `crates/`.

**Exercice dans le repo** : sur une branche à toi, ouvre `crates/core/src/lib.rs`, ajoute une fonction
`pub fn prix_par_piece(prix_centimes: u64, pieces: u32) -> Option<u64>` qui renvoie `None` si `pieces == 0`,
puis un test `#[test]` pour chaque cas. Lance `cargo test -p brickstreet-core`.

## Phase 1 — Fondations : `core`, `store`, Rebrickable, Brickset (3–4 semaines)

**Lire** : Book chap. 11 (tests), 12 (projet en ligne de commande), 13 (closures, itérateurs), 14 (Cargo).
**Rustlings** : `17_tests`, `18_iterators`, `22_clippy`, `23_conversions`.
**À côté** : la page « Derive » du site Serde, et dans Rust by Example les sections *Error handling* et *Testing*.

**Concepts**
- **Erreurs typées avec `thiserror`** : un enum d'erreurs par crate (`StoreError`, `SourceError`…), `#[from]` pour convertir, `?` pour propager.
- **Serde** : `#[derive(Serialize, Deserialize)]` transforme une ligne CSV Rebrickable ou une réponse JSON Brickset en struct.
- **Itérateurs** : `.iter().filter(...).map(...).collect()` remplace la plupart des boucles.
- **Tests** : tests unitaires dans le fichier (`mod tests`), tests d'intégration dans `tests/`.
- **SQL avec `rusqlite`** : requêtes paramétrées (`?1`), jamais de `format!` pour construire du SQL.

**Exercice dans le repo** : écris un test dans `crates/store` qui ouvre une base temporaire, insère un set,
le relit et vérifie qu'il est identique. Puis casse volontairement le test pour lire le message d'échec.

## Phase 2 — Marché + collecte : BrickLink, Brick Owl, `brickstreet collect` (3–4 semaines)

**Lire** : Book chap. 15 (pointeurs intelligents : `Box`, `Rc`, `Arc`), 16 (concurrence), 17 (async/await).
**Puis** : le tutoriel Tokio en entier (*Hello Tokio* → *Select*), c'est le plus utile de la phase.
**Rustlings** : `19_smart_pointers`, `20_threads`, `24_async`.

**Concepts**
- **`async` / `.await` et Tokio** : appeler plusieurs API sans bloquer ; `tokio::spawn`, `tokio::time::sleep` pour respecter les limites d'appels.
- **`reqwest`** : client HTTP asynchrone (avec rustls, sans OpenSSL système).
- **Traits pour abstraire les sources** : un trait commun « source de prix », implémenté par BrickLink et Brick Owl. Les tests utilisent une fausse source.
- **`Arc` et partage d'état** : le budget d'appels est partagé entre tâches.
- **CLI** : sous-commandes du binaire `brickstreet` (`crates/cli`).

**Exercice dans le repo** : écris une fausse source qui implémente le trait des sources et renvoie des prix fixes,
puis un test `#[tokio::test]` qui vérifie que la collecte s'arrête quand le budget d'appels est épuisé.

## Phase 3 — Signaux + portefeuille (3–4 semaines)

**Lire** : Book chap. 18 (traits et objets-traits, `dyn Trait`), 19 (motifs, `match` avancé).
**Rustlings** : `21_macros`, et refaire les quiz.
**À côté** : Rust by Example, sections *Traits* et *Iterator*.

**Concepts**
- **Fonctions pures et très testées** : le moteur de signaux dans `core` ne fait aucune I/O. Entrée → sortie, facile à tester.
- **Motifs (`match`, `if let`, `let else`)** pour décrire les règles de chaque signal lisiblement.
- **Tests par tables** : un `Vec` de cas (entrée, sortie attendue) parcouru dans un seul test.
- **Arithmétique sûre** : montants en centimes (`u64`/`i64`), `checked_*` plutôt que des flottants pour l'argent.

**Exercice dans le repo** : ajoute un cas de test au moteur de signaux pour un set « bientôt retiré »
avec un historique de prix vide. Que doit-il répondre ? Écris le test avant de lire le code.

## Phase 4 — Conseiller IA local (3 semaines)

**Lire** : relire Book chap. 17 (async) et 9 (erreurs) ; sur serde.rs, les pages *Attributes* et *Enum representations*.

**Concepts**
- **JSON structuré** : les appels d'outils du modèle sont du JSON ; serde avec `#[serde(tag = "...")]` les transforme en enum.
- **Processus enfant** : `llama-server` lancé en *sidecar*, avec `tokio::process`.
- **Validation** : le validateur vérifie que chaque chiffre de la réponse vient d'un outil. C'est du code pur, donc très testable.

**Exercice dans le repo** : ajoute une « question piège » à la suite de tests de `crates/advisor`
(une question qui pousserait le modèle à inventer un prix) et vérifie que le validateur la rejette.

## Phase 5 — App Tauri, design + release (2 semaines, l'app démarre dès la phase 1)

**Lire** : les docs Tauri 2 : *Create a Project*, *Calling Rust from the Frontend* (commandes), *State Management*, puis *Distribute*.
Côté front, la doc React (<https://react.dev/learn>) et Vite si besoin.

**Concepts**
- **Commandes Tauri** : une fonction Rust `#[tauri::command]` appelée depuis TypeScript ; arguments et retour passent par serde.
- **État partagé** : `tauri::State` pour la connexion à la base.
- **Permissions (capabilities)** : chaque plugin doit être autorisé explicitement.
- **Erreurs vers l'interface** : une erreur Rust doit devenir un message compréhensible à l'écran.

**Exercice dans le repo** : ajoute une commande Tauri `version()` qui renvoie la version du workspace et affiche-la dans le pied de page.

---

## Lire le code que Claude écrit

Ne pas tout lire ligne à ligne. Dans cet ordre :

1. **La doc générée** : `cargo doc --workspace --no-deps --open`. On voit chaque crate, ses types publics et leurs commentaires `///`.
2. **Les tests** : `cargo test --workspace`, puis lire les tests d'une crate. Ils montrent comment le code s'utilise.
3. **Le point d'entrée** : `src/lib.rs` (ou `src/main.rs` pour la CLI) puis les modules qu'il déclare (`mod ...;`).
4. **Clippy** : `cargo clippy --workspace --all-targets`. Ouvrir le lien de chaque avertissement : chacun explique une bonne pratique.
5. **Les dépendances** : `cargo tree -p brickstreet-store` montre ce que chaque crate tire.

Dans l'éditeur, l'extension **rust-analyzer** affiche le type de chaque variable au survol : c'est le meilleur professeur.

Questions à se poser en relisant :
- Qui possède cette valeur ? Pourquoi un `&` ici et un `.clone()` là ?
- Que se passe-t-il si cette fonction renvoie une erreur ? Où remonte-t-elle ?
- Ce test échouerait-il si je cassais le code ? (Essaie : c'est le meilleur moyen de comprendre.)

Ce que la CI vérifie (et donc ce qu'il faut lancer avant de pousser) : `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
Détails dans [docs/spikes/ci.md](spikes/ci.md).

## Pour aller plus loin (optionnel, gratuit)

- *Comprehensive Rust* (cours de Google) : <https://google.github.io/comprehensive-rust/>
- *Rust Cookbook* : recettes courantes (CSV, HTTP, dates) : <https://rust-lang-nursery.github.io/rust-cookbook/>
- Le forum <https://users.rust-lang.org/> : les débutants y sont bien accueillis.
