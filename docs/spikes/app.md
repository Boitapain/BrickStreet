# Spike phase 0 : l'app de bureau (Tauri 2)

> Statut : terminé sur macOS (Apple Silicon), le 2026-12-20. Windows et Linux sont construits par la CI (`.github/workflows/app.yml`), pas encore vérifiés à la main.

## En bref

- Une coquille d'app Tauri 2 tourne : fenêtre « BrickStreet », un champ de recherche (pas encore branché) et un panneau **Santé de l'app** qui interroge le cœur Rust.
- Le front (React + TypeScript + Vite) et le Rust se parlent par une **commande** : `app_info`.
- La politique de sécurité du contenu (CSP) est stricte, et l'appel au Rust fonctionne quand même dans l'app empaquetée.
- Les plugins `notification`, `autostart` et `shell` sont installés et compilent, mais ne servent encore à rien.
- Sur ce Mac, de zéro à un `BrickStreet.app` : environ 2 minutes.

## Comment l'app est organisée

```
app/
├── package.json          # dépendances du front + script `tauri`
├── vite.config.ts        # Vite lit le front dans ui/ et écrit dans dist/
├── ui/                   # LE FRONT (ce que l'on voit)
│   ├── index.html
│   └── src/
│       ├── App.tsx       # l'écran d'accueil
│       ├── api.ts        # les appels vers le Rust, typés
│       └── styles.css    # variables CSS (palette future)
├── app-icon.svg          # icône provisoire (source des PNG/ICNS/ICO)
└── src-tauri/            # LE CŒUR RUST (ce qui tourne sur la machine)
    ├── Cargo.toml        # crate `brickstreet-app`, hors workspace racine
    ├── tauri.conf.json   # nom, identifiant, fenêtre, CSP, empaquetage
    ├── capabilities/
    │   └── default.json  # ce que la fenêtre a le droit de demander au Rust
    ├── icons/
    └── src/
        ├── main.rs       # point d'entrée, appelle lib.rs
        └── lib.rs        # commandes et plugins
```

### Le front et le Rust

Une app Tauri, c'est deux mondes :

1. **Le front** : une page web (React) affichée dans la vue web du système (WebKit sur macOS, WebView2 sur Windows, WebKitGTK sur Linux). Il ne voit ni les fichiers ni le réseau. Il affiche, c'est tout.
2. **Le Rust** : un vrai programme natif. Il lit la base, appelle les APIs, lancera plus tard le modèle IA. Le métier vivra dans les crates du workspace (`crates/core`, `crates/store`…). `src-tauri` ne fera que les relier à la fenêtre.

### Les commandes

Le front parle au Rust par des **commandes**. Côté Rust, c'est une fonction marquée `#[tauri::command]` :

```rust
#[tauri::command]
fn app_info() -> AppInfo { AppInfo::current() }
```

Côté front, on l'appelle par son nom (voir `ui/src/api.ts`) :

```ts
invoke<AppInfo>("app_info")
```

`AppInfo` donne la version de l'app, la version de Tauri, le système, l'architecture, et un drapeau `telemetry` toujours à `false`. Les champs sont transmis en camelCase (`tauriVersion`). Deux tests unitaires le vérifient (`cargo test`).

Pour ajouter une commande : écrire la fonction dans `lib.rs`, l'ajouter dans `tauri::generate_handler![...]`, puis écrire son équivalent typé dans `api.ts`.

### Les capacités (permissions)

Par défaut, Tauri 2 refuse tout à la fenêtre. Le fichier `capabilities/default.json` liste ce qu'elle a le droit de demander. Aujourd'hui : uniquement `core:default` (le minimum : événements, fenêtre, etc.). Nos propres commandes (`app_info`) n'ont pas besoin d'être listées.

Les plugins `notification`, `autostart` et `shell` sont **enregistrés côté Rust** (`lib.rs`) mais **la fenêtre n'a aucune permission sur eux**. C'est voulu :

