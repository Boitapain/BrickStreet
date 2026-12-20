# BrickStreet — Fiche produit (PRD v0.1)

> Statut : brouillon validé en atelier PO, 2026-12-20. Remplace le prototype Python/Streamlit.
> Les points marqués **[À VÉRIFIER]** doivent être confirmés pendant la phase 0 (spikes) avant d'écrire le code qui en dépend.

---

## 1. Vision

**BrickStreet est une app de bureau gratuite, open source et 100 % locale qui aide les collectionneurs et revendeurs de sets LEGO® à décider quand acheter et quand vendre, à partir de données de marché réelles et sourcées, avec un conseiller IA local qui ne donne que des signaux et n'invente jamais un chiffre.**

Critère de réussite à 6 mois : *je l'ouvre avant chaque achat ou revente, et les signaux du conseiller s'avèrent justes.*

### Utilisateurs
| Persona | Besoin principal |
|---|---|
| **Collectionneur** | Ne pas surpayer, savoir ce que vaut sa collection, ne pas rater un set qui part en retraite. |
| **Revendeur / investisseur** | Timing d'achat (remises, retraite imminente) et de revente (momentum, liquidité), suivi du prix de revient réel par lot. |

### Questions auxquelles l'app répond, par priorité
1. **« J'achète ce set maintenant ? »**
2. **« Quand je revends ? »**
3. **« Quels sets vont bientôt être retirés ? »**
4. **« Combien vaut ma collection ? »**

### Principes non négociables
1. **Aucune donnée utilisateur ne quitte la machine.** Pas de compte, pas de télémétrie, pas de serveur BrickStreet. Les seules requêtes sortantes vont vers les APIs que l'utilisateur a configurées (avec ses propres clés), vers le téléchargement du modèle IA, et vers la vérification de mise à jour si elle est activée.
2. **Chaque chiffre affiché a une source, une date et une taille d'échantillon.** Prix vendu ≠ prix demandé : on l'affiche toujours.
3. **L'IA n'invente aucun chiffre** (garantie technique, voir §6).
4. **Signaux, pas ordres.** Jamais « achète » ou « vends » : des signaux argumentés et un niveau de confiance.
5. **Uniquement des logiciels open source.** Code sous licence MIT OR Apache-2.0, modèles IA sous licence Apache-2.0 ou MIT.
6. **Données légales uniquement.** Zéro scraping. On respecte les conditions de chaque API.

---

## 2. Ce qu'on a appris des concurrents

| Produit | Points forts | Ce qui est payant / reproché |
|---|---|---|
| BrickEconomy | Valeur neuf/occasion, croissance, prévisions de retraite avec probabilité | Prévisions et scores de confiance en Premium. Valeurs jugées gonflées (prix demandés plutôt que vendus), prévisions trop optimistes **[sources tierces]** |
| BrickPicker | Retraite, alertes, « Max Profit AI » | 99 $/an pour l'historique complet, les alertes de prix et l'IA (5 requêtes/jour en gratuit) |
| Brickfact | Gratuit, sans compte, watchlist avec prix cible | Prix pas toujours à jour, devises limitées |
| Value8, BrickLens | Prix vendus + confiance, imports | Alertes et ROI payants (BrickLens 44,99 $/an), compte obligatoire |

**Aucun concurrent ne publie la précision de ses prévisions.**

### Nos 3 différenciateurs
1. **Transparence totale** : source, date, prix vendu ou demandé, nombre de ventes, pour chaque chiffre. Un écran « Santé des données ».
2. **Privé et gratuit sans restriction** : alertes, historique et watchlists illimités, base locale chiffrée.
3. **Un conseiller qui ne peut pas inventer** : il cite uniquement des faits calculés par l'app.

---

## 3. Périmètre v1 (MVP)

