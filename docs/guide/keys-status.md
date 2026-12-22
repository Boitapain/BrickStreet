# Clés d'API et état des données

Ce guide explique comment donner vos clés d'API à BrickStreet (`brickstreet keys`)
et comment vérifier que vos données sont à jour (`brickstreet status`).

## Pourquoi des clés ?

BrickStreet n'a pas de serveur : c'est **votre** ordinateur qui interroge directement
Brickset, BrickLink, Brick Owl et Rebrickable, avec **vos** clés. Chaque site vous en
donne une gratuitement. Sans clé, la source correspondante est simplement ignorée.

Les clés sont rangées dans le **trousseau du système** (Trousseau d'accès sur macOS,
Gestionnaire d'identification sur Windows, Secret Service sur Linux), jamais dans un
fichier en clair. BrickStreet ne les affiche jamais, même partiellement.

## Où obtenir chaque clé

| Source | Nom à utiliser | Où la trouver |
|---|---|---|
| Brickset | `brickset_api_key` | Connectez-vous sur brickset.com, puis demandez une clé sur la page <https://brickset.com/tools/webservices/requestkey>. Elle arrive par e-mail. |
| Brick Owl | `brickowl_api_key` | Connectez-vous sur brickowl.com, ouvrez les réglages de votre compte, rubrique **API Keys**, et créez une clé. N'importe quel compte peut en avoir une. |
| Rebrickable | `rebrickable_api_key` | Connectez-vous sur rebrickable.com, ouvrez votre profil, puis **Settings > API**, et cliquez sur « Generate new API key ». |
| BrickLink | `bricklink_consumer_key`, `bricklink_consumer_secret`, `bricklink_token`, `bricklink_token_secret` | Voir la section BrickLink ci-dessous. |

Deux autres entrées existent, `rebrickable_user_token` et `brickset_user_hash`. Elles
serviront uniquement à importer votre collection depuis ces sites : vous pouvez les
ignorer pour l'instant.

### BrickLink (4 valeurs)

L'API de BrickLink est pensée pour les vendeurs : il faut en principe un compte vendeur
(boutique ouverte) pour y accéder.

1. Connectez-vous sur bricklink.com, puis ouvrez la page d'enregistrement des
   applications : <https://www.bricklink.com/v2/api/register_consumer.page>.
2. Acceptez les conditions et enregistrez un « consumer ». Vous obtenez une
   **Consumer Key** et une **Consumer Secret**.
3. Créez ensuite un **Access Token**. BrickLink demande une adresse IP : saisissez
   **`0.0.0.0`**. Cela autorise le jeton depuis n'importe quelle adresse, ce qui évite
   qu'il cesse de fonctionner quand votre box change d'adresse IP. Vous obtenez un
   **Token Value** et un **Token Secret**.
4. Enregistrez les quatre valeurs (voir ci-dessous) : la Consumer Key dans
   `bricklink_consumer_key`, la Consumer Secret dans `bricklink_consumer_secret`, le
   Token Value dans `bricklink_token` et le Token Secret dans `bricklink_token_secret`.

## Les commandes

### Enregistrer une clé

```sh
brickstreet keys set brickset_api_key
```

BrickStreet affiche `Brickset API key (input hidden):`. Collez votre clé puis appuyez
sur Entrée. **Rien ne s'affiche pendant la saisie, c'est normal** : la clé est masquée,
comme un mot de passe. Les espaces ou retours à la ligne collés par erreur autour de la
clé sont retirés. Une saisie vide est refusée.

Message attendu :

```text
Saved Brickset API key in the system keychain.
```

Votre système peut vous demander d'autoriser BrickStreet à utiliser le trousseau :
acceptez.

Faites de même pour chaque clé :

```sh
brickstreet keys set brickowl_api_key
brickstreet keys set rebrickable_api_key
brickstreet keys set bricklink_consumer_key
brickstreet keys set bricklink_consumer_secret
brickstreet keys set bricklink_token
brickstreet keys set bricklink_token_secret
```

Pour remplacer une clé, relancez simplement `keys set` avec le même nom.

> **Ne tapez jamais la clé directement dans la commande** (du genre
> `brickstreet keys set brickset_api_key MA_CLE`) : elle resterait dans l'historique de
> votre terminal. BrickStreet ne l'accepte d'ailleurs pas.

Pour les scripts uniquement : si l'entrée standard n'est pas un terminal, BrickStreet lit
la clé sur la première ligne reçue, par exemple
`printf '%s\n' "$BRICKSET_KEY" | brickstreet keys set brickset_api_key`.

### Voir quelles clés sont configurées

```sh
brickstreet keys list
```

```text
NAME                        LABEL                       SOURCE       STATUS
rebrickable_api_key         Rebrickable API key         Rebrickable  configured
brickset_api_key            Brickset API key            Brickset     configured
bricklink_token             BrickLink token             BrickLink    missing
...

5/9 keys configured in the system keychain.
```

`configured` veut dire « une valeur est enregistrée », `missing` « rien n'est enregistré ».
La valeur elle-même n'est jamais affichée. BrickStreet ne vérifie pas ici que la clé est
valide : une clé mal copiée se verra lors de la prochaine collecte, dans `status`.

### Supprimer une clé

```sh
brickstreet keys remove brickset_api_key
```

Si la clé n'était pas enregistrée, BrickStreet le dit simplement, sans erreur.

Le nom peut s'écrire avec des tirets ou des majuscules (`Brickset-API-Key` marche aussi).
Un nom inconnu affiche la liste des noms valides.

### Le mot de passe que macOS demande

Toutes les clés, et la clé qui chiffre ta base, sont rangées dans **un seul élément** du trousseau macOS, nommé `brickstreet` / `vault`. Quand un programme BrickStreet le lit pour la première fois, macOS demande le **mot de passe de ta session Mac** : réponds **« Toujours autoriser »**, et il ne redemandera plus pour ce programme.

macOS redemande une fois, et une seule, quand le programme change :

- après une mise à jour de la commande (`cargo install --path crates/cli`) ;
- pour l'app, après chaque recompilation en mode développement (`npm run tauri dev`).

Après une mise à jour de la commande, lance une fois `brickstreet keys list` devant ton écran et réponds « Toujours autoriser » : sinon la collecte automatique de 09:00 resterait bloquée sur la question.

Les versions avant décembre 2026 rangeaient chaque clé dans un élément séparé, d'où une question par clé. La première commande lancée avec la nouvelle version les regroupe dans `vault` et supprime les anciens éléments ; macOS peut poser la question une dernière fois par ancien élément pendant ce déménagement.

## `brickstreet status` : l'état de vos données

```sh
brickstreet status
```

Exemple :

```text
Data folder: /Users/vous/Library/Application Support/io.github.brickstreet.BrickStreet
Keys:        5/9 configured in the system keychain (details: brickstreet keys list)
Catalog:     23140 sets

Watchlist (2 sets)
  10294-1    Titanic                          3 snapshots     0 sales  last snapshot 2026-12-19, 1 of 3 days missing
  75192-1    Millennium Falcon               58 snapshots   214 sales  last snapshot 2026-12-19, 2 of 30 days missing

Last collection runs
  BrickLink    ok       finished 2026-12-20T08:05:00Z, 40 calls
  Brickset     skipped  finished 2026-12-20T08:00:00Z, 0 calls
               no Brickset API key

Network, last 24 hours
  api.bricklink.com                 40 requests
```

Ce que chaque partie veut dire :

- **Data folder** : le dossier où se trouve la base chiffrée `brickstreet.db`.
- **Keys** : combien de clés sont enregistrées sur les 9 possibles.
- **Catalog** : nombre de sets LEGO dans le catalogue local (rempli par
  `brickstreet catalog sync`).
- **Watchlist** : pour chaque set suivi,
  - `snapshots` : nombre d'instantanés de prix enregistrés (un par jour, source, état
    neuf/occasion et type vendu/en vente) ;
  - `sales` : nombre de ventes individuelles datées (BrickLink fournit les 6 derniers mois) ;
  - `last snapshot` : le jour décrit par l'instantané le plus récent ;
  - `X of Y days missing` : sur les 30 derniers jours (aujourd'hui compris, et jamais
    avant le jour où vous avez ajouté le set), combien de jours n'ont **aucun**
    instantané. Ce sont les « trous » que l'étape de rattrapage du collecteur essaie de
    combler, par exemple après des jours où l'ordinateur était éteint. Avant la collecte
    du jour, aujourd'hui compte comme manquant : c'est normal.
- **Last collection runs** : la dernière collecte de chaque source, avec son résultat
  (`ok`, `partial` si une partie a échoué ou si le quota du jour était épuisé, `skipped`
  si elle n'a pas été lancée, `failed`, ou `running` si elle est en cours ou a été
  interrompue), l'heure de fin (en UTC) et le nombre d'appels d'API utilisés. Une ligne
  d'explication suit quand la source en a donné une.
- **Network, last 24 hours** : le nombre de requêtes envoyées à chaque site pendant les
  24 dernières heures. BrickStreet ne contacte que les sites dont vous avez donné la clé.

Pour un script ou un tableur, la même information existe en JSON :

```sh
brickstreet status --json
```

Le JSON contient, pour chaque clé, seulement `"configured": true` ou `false`, jamais sa
valeur.