- les notifications d'alerte viendront de la collecte, donc du Rust ;
- l'activation du démarrage automatique passera par une commande à nous, dans les Réglages ;
- le serveur IA (`llama-server`) sera lancé par le Rust comme « sidecar ». Un appel Rust ne passe pas par les capacités, donc la page web n'aura jamais le droit de lancer un programme.

Si un jour le front doit appeler un plugin directement, on ajoutera la permission précise (ex. `notification:allow-notify`), jamais un `:default` large sans raison.

### La CSP (sécurité du contenu)

Dans `tauri.conf.json`, la CSP de production n'autorise que :

- le code et les styles embarqués dans l'app (`'self'`), sans script ni style en ligne ;
- les images locales et `data:` ;
- les connexions vers le pont IPC de Tauri (`ipc:` et `http://ipc.localhost`) et vers `http://127.0.0.1:*` (le futur LLM local).

Aucune police externe, aucun CDN, aucun script distant, aucune mesure d'audience. Une `devCsp` un peu plus souple (styles et scripts en ligne, WebSocket du serveur Vite) ne s'applique qu'en `tauri dev`.

À prévoir : les images de sets viendront des CDN Brickset et Rebrickable (PRD §8). Il faudra ajouter leurs domaines exacts dans `img-src`, et rien d'autre.

### Identité

- Nom affiché : **BrickStreet** ; identifiant : `io.github.brickstreet.app` ; binaire : `brickstreet-app`.
- Licence : MIT OR Apache-2.0.
- Icône provisoire neutre (carré bleu, ligne jaune montante), sans logo LEGO, tenon ni minifig. Elle sera refaite à la passe design.
- Pied de page : la mention « LEGO® est une marque du groupe LEGO… » du PRD §8.
- Le style est volontairement sobre. `styles.css` déclare déjà les variables (`--bs-red`, `--bs-yellow`, `--bs-blue`, `--bs-green`, rayons, espacements) que la passe design avec Taste Skill remplira.

## Lancer l'app

