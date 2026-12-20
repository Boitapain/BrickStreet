# Spike phase 0 : les sources de données (`crates/sources`)

> Date : 2026-12-20. Crate : `brickstreet-sources`.
> But du spike : écrire le premier vrai code des clients d'API, le tester **sans clé et sans toucher aux vrais serveurs** (sauf la BCE, publique), et lister précisément ce qu'il restera à vérifier avec de vraies clés.

## En bref

| Source | Ce que fait le code | État |
|---|---|---|
| Journal réseau | Chaque requête est signalée (hôte, méthode, chemin **masqué**, statut, motif) | Testé |
| Budget d'appels | Quota quotidien par source + priorités Collection > Watchlist > Retraites + cadence 1 req/s | Testé (logique pure) |
| BCE | Télécharge et lit le XML quotidien, convertit entre deux devises en passant par l'euro | Testé + **appel réel réussi** |
| Brickset | `login` et `getSets` (numéro de set, `updatedSince`, pages, possédés/voulus) | Testé contre un faux serveur |
| BrickLink | Signature OAuth 1.0a écrite à la main + guide de prix (ventes 6 mois / annonces) | Signature vérifiée sur 3 vecteurs publiés ; client testé contre un faux serveur |
| Brick Owl | `id_lookup`, `price_history`, `availability` | Paramètres testés ; **format des réponses inconnu** |
| Rebrickable | Lecture en flux de `sets.csv(.gz)` et `themes.csv(.gz)` ; jeton utilisateur + liste des sets | Testé (CSV maison, faux serveur) |

