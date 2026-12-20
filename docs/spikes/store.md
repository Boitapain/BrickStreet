# Spike : base chiffrée (SQLCipher) et secrets (trousseau)

Objectif de la phase 0 (PRD §7, §9) : prouver qu'on peut avoir une **base SQLite chiffrée** qui compile
sans dépendance système, et ranger sa clé dans le **trousseau de l'OS**, avec un repli par phrase de passe.
Résultat : **ça marche sur macOS arm64**. Windows et Linux restent à confirmer par la CI.

## Ce qui a été construit (crate `brickstreet-store`)

| Fichier | Rôle |
|---|---|
| `crates/store/src/db.rs` | `Database::open(chemin, &clé)` : vérifie que SQLCipher est bien présent, envoie la clé (`PRAGMA key = "x'…'"`, clé brute de 32 octets en hexadécimal), vérifie qu'elle ouvre le fichier, active les clés étrangères, le mode WAL et un délai d'attente de 5 s, puis lance les migrations. |
| `crates/store/src/migrations.rs` | Mini-gestionnaire de migrations fait maison : le numéro de version est stocké dans `PRAGMA user_version`. Chaque migration tourne dans une transaction. Refuse d'ouvrir une base créée par une version plus récente de l'app. |
| `crates/store/src/migrations/0001_initial.sql` | Schéma v1 : `sets`, `retail_prices`, `price_snapshots`, `sales`, `lots`, `watchlist`, `alerts`, `network_log`, `collection_runs`. |
| `crates/store/src/secret.rs` | `SecretKey` (effacée de la mémoire à la destruction, jamais affichée), trait `SecretStore` avec `KeyringStore` (trousseau, service `brickstreet`) et `MemoryStore` (tests), `load_or_create_db_key`, `SecretKey::from_passphrase` (Argon2id). |
| `crates/store/src/error.rs` | Erreurs lisibles (`StoreError`, `SecretError`), sans jamais contenir la clé. |
| `crates/store/tests/database.rs` | Tests d'intégration sur de vrais fichiers, dans des dossiers temporaires. |

Choix de schéma à retenir :
- **L'argent est un entier en unités mineures** (centimes) + un code devise ISO à 3 lettres. Jamais de nombre à virgule.
- Tables **`STRICT`** : SQLite refuse une valeur du mauvais type (un test vérifie qu'un prix `849.99` est rejeté).
- Les **clés étrangères** vers `sets` sont actives : un lot, une alerte ou un prix doit concerner un set présent dans le catalogue.
- `price_snapshots` a une contrainte d'unicité par set, source, état, type, devise et jour : relancer la collecte ne crée pas de doublons.
- Prix vendus et prix demandés ne sont jamais mélangés (`kind = 'sold' | 'stock'`, principe n° 2 du PRD).
- Dates en texte `AAAA-MM-JJ`, horodatages en texte ISO-8601 UTC.

Dépendances ajoutées : `rusqlite 0.44` (`bundled-sqlcipher-vendored-openssl`), `keyring 4.2`, `getrandom 0.4`,
`argon2 0.6`, `zeroize 1`, `thiserror 2`, et `tempfile 3` pour les tests.

## Ce qui est vérifié localement (Mac M1, 8 cœurs, 8 Go, macOS arm64, Rust 1.100)

```
cargo test -p brickstreet-store
test result: ok. 10 passed; 0 failed; 1 ignored   (tests unitaires)
test result: ok. 10 passed; 0 failed; 0 ignored   (tests d'intégration)
test result: ok. 1 passed; 0 failed; 0 ignored    (doc-test)

cargo clippy -p brickstreet-store --all-targets   → aucun avertissement
```

Ce que prouvent les tests :
- **Aller-retour chiffré** : on écrit, on ferme, on rouvre avec la même clé, on relit.
- **Mauvaise clé** : erreur claire `WrongKeyOrNotADatabase` (« wrong key, or the file is not a BrickStreet database »).
- **Le fichier est vraiment chiffré** : une chaîne témoin insérée en base est introuvable dans les octets bruts du fichier
  et du journal `-wal`, l'en-tête `SQLite format 3` est absent, et même les noms de tables sont illisibles.
  Une **expérience témoin** montre que la même recherche trouve bien la chaîne dans un fichier SQLite non chiffré.
- **Migrations idempotentes** : ouvrir la base 3 fois laisse la version à 1 et 9 tables.
- **Base trop récente refusée** (`user_version = 999`).
- **Clés étrangères et types** : lot sur un set inconnu refusé, prix à virgule refusé.
- **`MemoryStore`** : la clé créée au premier appel est la même au second, et deux magasins différents donnent deux clés différentes.
  Une clé stockée mais abîmée n'est **jamais écrasée** (sinon la base deviendrait illisible).
- **Phrase de passe** : même phrase + même sel = même clé ; sel ou phrase différents = autre clé ; sel trop court refusé.
- **Versions embarquées** (`cargo test -p brickstreet-store --test database reports_crypto -- --nocapture`) :
  `SQLite 3.54.1, SQLCipher 4.21.0 community, provider openssl OpenSSL 4.1.0`. Le test vérifie que le fournisseur
  de chiffrement est bien `openssl` (l'OpenSSL compilé avec l'app).

### Temps de compilation (mesurés dans un dossier `target` vide et séparé)

| Build | Temps |
|---|---|
| `cargo build -p brickstreet-store` à froid (debug) | **1 min 20 à 1 min 26** |
| `cargo build -p brickstreet-store --release` à froid | **2 min 10** |
| Recompilation après modification du crate | moins d'1 s |
| `cargo test -p brickstreet-store` (tests seulement) | environ 2 s |

Les mesures ont été prises pendant que 4 autres agents compilaient en parallèle : les chiffres sont un peu pessimistes.

## Ce qui surprend (à savoir)

1. **OpenSSL représente presque tout le temps de build** : le script de build d'`openssl-sys` (configure + make d'OpenSSL)
   prend **75 s sur 86 s** (rapport `cargo build --timings`). SQLCipher lui-même compile en 3 s.
   Le cache de la CI (`Swatinem/rust-cache`) est donc indispensable.