Prérequis : Rust stable (1.92 ou plus) et Node 22 ou plus. Sur Linux, installer aussi les paquets système listés dans les [prérequis Tauri v2](https://v2.tauri.app/start/prerequisites/) (voir la CI).

```sh
cd app
npm install          # une seule fois
npm run tauri dev    # ouvre la fenêtre, recharge le front à chaque sauvegarde
```

Le premier `tauri dev` compile tout Tauri (environ 1 min 15 sur ce Mac). Les suivants sont rapides. `Ctrl+C` dans le terminal ferme l'app et le serveur Vite.

Autres commandes utiles :

| Commande (dans `app/`) | Effet |
|---|---|
| `npm run build` | vérifie les types et construit le front dans `app/dist` |
| `cargo test --manifest-path src-tauri/Cargo.toml` | tests Rust (il faut avoir fait `npm run build` une fois : Tauri embarque `dist/` à la compilation) |
| `npm run tauri build -- --debug --bundles app` | produit `src-tauri/target/debug/bundle/macos/BrickStreet.app` |
| `npm run tauri build` | build de production, tous les formats de la plateforme |

## Ce qui a été vérifié sur ce Mac

Machine : macOS (Darwin 25.5), Apple Silicon, Rust 1.100.0, Node 25.2.1, npm 11.6.2. Cinq agents compilaient en parallèle sur la même machine, donc les durées sont plutôt pessimistes.

| Étape | Résultat | Durée |
|---|---|---|
| `npm install` | OK, 0 vulnérabilité | 7,6 s |
| `npm run build` (tsc + Vite) | OK, JS 221 Ko (69 Ko gzip) | 2,3 s |
| `cargo build` (debug, à froid, Tauri 2.11) | OK | 56 s |
| `cargo build` après passage à Tauri 2.13 | OK | 1 min 17 |
| `cargo test` | 2 tests OK | 2 s (déjà compilé) |
| `cargo clippy --all-targets` | 0 avertissement | 44 s |
| `cargo fmt --check` | OK | — |
| `npm run tauri build -- --debug --bundles app` | OK, `BrickStreet.app` de 38,5 Mo (debug, non optimisé) | 50 s |
| Lancement du `.app` construit | fenêtre OK, panneau Santé rempli : 0.0.1, Tauri 2.13.1, macos, aarch64, télémétrie « aucune » | — |
| `npm run tauri dev` | compile et ouvre la fenêtre | 1 min 16 (1re compilation) |

Le lancement du `.app` prouve que l'appel IPC passe malgré la CSP stricte. En `tauri dev`, l'app démarre sans erreur dans le terminal, mais l'écran n'a pas été capturé : à vérifier à l'œil au premier `tauri dev`.

### Deux pièges rencontrés

1. **Versions Tauri désaccordées.** Le CLI refuse de construire si le crate `tauri` et le paquet npm `@tauri-apps/api` n'ont pas la même version mineure. Ici, npm installait `@tauri-apps/api` 2.13 et Cargo restait sur `tauri` 2.11.
2. **Cause : la version minimale de Rust.** Avec `rust-version = "1.85"`, Cargo choisit seulement des crates compatibles avec Rust 1.85, et Tauri 2.13 exige 1.92. L'app déclare donc `rust-version = "1.92"`. Le workspace racine garde sa propre valeur : l'app n'en fait pas partie pendant le spike.

Règle à retenir : quand on met à jour Tauri, mettre à jour **ensemble** les paquets npm `@tauri-apps/*` et les crates `tauri*` (`npm update` puis `cargo update`).

## La CI (`.github/workflows/app.yml`)

- Se lance sur `pull_request` (seulement si `app/` ou le workflow change) et à la main (`workflow_dispatch`).
- Trois machines : `macos-latest`, `windows-latest`, `ubuntu-22.04`. Sur Ubuntu, installe WebKitGTK 4.1 et les autres prérequis Tauri v2.
- Construit avec `tauri-apps/tauri-action@v1` **sans publier de release** (ni `tagName` ni `releaseId`) et **sans signature**.
- Chaque paquet produit (`.dmg`, `.msi`, `.exe` NSIS, `.deb`, `.rpm`, `.AppImage`…) est attaché au run comme artefact téléchargeable (`uploadWorkflowArtifacts`).
- Permissions minimales : `contents: read`. Actions épinglées par version majeure.

## Ce qui reste à faire

1. **Windows et Linux** : regarder le premier run de la CI, puis installer les artefacts sur une vraie machine de chaque système (WebView2 sous Windows, WebKitGTK sous Linux).
2. **Sidecar `llama-server`** (PRD §6) : ajouter le binaire par plateforme dans `src-tauri/binaries/` (nommé avec le triplet cible, ex. `llama-server-aarch64-apple-darwin`), le déclarer dans `bundle.externalBin`, le lancer depuis le Rust avec `tauri_plugin_shell::ShellExt::sidecar`, et l'écouter uniquement sur `127.0.0.1`. Aucune permission `shell` côté fenêtre.
3. **Signature** : v0.x non signée (signature ad hoc sur macOS) avec un guide d'installation. Notarisation Apple et signature Windows plus tard (PRD §7).
4. **Mac universel** : la CI produit aujourd'hui un `.dmg` Apple Silicon seulement. Ajouter la cible `x86_64-apple-darwin` (ou `universal-apple-darwin`) si on veut couvrir les Mac Intel.
5. **Relier les crates** : faire dépendre `brickstreet-app` de `crates/core` et `crates/store`, et décider si l'app rejoint le workspace racine après le spike (un seul `Cargo.lock`).
6. **Plugin updater** : pas encore ajouté. Il sera désactivé par défaut (PRD §7).
7. **Langues** : l'interface est en français en dur. Brancher l'i18n anglais/français.
8. **Design** : passe Taste Skill sur la palette et les composants. Remplacer l'icône provisoire.