Résultat des tests : `54 passed; 0 failed; 1 ignored` (le test ignoré est l'appel réel à la BCE). `cargo clippy` : aucun avertissement.

## Comment c'est organisé

```
crates/sources/src/
├── lib.rs            # point d'entrée, règles communes
├── error.rs          # SourceError : un seul type d'erreur pour tout le crate
├── money.rs          # Money (centimes entiers + code devise), provisoire
├── network.rs        # NetworkObserver, journal réseau, masquage des secrets
├── http.rs           # HttpContext : TOUTES les requêtes passent par ici
├── budget.rs         # CallBudget : quotas et priorités
├── ecb.rs            # BCE
├── brickset.rs       # Brickset API v3
├── bricklink/        # BrickLink : mod.rs (client) + oauth.rs (signature) + tests.rs
├── brickowl.rs       # Brick Owl
└── rebrickable/      # catalog.rs (CSV) + api.rs (import de collection)
```

Idées importantes pour un débutant :

- **Aucun client n'envoie de requête lui-même.** Il *prépare* la requête puis la confie à `HttpContext::send`, qui l'envoie **et** la note dans le journal. Impossible d'oublier le journal.
- **Les secrets ne sortent jamais.** Clés et jetons partent dans des en-têtes (`Authorization`) ou dans le corps d'un formulaire POST, jamais dans l'URL quand on a le choix. Quand un secret est forcément dans l'URL (le `user_token` Rebrickable est dans le chemin), le journal le remplace par `REDACTED`. Les types `UserHash`, `UserToken` et `OAuthCredentials` affichent `REDACTED` quand on les imprime avec `{:?}`. Les erreurs `reqwest` sont nettoyées de leur URL (`without_url()`).
- **L'argent n'est jamais un `f64`.** `Money { minor_units: 15999, currency: USD }` = 159,99 $. Les prix texte (`"96.0440"` chez BrickLink) sont lus chiffre par chiffre et arrondis au centime (demi vers l'extérieur). Les conversions BCE se font aussi en entiers (`i128`).
- **Chaque client accepte une `base_url`**, ce qui permet aux tests de le brancher sur un faux serveur local (`wiremock`) au lieu du vrai site.
- TLS : `reqwest` avec **rustls** (pas d'OpenSSL système à installer). Le fournisseur crypto par défaut de rustls est `aws-lc-rs`, qui compile du C : à surveiller dans la CI Windows.

### `Money` est provisoire

Le type `Money` (et `CurrencyCode`) vit dans `sources` uniquement parce que `core` n'est pas encore prêt. **Il devra déménager dans `brickstreet-core`** ; `sources` l'importera alors depuis `core`.

## Détail par module

### Journal réseau (`network.rs`)

- Trait `NetworkObserver` avec une seule méthode `record(event)`.
- `NoopObserver` : ignore tout. `InMemoryObserver` : garde les événements dans une liste (pour les tests, et pour démarrer l'écran « Journal réseau »).
- Chaque `NetworkEvent` contient : date, hôte, méthode, chemin masqué, statut HTTP (ou rien si la requête a échoué avant la réponse), motif (`Login`, `CatalogSync`, `CollectionImport`, `PriceSnapshot`, `IdLookup`, `ExchangeRates`).
- Masquage : valeurs des paramètres `apiKey`, `key`, `userHash`, `user_token`, `token`, `password`, `oauth_*`… et tout segment de chemin égal à un secret fourni. Testé.

### Budget d'appels (`budget.rs`)

- Un `CallBudget` par « seau » de quota : `brickset_get_sets()` (100/jour), `bricklink()` (5 000/jour), `brickowl_price_history()` (8 000/jour), `brickowl_availability()` (2 000/jour), `brickowl_id_lookup()` (10 000/jour), `rebrickable()` (pas de plafond, 1 requête/s).
- Priorités : une priorité basse ne peut consommer qu'une part du quota du jour, pour ne jamais affamer les plus importantes. Par défaut : Collection 100 %, Watchlist 85 %, Retraites 60 %.
- `try_acquire(priorité, maintenant)` répond `Allowed`, `WaitFor(durée)`, `ReservedForHigherPriority` ou `ExhaustedForToday`.
- `plan(maintenant, demande)` répartit à l'avance le reste du jour entre les trois priorités.
- `mark_exhausted` : si le serveur dit « quota dépassé », on le croit.
- Le jour change à **minuit UTC** (documenté chez Brick Owl, supposé ailleurs).
- Sérialisable (serde) pour que le collecteur sauvegarde l'état entre deux lancements.

### BCE (`ecb.rs`)

- Lit `eurofxref-daily.xml` avec `quick-xml` (date + ~30 taux).
- `convert(montant, devise_cible)` : passe par l'euro, en entiers, arrondi au centime de la devise cible (0 décimale pour le yen).
- **Appel réel effectué une fois le 2026-12-20** (test `ecb_live`) : réponse HTTP 200 de `www.ecb.europa.eu`, plus de 10 devises, et par exemple **1 EUR = 1,0704 USD ; 0,83648 GBP ; 1,5453 CAD ; 172,87 JPY**. La ligne de date du fichier n'a pas été conservée dans la sortie ; le 20/12/2026 étant un dimanche, il s'agit du fichier du dernier jour ouvré (attendu : vendredi 2026-12-18).
- Commande : `cargo test -p brickstreet-sources -- --ignored ecb_live --nocapture`

### Brickset (`brickset.rs`)

- `login(utilisateur, mot de passe)` → `UserHash`.
- `get_sets(params, user_hash, motif)` → page de sets. Paramètres JSON avec les noms exacts de la doc : `setNumber`, `updatedSince` (`aaaa-mm-jj`), `pageSize` (plafonné à 500), `pageNumber`, `owned: 1`, `wanted: 1`.
- Envoi en **POST formulaire** (`apiKey`, `userHash`, `params`) : la clé n'est jamais dans une URL.
- Champs lus : numéro (`number` + `numberVariant` → `75192-1`), nom, année, thème, sous-thème, pièces, minifigs, images (`thumbnailURL`, `imageURL`), `launchDate`, `exitDate`, `availability`, `LEGOCom.{US,UK,CA,DE}.{retailPrice, dateFirstAvailable, dateLastAvailable}` (prix en USD, GBP, CAD, EUR), `collections.{ownedBy, wantedBy}`, et `collection.{owned, wanted, qtyOwned}` pour l'utilisateur.
- `{"status":"error","message":"API limit exceeded"}` devient `QuotaExceeded`.
- Refus local (sans requête) d'une demande `owned`/`wanted` sans `UserHash`.

### BrickLink (`bricklink/`)

- **Signature OAuth 1.0a HMAC-SHA1 écrite à la main** (`hmac`, `sha1`, `percent-encoding`, `base64`), vérifiée sur trois exemples publiés :
  1. OAuth Core 1.0, annexe A.5 (l'exemple `photos.example.net`, signature `tR3+Ty81lMeYAr/Fid0kMTYa/WM=`) ;
  2. RFC 5849 §3.4.1.1 (chaîne de base avec encodages difficiles) ;
  3. documentation Twitter « Creating a signature » (signature `hCtSmYh+iHYCEqBWrE7C7hYmtUk=`).
- Client `price_guide` : `GET /items/SET/{no}/price` avec `guide_type` (`sold`/`stock`), `new_or_used` (`N`/`U`), `currency_code`, `country_code` ou `region`. En-tête `Authorization: OAuth realm="", ...`.
- Réponse lue : `min_price`, `max_price`, `avg_price`, `qty_avg_price`, `unit_quantity`, `total_quantity`, et chaque ligne `price_detail` (`quantity`, `unit_price`, `shipping_available` pour les annonces ; `seller_country_code`, `buyer_country_code`, `date_ordered` pour les ventes).
- Le test vérifie aussi que la signature reçue par le faux serveur correspond bien à l'URL complète (paramètres de requête compris).

### Brick Owl (`brickowl.rs`)

- Clé envoyée en `Authorization: Bearer ...` (documenté).
- `lookup_set("75192-1")` → liste de BOID (`catalog/id_lookup`, `type=Set`, `id_type=set_number`).
- `price_history(boid)` et `availability(boid, pays, état)` : **renvoient le JSON brut**, car la doc ne décrit pas les champs de réponse. On écrira les structures typées après le premier vrai appel.
- HTTP 429 → `QuotaExceeded`. `boid_url()` fabrique le lien obligatoire vers Brick Owl.

### Rebrickable (`rebrickable/`)

- `read_sets` / `read_themes` : lisent ligne par ligne (sans tout charger en mémoire) un fichier CSV **ou** CSV gzip (détecté par les deux premiers octets). Colonnes lues par nom d'en-tête : de nouvelles colonnes ou un autre ordre ne cassent rien. Une ligne invalide donne une erreur pour cette ligne seulement.
- `user_token(utilisateur, mot de passe)` puis `user_sets(jeton, page, taille)` avec l'en-tête `Authorization: key ...`. Le jeton est masqué dans le journal.
- Le client ne se limite pas lui-même : le collecteur doit demander `CallBudget::rebrickable()` avant chaque appel.

## Ce qui n'a PAS pu être confirmé dans la documentation officielle

Toutes les réponses de test (« fixtures ») sont **construites d'après la doc, pas capturées** : c'est écrit en tête de chacune.

**Brickset**
- Format exact des dates (`launchDate`, `exitDate`, `dateFirstAvailable`…) : la doc dit seulement `DateTime`. Le code accepte tout ce qui commence par `AAAA-MM-JJ`.
- `retailPrice` : nombre JSON ou texte ? Le code accepte les deux.
- Envoi en POST formulaire : la doc dit « URL ou POST » sans préciser l'encodage. Faut-il toujours envoyer `userHash`, même vide ? Le code l'envoie vide.
- Quota : la doc ne donne aucun chiffre (les 100/jour viennent du PRD) et se contredit sur les appels comptés (seulement `getSets`, ou tous depuis la version 1.10).

**BrickLink**
- Enveloppe : la doc décrit `{meta: {code, message, description}, data}` mais son exemple met `code`/`message` au premier niveau. Le code accepte les deux.
- Prix : « nombre à virgule fixe » ; les exemples montrent du texte à 4 décimales. Le code accepte texte ou nombre.
- `unit_quantity` / `total_quantity` : descriptions mélangées dans la doc.
- `shipping_available` : texte dans le tableau, booléen dans l'exemple. Le code accepte les deux.
- Format de `date_ordered` : supposé RFC 3339 (`2026-11-02T14:05:31.000Z`).
- Faute `qunatity` dans les exemples : les deux orthographes sont acceptées.
- Code d'erreur en cas de quota dépassé (le code suppose 429) et quota de 5 000/jour (absent de la doc).
- Combiner `country_code` et `region` : comportement non documenté.

**Brick Owl**
- Aucun champ de réponse n'est documenté pour `id_lookup`, `price_history`, `availability`. `id_lookup` est lu comme `{"boids": [...]}` ou `[...]` (supposition). Format des erreurs (`{"error": ...}`) supposé.
- Signification exacte des codes d'état (`news`, `usedn`…) : interprétation de notre part.
- Profondeur de l'historique de prix : inconnue.

**Rebrickable**
- La page de doc de l'API (`/api/v3/docs/`) et la page `/api/` ont répondu **HTTP 402** à l'outil de lecture : rien n'a pu être relu. Le format de `users/_token/` (`{"user_token": ...}`) et de `users/{token}/sets/` (`count`, `next`, `results[].{list_id, quantity, set.{set_num, name, year, theme_id, num_parts}}`) vient du format habituel de Rebrickable, **non confirmé**.
- Colonnes de `sets.csv` (`set_num,name,year,theme_id,num_parts,img_url`) et `themes.csv` (`id,name,parent_id`) : non revérifiées sur un vrai fichier (on n'a rien téléchargé, comme demandé).

## Ce qu'il faudra vérifier avec de vraies clés

À faire par toi, plus tard, avec tes propres clés. Chaque vérification = **un seul appel** pour ne pas gaspiller de quota, puis comparer la réponse réelle aux fixtures et corriger le code si besoin. Il faudra écrire un petit test `#[ignore]` par source qui lit les clés dans des variables d'environnement (jamais dans le code), sur le modèle de `ecb_live`. Commande type :

```sh
BRICKSET_API_KEY=... cargo test -p brickstreet-sources -- --ignored brickset_live --nocapture
```

**Brickset** (clé gratuite à demander sur brickset.com)
1. `getSets` avec `{"setNumber":"75192-1"}` : vérifier le format des dates, le type de `retailPrice`, la présence de `LEGOCom`, `collections`, `availability`.
2. `login` puis `getSets` avec `{"owned":1,"pageSize":500}` : vérifier `collection.qtyOwned`.
3. Vérifier que le POST formulaire fonctionne (sinon passer en GET, mais alors la clé sera dans l'URL et devra être masquée).
4. `getKeyUsageStats` : quels appels comptent vraiment dans le quota ?

**BrickLink** (clés « consumer » + « token » depuis la page API de ton compte, jeton lié à ton IP ou à `0.0.0.0`)
1. Vérifier d'abord **qu'un compte acheteur peut créer des clés** (point bloquant du PRD).
2. `price_guide` sur `75192-1`, `sold`, `N`, `EUR` : vérifier l'enveloppe `meta`, le format des prix, de `date_ordered`, et le sens de `unit_quantity` / `total_quantity`.
3. Même chose en `stock` : `shipping_available`.
4. Provoquer une erreur (mauvais jeton) pour connaître le format exact des erreurs.

**Brick Owl** (clé disponible pour tout compte)
1. `id_lookup` sur `75192-1` : format réel de la réponse.
2. `price_history` sur le BOID obtenu : champs, devise, **profondeur de l'historique** → écrire les structures typées.
3. `availability` avec `country=FR` : champs.

**Rebrickable** (clé + identifiants du compte)
1. `users/_token/` puis `users/{token}/sets/` : confirmer les champs.
2. Télécharger **une fois** `sets.csv.gz` et `themes.csv.gz` depuis la page officielle des téléchargements et les passer dans `read_sets` / `read_themes`.

## Conditions d'utilisation : points encore ouverts

- **BrickLink** : l'API est-elle réservée aux vendeurs ? Combien de temps peut-on **conserver localement** les prix (l'historique quotidien en dépend) ? L'affichage « 6 h maximum » s'applique-t-il à des données stockées ? A-t-on le droit d'entraîner un modèle local (v2) ? À lire dans les conditions complètes de l'API, et si besoin écrire à BrickLink.
- **Brick Owl** : lien vers Brick Owl obligatoire à côté de chaque donnée (prévu : `boid_url`) ; User-Agent propre à l'outil (fait : `BrickStreet/<version> (+URL du dépôt)`) ; les marketplaces doivent demander une autorisation (BrickStreet n'en est pas une, mais à confirmer) ; **images sans licence** : ne pas afficher d'images Brick Owl ; RGPD pour les données personnelles. Durée de conservation des prix : non précisée.
- **Rebrickable** : conditions d'utilisation **toujours non lues** (pages bloquées pour les outils automatiques) ; à lire dans un navigateur, en particulier la clause signalée sur l'entraînement d'IA, l'attribution obligatoire et la fréquence de téléchargement des CSV (une fois par jour maximum).
- **Brickset** : quotas non augmentables ; conditions d'usage des images (liens directs vers le CDN, avec attribution, pas de téléchargement en masse) à confirmer.
- **BCE** : taux « à titre informatif » ; à afficher comme tels.