2. **C'est OpenSSL 4.1** (crate `openssl-src 400.1.0`), pas 3.x. Il faut `perl` et `make` pour le compiler
   (présents sur macOS et sur les runners Ubuntu ; Strawberry Perl sur Windows, déjà géré par la CI).
3. Sur macOS, sans le mot « vendored », SQLCipher utiliserait CommonCrypto (le chiffrement d'Apple).
   Avec notre feature, il utilise l'OpenSSL embarqué **sur les 3 OS** : même code de chiffrement partout, donc un fichier
   créé sur un Mac s'ouvre sur un PC.
4. **`keyring` est passé en version 4** et a été réorganisé (`keyring-core` + un crate par OS). La feature par défaut `v1`
   garde l'API simple (`Entry::new(service, nom)`). Sous Linux, elle utilise `zbus` (100 % Rust) :
   **plus besoin de `libdbus-1-dev`** pour ce crate (la CI peut garder l'installation, sans risque).
5. **Version minimale de Rust** : `rusqlite 0.44` exige **Rust 1.89** et `keyring 4.2` exige 1.88, alors que le workspace
   annonce `rust-version = "1.85"`. Il faut monter cette valeur à `1.89` dans le `Cargo.toml` racine (non modifié ici).
6. **Argon2 est 13 fois plus lent en mode debug** (environ 250 ms par dérivation, contre 20 ms en release).
   Sans gravité pour les tests, mais on peut ajouter `[profile.dev.package.argon2] opt-level = 3` au `Cargo.toml` racine.

## Ce qui n'est pas vérifié

- **Builds Windows et Linux** : non testés sur cette machine. C'est le rôle de la CI (`docs/spikes/ci.md`).
  Point d'attention Windows : la compilation d'OpenSSL avec Strawberry Perl et MSVC est le risque n° 1 du PRD (§10).
- **`KeyringStore` sur le vrai trousseau** : le test existe mais est marqué `#[ignore]` pour ne jamais écrire dans le
  trousseau de l'utilisateur. Il n'a **pas** été lancé. Pour le lancer à la main, en acceptant d'écrire (puis effacer)
  une entrée `brickstreet / test-entry-safe-to-delete` :
  `cargo test -p brickstreet-store -- --ignored keyring_store_round_trip`
- **Linux sans Secret Service** (serveur sans bureau, certains gestionnaires de fenêtres, runners CI) :
  `KeyringStore` renverra une erreur `Keychain`. L'app devra alors proposer la phrase de passe. Ce basculement n'est pas
  encore codé : c'est le travail de l'app (phase 1).
- **macOS et app non signée** : le trousseau associe l'entrée au binaire qui l'a créée. Avec une app signée ad hoc, chaque
  mise à jour risque de redemander « Autoriser l'accès au trousseau ? ». À tester avec un vrai `.dmg`.
- **Accès concurrent app + collecteur** sur la même base en WAL : configuré (WAL + délai de 5 s) mais pas testé avec deux processus.
- **Effacement de la clé en mémoire** : `SecretKey` et la commande `PRAGMA key` sont effacées, mais SQLite et SQLCipher
  gardent leur propre copie interne de la clé tant que la base est ouverte. C'est le fonctionnement normal de SQLCipher.

## Recommandations

1. **Garder `bundled-sqlcipher-vendored-openssl`** : le build marche sans rien installer sur Mac, et le coût (environ 75 s à froid)
   est payé une seule fois grâce au cache.
2. **Monter `rust-version` à `1.89`** dans le `Cargo.toml` racine.
3. **Mode phrase de passe** : le sel (16 octets, pas secret) doit être stocké à côté de la base, par exemple dans un fichier
   `brickstreet.salt`. Les paramètres Argon2id sont **figés dans le code** (19 Mio, 2 passes, 1 voie) : ne jamais les changer
   sans migration, sinon la même phrase donnerait une autre clé et la base deviendrait illisible.
4. **Sauvegarde de la clé** : si l'utilisateur perd son trousseau, ses données sont perdues. Prévoir en phase 1 un export
   « clé de secours » (affichage unique des 64 caractères hexadécimaux) dans les Réglages.
5. **Ne jamais modifier `0001_initial.sql`** une fois publié : toute évolution passe par un fichier `0002_….sql` ajouté à la liste `MIGRATIONS`.
6. Les autres crates doivent utiliser `brickstreet_store::rusqlite` (réexporté) plutôt que d'ajouter `rusqlite` eux-mêmes,
   pour n'avoir qu'une seule version de SQLCipher dans le binaire.