### Écrans
| # | Écran | Questions | Contenu clé |
|---|---|---|---|
| 1 | **Fiche set** | Q1, Q2 | Carte **Signal d'achat** (fourchette de prix vendus neuf/occasion, écart vs prix public régional, statut de retraite + source + confiance), historique de prix, liquidité, signaux détaillés |
| 2 | **Watchlist + alertes** | Q1, Q2 | Prix cible haut/bas, notification locale, alerte « retraite estimée < N mois » |
| 3 | **Bientôt retirés** | Q3 | Liste triée par date estimée, avec la source de chaque date (Brickset `exitDate`, fin de dispo régionale, ou estimation BrickStreet) |
| 4 | **Portefeuille** | Q4, Q2 | Lots d'achat (date, prix, frais, état), plus-value latente et réalisée, signal « conserver / à surveiller pour vente » par position |
| 5 | **Conseiller** | toutes | Panneau latéral contextuel (connaît le set ou la position ouverte), réponses avec citations cliquables |
| 6 | **Accueil** | — | Alertes déclenchées, positions qui bougent, retraites imminentes dans la watchlist et la collection |
| 7 | **Santé des données + Journal réseau** | confiance | Fraîcheur et trous par source, liste de toutes les requêtes sortantes |
| 8 | **Réglages** | — | Clés API (stockées dans le trousseau du système), modèle IA, devise, planification de la collecte, mises à jour (opt-in) |

### Imports de collection
- Saisie manuelle
- CSV (format documenté, avec un modèle téléchargeable)
- Brickset (sets possédés et voulus via `getSets` avec `owned` / `wanted`)
- Rebrickable (via `user_token`)
- BrickLink : fichier XML de wanted list ou d'inventaire **[À VÉRIFIER : format exact]**

### Hors v1 (plus tard)
- Screener complet du marché (v1.1)
- Modèle de prédiction de prix (v2, sous conditions, voir §5)
- Scan de code-barres, multi-profils, export fiscal

---

## 4. Données

### Sources
| Source | Rôle | Accès | Contraintes |
|---|---|---|---|
| **Rebrickable (CSV)** | Catalogue hors ligne : sets, thèmes, pièces, minifigs | Téléchargement libre | Une fois par jour au maximum, attribution obligatoire. Conditions d'utilisation **[À VÉRIFIER, page bloquée par Cloudflare]**, en particulier une clause signalée sur l'entraînement d'IA |
| **Rebrickable (API v3)** | Import de collection uniquement | Clé de l'utilisateur + `user_token` | Environ 1 requête/s, API annoncée « gravement surchargée » : usage minimal |
| **Brickset (API v3)** | Prix public US/UK/CA/DE, `launchDate` / `exitDate`, `dateFirstAvailable` / `dateLastAvailable`, nombre de propriétaires (signal de demande), import de collection | Clé gratuite de l'utilisateur | **100 appels `getSets`/jour**, quotas non augmentables : synchronisation incrémentale `updatedSince`, `pageSize` 500, cache agressif |
| **BrickLink (Price Guide API)** | **Source principale des prix de marché** : ventes des 6 derniers mois avec `date_ordered`, annonces en cours, neuf et occasion, par pays, région et devise | Clé de l'utilisateur, OAuth 1.0, jeton lié à une IP (ou 0.0.0.0) | **[À VÉRIFIER]** accès réservé aux vendeurs ? Environ 5 000 appels/jour. Licence personnelle. Données affichées vieilles de 6 h au maximum. Durée de conservation locale autorisée ? |
| **Brick Owl (API)** | Seconde source de prix, et repli pour ceux qui n'ont pas accès à BrickLink : `price_history`, `availability` | Clé pour tout compte | En GBP, rafraîchi toutes les 24 h, 8 000 appels/jour, lien vers Brick Owl obligatoire. Profondeur de l'historique **[À VÉRIFIER]** |
| **BCE (+ Frankfurter en secours)** | Conversion de devises | Sans clé | Taux quotidiens, « à titre informatif » |
| ~~eBay~~ | **Exclu** | — | Les conditions interdisent de modéliser des prix, d'entraîner du ML et d'envoyer les données à une IA |
| ~~BrickEconomy~~ | **Exclu en v1** | — | Ce sont des estimations propriétaires, pas des ventes réelles, et l'accès est payant |
| ~~Scraping~~ | **Interdit** | — | — |

