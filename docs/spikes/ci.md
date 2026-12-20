# Spike : CI GitHub Actions sur les 3 OS

Objectif de la phase 0 (PRD §9) : **CI verte sur macOS, Windows et Linux**, y compris le build de SQLCipher.
Ce document décrit ce que fait la CI, ce qui n'est pas encore vérifié, et comment lire un échec.

## Ce que fait la CI

Fichier : `.github/workflows/ci.yml`. Elle tourne à chaque `push` et chaque `pull_request`.
Un nouveau push sur la même branche annule le run précédent (groupe `concurrency`).
Le workflow n'a que le droit de lire le dépôt (`permissions: contents: read`).

**Job `test`**, sur 3 machines en parallèle (une panne sur un OS n'arrête pas les autres) :

| Runner | Machine |
|---|---|
| `macos-latest` | macOS, Apple Silicon (arm64) |
| `windows-latest` | Windows x86_64, toolchain MSVC |
| `ubuntu-22.04` | Linux x86_64 (glibc plus ancienne, donc binaires compatibles avec plus de distributions) |

Étapes :
1. `actions/checkout` : récupère le code.
2. `dtolnay/rust-toolchain@stable` : Rust stable avec `rustfmt` et `clippy`.
3. Linux seulement : `apt-get install pkg-config libdbus-1-dev` (voir plus bas).
4. Windows seulement : vérifie la présence de Strawberry Perl et exporte `OPENSSL_SRC_PERL` (voir plus bas).
5. `Swatinem/rust-cache` : met en cache `~/.cargo` et `target/` pour accélérer les runs suivants.
6. `cargo fmt --all --check` : sur Linux seulement (le formatage ne dépend pas de l'OS).
7. `cargo clippy --workspace --all-targets -- -D warnings` : tout avertissement devient une erreur.
8. `cargo test --workspace`.

**Job `deny`** (Linux), via `EmbarkStudios/cargo-deny-action`, règles dans `deny.toml` :
- `licenses` : bloque toute dépendance dont la licence n'est pas dans la liste autorisée (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, MPL-2.0…). Les licences copyleft fortes (GPL, AGPL…) sont refusées. Les raisons sont commentées dans `deny.toml`.
- `advisories` : compare `Cargo.lock` à la base RustSec (failles connues, crates retirées). Ce job est **non bloquant** (`continue-on-error`) : une faille publiée un mardi ne doit pas casser toutes les PR. Il apparaît en échec dans l'onglet Actions ; il faut alors mettre à jour la dépendance, ou l'ignorer dans `deny.toml` avec une raison écrite.

**Dependabot** (`.github/dependabot.yml`) propose chaque semaine des PR de mise à jour pour Cargo (workspace et `app/src-tauri`), npm (`/app`) et les actions GitHub. Les mises à jour mineures sont groupées.
Si le `package.json` du front finit dans `app/ui/` plutôt que dans `app/`, corriger le `directory` npm.

L'app Tauri a son propre workflow (`.github/workflows/app.yml`) : il n'est pas décrit ici.

## Points propres à chaque OS

### Windows : Perl pour OpenSSL (le point le plus risqué)

`crates/store` utilise `rusqlite` avec `bundled-sqlcipher-vendored-openssl`. Cette option compile OpenSSL depuis ses sources via la crate `openssl-src`, et OpenSSL a besoin de **Perl** pour se configurer.

- `openssl-src` lance `perl ./Configure`. Le programme utilisé est, dans l'ordre : la variable `OPENSSL_SRC_PERL`, sinon `PERL`, sinon `perl` du `PATH` ([openssl-src, `src/lib.rs`](https://github.com/alexcrichton/openssl-src-rs/blob/main/src/lib.rs)).
- OpenSSL recommande **Strawberry Perl** pour les builds Visual C++ ([NOTES-WINDOWS.md d'OpenSSL](https://github.com/openssl/openssl/blob/master/NOTES-WINDOWS.md)). Un Perl de type MSYS (celui livré avec Git for Windows) produit des chemins au format Unix : pour les cibles Windows, OpenSSL s'arrête alors avec « This perl implementation doesn't produce Windows like paths » ([Configurations/windows-checker.pm](https://github.com/openssl/openssl/blob/master/Configurations/windows-checker.pm)). C'est le message à chercher dans les logs si Perl pose problème.
- L'image `windows-latest` installe Strawberry Perl via Chocolatey (`strawberryperl` dans [toolset-2025.json](https://github.com/actions/runner-images/blob/main/images/windows/toolsets/toolset-2025.json)), dans `C:\Strawberry` par défaut ([paquet Chocolatey](https://community.chocolatey.org/packages/StrawberryPerl)).

Choix : **pas d'action supplémentaire** (`shogo82148/actions-setup-perl` serait plus lent). Une étape vérifie que `C:\Strawberry\perl\bin\perl.exe` existe, affiche sa version et l'impose via `OPENSSL_SRC_PERL`, pour ne jamais tomber sur le Perl de Git.
Si GitHub retire Strawberry Perl de l'image, l'étape échoue avec un message clair. Correctif : ajouter avant elle `shogo82148/actions-setup-perl@v1` avec `distribution: strawberry`, et pointer `OPENSSL_SRC_PERL` vers le Perl installé.

**NASM** : OpenSSL l'utilise pour son code assembleur. Il n'est pas sur l'image Windows ; `openssl-src` le détecte et compile alors en `no-asm` (C pur, un peu plus lent, sans impact pour notre usage). Pour l'activer plus tard : action `ilammy/setup-nasm@v1`.

### Linux : `keyring` et D-Bus

La crate `keyring` stocke la clé de la base dans le trousseau du système. Sur Linux, selon les options choisies :
- backend `zbus` (par défaut dans `keyring` 4) : pur Rust, aucune bibliothèque système ;
- backend `dbus-secret-service` (option `sync-secret-service` de `keyring` 3) : lie `libdbus` via la crate `dbus`, donc il faut `pkg-config` et `libdbus-1-dev` au build (sauf option `vendored`).

Voir les [options de keyring 3.6](https://docs.rs/crate/keyring/3.6.3/features) et [de keyring 4](https://docs.rs/crate/keyring/latest/features). La CI installe les deux paquets dans tous les cas : quelques secondes, et le build passe quel que soit le backend retenu. `perl` et `make` sont déjà sur l'image Ubuntu pour OpenSSL.

### macOS

Rien de spécial : Perl, make et les outils Xcode sont présents. `keyring` utilise le Trousseau via le framework Security.

## Ce qui n'est pas vérifié avant le premier push

La CI n'a encore jamais tourné. À confirmer au premier run :

- [ ] **Build SQLCipher + OpenSSL vendu sur Windows MSVC.** Le point le plus incertain. Le projet `rusqlite` lui-même ne teste cette option que sur Linux ; son workflow contient un `TODO: find a way to test this on windows` ([main.yml de rusqlite](https://github.com/rusqlite/rusqlite/blob/master/.github/workflows/main.yml)). `libsqlite3-sys` affiche aussi un avertissement ancien disant que SQLCipher « bundled » n'est disponible que sur Unix, alors que son `build.rs` contient bien une branche Windows (nom de bibliothèque `libcrypto`). Si ça casse : lire la première erreur du linker (`LNK2019`, symbole non résolu) ou de `Configure`.
- [ ] Durée du premier build Windows (OpenSSL en `no-asm` : prévoir 10 à 20 min sans cache). Le `timeout-minutes: 60` laisse de la marge.
- [ ] `cargo fmt --check` et `clippy -D warnings` passent sur le code écrit en parallèle par les autres crates.
- [ ] Le job `licenses` : une dépendance peut avoir une licence non prévue (rare). La lire, puis l'ajouter à `allow` si elle est permissive, ou en `exceptions` pour une seule crate, avec un commentaire.
- [ ] Fins de ligne Windows : Git peut convertir les fichiers en CRLF au checkout. Si un test compare le contenu d'un fichier de test (CSV), il peut échouer seulement sur Windows. Correctif : un `.gitattributes` avec `* text=auto eol=lf`.
- [ ] `ubuntu-22.04` : vérifier que GitHub ne l'a pas annoncée comme dépréciée ; sinon passer à `ubuntu-24.04`.

## Lire un run en échec

1. Onglet **Actions** du dépôt, cliquer sur le run rouge. La liste des jobs montre quel OS ou quel job a échoué.
2. Ouvrir le job, puis l'étape marquée d'une croix. Les logs se déplient ; utiliser la recherche (loupe) avec `error`.
3. Remonter à la **première** erreur, pas la dernière : les suivantes en découlent souvent.
4. Selon l'étape :
   - **Check formatting** : lancer `cargo fmt --all` en local et committer.
   - **Clippy** : le message cite le fichier, la ligne et un lien vers l'explication du lint. Reproduire avec `cargo clippy --workspace --all-targets -- -D warnings`.
   - **Test** : chercher `panicked at` et `FAILED`. Relancer un seul test en local : `cargo test -p <crate> <nom_du_test>`.
   - **Erreur dans un `build.rs`** (`failed to run custom build command for openssl-sys` ou `libsqlite3-sys`) : c'est la compilation C. Lire le bloc `--- stderr` juste en dessous ; sur Windows, vérifier la sortie de l'étape « Use Strawberry Perl ».
   - **cargo-deny** : le message nomme la crate, sa licence ou l'identifiant `RUSTSEC-...` de la faille, et le chemin de dépendance qui l'amène.
5. Un échec seulement sur un OS ? Bouton **Re-run failed jobs** pour écarter un incident réseau, puis comparer avec les logs d'un OS vert.
6. Vider le cache si un build semble incohérent : onglet Actions → **Caches** → supprimer ceux de la branche.