### Démarrage « à froid », en réalité tiède
- **Jour 1** : les 6 mois de ventes BrickLink (avec la date de chaque vente) donnent tout de suite un historique court pour chaque set suivi.
- **Ensuite** : un **instantané quotidien** pour chaque set de la watchlist, de la collection et du tableau « Bientôt retirés », stocké localement. L'historique s'allonge tout seul au fil des jours.
- **Le `.csv` rempli à la main devient inutile** : c'est la base locale qui joue ce rôle. L'export CSV reste disponible à tout moment.

### Collecte quotidienne (sans Claude, sans PC allumé en permanence)
- Une commande `brickstreet collect` partage le même cœur Rust que l'app.
- Elle est planifiée par le système lui-même : **launchd** (macOS), **Planificateur de tâches** (Windows), **timer systemd utilisateur** avec `Persistent=true` (Linux).
- **Écran verrouillé** : la collecte tourne. **Machine en veille ou éteinte** : rien ne tourne. Au réveil ou au prochain lancement, une **étape de rattrapage** comble les jours manqués (dans la limite de 6 mois de BrickLink).
- Les quotas sont gérés par un budget d'appels quotidien par source, réparti par priorité : collection, puis watchlist, puis retraites.
- Les alertes de prix sont évaluées par le collecteur, qui envoie la notification locale.

### Dates de retrait
LEGO ne les publie pas officiellement. Chaque date affichée porte une étiquette :
- **Brickset** : `exitDate` ou fin de disponibilité régionale
- **Estimation BrickStreet** : âge du set comparé à la durée de vie typique des sets du thème (calculée à partir des `exitDate` historiques), plus les changements de disponibilité. Affichée comme « estimée, non officielle » avec un niveau de confiance.

---

## 5. Prédiction : la décision

**Question posée : garder l'IA de prédiction ? Quel prix prédire ?**

### v1 : pas de prix prédit sur un seul chiffre. Un moteur de signaux transparent.
Chaque signal a une valeur, un seuil, une source et une date, et peut être testé unitairement :

| Signal | Calcul | Sert à |
|---|---|---|
| Écart au prix public | prix vendu neuf médian / prix public régional | Q1 |
| Proximité de retraite | date Brickset ou estimation + confiance | Q1, Q3 |
| Momentum | tendance des prix vendus sur 30 et 90 jours (régression robuste) | Q1, Q2 |
| Liquidité | nombre de ventes sur 6 mois, lots en vente | Q2 (peut-on revendre ?) |
| Pression vendeurs | annonces en cours comparées aux ventes | Q2 |
| Demande | `ownedBy` / `wantedBy` Brickset | Q1 |
| Recul depuis le pic | position par rapport au maximum observé | Q2 |

**Synthèse par set** : `À SURVEILLER (achat)` / `NEUTRE` / `À SURVEILLER (vente)` / `DONNÉES INSUFFISANTES`, avec une confiance (faible, moyenne, forte) qui dépend de la taille de l'échantillon et de la fraîcheur des données.

**Pourquoi** : sans historique long, un modèle de ML serait un générateur de chiffres faussement précis. C'est exactement ce qu'on reproche aux concurrents.

### v2 : un modèle de prédiction, seulement s'il le mérite
- **Cible** : **prix neuf scellé effectivement vendu** (BrickLink, `guide_type=sold`, `new_or_used=N`) à **+12 mois**, exprimé en **quantiles** (P10, P50, P90), jamais sur un seul chiffre. L'occasion est seulement affichée, pas prédite. C'est le prix qui compte pour les revendeurs et les investisseurs.
- **Condition de sortie** : un écran de backtest public dans l'app. Le modèle n'est activé que s'il **bat une référence naïve** (« croissance médiane du thème ») sur les données historiques.
- **Données** : 6 mois ou plus d'instantanés accumulés.
- **Technique** : gradient boosting en quantiles, entraîné localement. La bibliothèque Rust sera choisie dans un ADR au moment de la v2.
- **Bloquant légal** : vérifier que les conditions BrickLink, Brick Owl et Rebrickable autorisent l'apprentissage local sur leurs données. **[À VÉRIFIER]**

---

## 6. Le conseiller IA local

### Runtime
- **`llama-server` (llama.cpp, MIT) livré avec l'app comme « sidecar » Tauri** : binaires précompilés, Metal sur macOS arm64, Vulkan et CPU sur Windows et Linux. Il expose une API compatible OpenAI avec appels d'outils (`--jinja`) et n'écoute que sur 127.0.0.1.
- **Option** : utiliser un **Ollama** déjà installé (même API, un seul client à écrire).
- **Rejetés pour la v1** : `mistral.rs` (pas de Vulkan, compilation GPU propre à chaque OS), `candle` (trop bas niveau), `llama-cpp-2` (bindings minimaux sans versionnage fiable). Trop durs pour démarrer en Rust.
- **Mac Intel** : pas de binaire précompilé. On le compile en CI en version CPU seule, ou on ne prend pas en charge l'IA sur Mac Intel en v1 **[à décider après le spike]**.

### Modèles (licence Apache-2.0, à benchmarker pendant le spike)
| Machine | Modèle par défaut | Taille Q4 |
|---|---|---|
| 8 Go de RAM | **Qwen3.5-4B** (désactiver le mode « thinking ») ou Qwen3-4B-Instruct-2507 | environ 2,7 Go |
| 16 Go de RAM ou plus | **Granite-4.1-8B** ou Ministral-3-8B | environ 5 Go **[À VÉRIFIER]** |

Le modèle est téléchargé **au premier lancement, avec l'accord explicite de l'utilisateur** (depuis Hugging Face). Le choix est épinglé dans l'app à un fichier précis (avec son hash), et le dépôt garde une suite de tests de non-régression.

### Garantie « zéro chiffre inventé »
1. **Les données passent uniquement par des outils** : `get_set`, `get_signals`, `get_price_history`, `get_position`, `list_retiring`, `search_sets`. Chaque résultat porte une source et une date.
2. **Le LLM n'écrit aucun chiffre.** Il écrit des marqueurs comme `{{fact:price_new_sold_p50:75192}}`, que Rust remplace par les valeurs de la base. Un marqueur inconnu fait rejeter la réponse.
3. **Sortie contrainte par un schéma JSON** : `{signal: enum, confidence: enum, reasons: [{fact_ids, text}]}`. Les champs de texte libre sont vérifiés par une règle « aucun chiffre ».
4. **Contrôle final** : tout nombre restant dans la réponse est comparé aux résultats d'outils. S'il y a un écart, l'app régénère une fois, puis se rabat sur une réponse modèle (« Je n'ai pas cette donnée »).
5. **Signaux uniquement** : vocabulaire imposé (« à surveiller », « neutre »…), mention « ceci n'est pas un conseil financier », tests anti-« achète / vends ».
6. **Paramètres** : température basse, version du modèle épinglée, suite de questions pièges exécutée en CI.

---

## 7. Architecture technique

```
brickstreet/
├── Cargo.toml                 # workspace
├── crates/
│   ├── core/        # Domaine : Set, Lot, Snapshot, Signal. Calcul des signaux (pur, sans I/O, très testé)
│   ├── store/       # SQLite + SQLCipher, migrations, requêtes
│   ├── sources/     # Clients Rebrickable CSV/API, Brickset, BrickLink (OAuth1), Brick Owl, BCE + budget d'appels
│   ├── collector/   # Orchestration de la collecte quotidienne, rattrapage, alertes
│   ├── advisor/     # Client LLM (API OpenAI), outils, marqueurs, validateur
│   └── cli/         # binaire `brickstreet` : collect, import, export, doctor
└── app/                       # Tauri 2
    ├── src-tauri/   # Commandes Tauri, sidecar llama-server, plugins
    └── ui/          # Front TypeScript (React + Vite), graphiques uPlot ou ECharts
```

| Sujet | Choix |
|---|---|
| App | **Tauri 2** (macOS, Windows, Linux) |
| Front | TypeScript + React + Vite. Design avec **Taste Skill** (`npx skills add Leonxlnx/taste-skill`, MIT, Node 22 ou plus) |
| Base | **SQLite chiffrée** : `rusqlite` avec `bundled-sqlcipher-vendored-openssl` |
| Secrets | Clé de la base et clés API dans le **trousseau du système** (crate `keyring`). Repli : phrase de passe + Argon2 (Linux sans Secret Service) |
| Notifications, autostart | Plugins Tauri `notification`, `autostart` |
| Planification | launchd, Planificateur de tâches ou systemd, qui appellent `brickstreet collect` |
| CI/CD | GitHub Actions + `tauri-apps/tauri-action@v1` : `.dmg`, `.msi`/`.exe` (NSIS), `.AppImage`/`.deb`/`.rpm` publiés sur **GitHub Releases** |
| Signature | v0.x : non signée (signature ad hoc sur macOS) + guide d'installation. Notarisation Apple (99 $/an) une fois qu'il y aura des utilisateurs. Windows : à étudier (Azure Artifact Signing) |
| Mises à jour | Plugin updater Tauri, **désactivé par défaut**. Clé de signature sauvegardée hors du repo : si elle est perdue, plus aucune mise à jour possible |
| Licence | **MIT OR Apache-2.0** (double licence, la norme en Rust) |

---

## 8. Identité et ton

- **Nom** : **BrickStreet** (« la rue », clin d'œil à Wall Street, en restant ludique).
- **Direction visuelle** : **ludique, inspirée des briques** (couleurs primaires franches, formes arrondies, motif de tenons, micro-animations « clic »), mais avec **une identité propre** :
  - pas de logo LEGO, pas de typographie LEGO, pas de silhouette de minifig ;
  - pied de page : *« LEGO® est une marque du groupe LEGO, qui ne parraine ni n'approuve ce projet. »*
- **Images de sets** : liens directs vers les CDN Brickset ou Rebrickable, avec attribution. Pas de téléchargement en masse **[À VÉRIFIER : conditions d'utilisation]**.
- **Langue** : interface en anglais et en français dès la v1 (marché international), données en devise au choix.

---

## 9. Feuille de route

Hypothèse : niveau Rust de départ = 0, investissement à temps plein ou presque. Chaque phase se termine par une démo.

| Phase | Durée indicative | Contenu | Fin de phase |
|---|---|---|---|
| **0. Spikes + apprentissage** | 2 sem. | Rust Book chap. 1–10 + Rustlings. Spikes : accès BrickLink (compte acheteur ?) et lecture des conditions, champs réels Brickset, CSV Rebrickable, `price_history` Brick Owl, build SQLCipher sur les 3 OS en CI, `llama-server` sidecar + appels d'outils avec Qwen3.5-4B | Matrice des sources validée, CI verte sur les 3 OS |
| **1. Fondations** | 3–4 sem. | Workspace, `core`, `store` + migrations, import du catalogue Rebrickable, client Brickset, squelette Tauri, Fiche set v0 | On cherche un set et on voit sa fiche avec prix public et dates |
| **2. Marché + collecte** | 3–4 sem. | Clients BrickLink et Brick Owl, budget d'appels, `brickstreet collect` + planification + rattrapage, Santé des données, Journal réseau | Historique qui s'accumule tout seul |
| **3. Signaux + portefeuille** | 3–4 sem. | Moteur de signaux, carte Signal d'achat, Watchlist + alertes, Bientôt retirés, Portefeuille + imports | Les 4 questions ont une réponse |
| **4. Conseiller** | 3 sem. | Sidecar, téléchargement du modèle, outils, marqueurs, validateur, suite de questions pièges | Conseiller qui cite et ne chiffre jamais seul |
| **5. Design + release** | 2 sem. | Passe de design avec Taste Skill, version anglaise et française, README d'installation, `v0.1.0` sur GitHub Releases | Première release publique |
| **v2** | après 6 mois de données | Modèle de prédiction en quantiles + écran de backtest, screener | Activé seulement s'il bat la référence naïve |

---

## 10. Risques

| Risque | Impact | Parade |
|---|---|---|
| **API BrickLink réservée aux vendeurs** | Fort : pas de prix pour les collectionneurs sans boutique | Brick Owl en repli (ouvert à tous) ; saisie manuelle de prix observés ; spike en phase 0 |
| **Conditions BrickLink : conservation et usage local** | Fort : historique et apprentissage compromis | Lire les conditions complètes, écrire à BrickLink si nécessaire ; licence personnelle = chaque utilisateur avec sa clé |
| Quota Brickset de 100/jour | Moyen | Synchronisation incrémentale, `pageSize` 500, priorisation |
| Rebrickable surchargé, conditions non lues | Moyen | CSV seulement, API pour l'import ; lire les conditions dans un navigateur |
| Petit LLM peu fiable en appels d'outils | Moyen | Validateur strict + repli sur réponse modèle ; benchmark de 2–3 modèles |
| SQLCipher sous Windows en CI | Moyen | Spike en phase 0 ; repli possible sur le plugin Stronghold |
| App non signée (avertissements à l'installation) | Faible à moyen | Guide d'installation ; notarisation dès la v1.0 |
| Courbe d'apprentissage Rust | Moyen | Cœur pur et testable d'abord ; Rust côté I/O limité ; revues de code pédagogiques |

---

## 11. Décisions encore ouvertes
1. Sort du prototype Python : tag `python-draft` puis suppression de `main`, ou dossier `legacy/` ?
2. IA sur Mac Intel : version CPU seule, ou pas prise en charge en v1 ?
3. As-tu (ou ouvrirais-tu) un compte vendeur BrickLink pour le spike ?

---

## Sources consultées
- BrickLink API : [api_wiki](https://static.bricklink.com/alpha/default/api_wiki.html), [Store API](https://www.bricklink.com/v2/api/welcome.page), [BricklinkSharp](https://github.com/cleargreen/BricklinkSharp)
- Brick Owl : [API docs](https://www.brickowl.com/api_docs)
- Brickset : [API v3](https://brickset.com/article/52664/api-version-3-documentation), [web services](https://brickset.com/article/52666/brickset-web-services), [exit dates](https://brickset.com/browse/sets/byexitdate/)
- Rebrickable : [API](https://rebrickable.com/api/) (lue le 2026-12-20), [issue studstash #192](https://github.com/PhilippMundhenk/studstash/issues/192)
- eBay : [API License Agreement](https://developer.ebay.com/develop/get-started/api-license-agreement), [Buy API requirements](https://www.developer.ebay.com/api-docs/buy/buy-requirements.html), [limites](https://developer.ebay.com/develop/api/buy/api_call_limits)
- Devises : [BCE](https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html), [Frankfurter](https://frankfurter.dev/)
- Concurrents : [BrickPicker pricing](https://beta.brickpicker.com/pricing), [IntoBrick vs BrickEconomy](https://intobrick.com/articles/intobrick-vs-brickeconomy), [Brickfact EOL](https://brickfact.com/en-us/end-of-life), [Brickfact App Store](https://apps.apple.com/us/app/brickfact/id1601874116), [Value8](https://apps.apple.com/us/app/value-8/id6756984420), [BrickEconomy retiring soon](https://www.brickeconomy.com/sets/retiring-soon)
- LLM : [llama.cpp function calling](https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md), [llama.cpp server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md), [mistral.rs](https://github.com/EricLBuehler/mistral.rs), [Ollama OpenAI compat](https://docs.ollama.com/api/openai-compatibility), [Tauri sidecar](https://v2.tauri.app/develop/sidecar/), [Qwen3.5-4B](https://huggingface.co/Qwen/Qwen3.5-4B), [Granite-4.1-8B](https://huggingface.co/ibm-granite/granite-4.1-8b), [Ministral-3-8B](https://huggingface.co/mistralai/Ministral-3-8B-Instruct-2512)
- Infra : [rusqlite](https://docs.rs/crate/rusqlite/latest), [keyring](https://docs.rs/keyring/latest/keyring/), [Tauri updater](https://v2.tauri.app/plugin/updater/), [notifications](https://v2.tauri.app/plugin/notification/), [autostart](https://v2.tauri.app/plugin/autostart/), [signature macOS](https://v2.tauri.app/distribute/sign/macos/), [signature Windows](https://v2.tauri.app/distribute/sign/windows/), [tauri-action](https://github.com/tauri-apps/tauri-action), [systemd.timer](https://www.freedesktop.org/software/systemd/man/latest/systemd.timer.html)
- Design : [Taste Skill](https://github.com/Leonxlnx/taste-skill)
