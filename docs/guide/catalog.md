# Le catalogue des sets

## C'est quoi ?

Le catalogue est la liste de tous les sets LEGO connus : numéro, nom, année, thème et nombre de pièces. BrickStreet le garde **dans ta base locale chiffrée**. Toutes les autres fonctions s'appuient dessus : tu ne peux suivre un set (`watch add`) que s'il est dans le catalogue.

Il vient de **Rebrickable**, qui publie gratuitement son catalogue complet sous forme de fichiers CSV compressés (`sets.csv.gz` et `themes.csv.gz`), mis à jour chaque jour. Pas besoin de clé API ni de compte pour ça.

Ordre de grandeur (relevé le 20/12/2026) : environ 29 000 sets et 500 thèmes, pour moins de 1 Mo à télécharger.

## Attribution

Ces données appartiennent à Rebrickable. Partout où BrickStreet les affiche, il écrit :

> Catalog data from Rebrickable.com

Ne retire pas cette ligne si tu réutilises les données.

## Les commandes

### Télécharger ou mettre à jour le catalogue

```sh
brickstreet catalog sync
```

Ce que fait la commande :

1. Elle vérifie la date de la dernière synchronisation réussie. **Si elle date de moins de 24 heures, elle s'arrête** sans rien télécharger. Rebrickable demande de ne pas télécharger ses fichiers plus d'une fois par jour.
2. Elle demande à Rebrickable si le fichier des sets a changé depuis la dernière fois. S'il n'a pas changé, le serveur répond « 304 Not Modified » et rien n'est téléchargé.
3. Sinon, elle télécharge les deux fichiers, retrouve le nom complet de chaque thème (par exemple `Star Wars > Ultimate Collector Series`) et enregistre les sets dans la base en une seule fois.
4. Elle affiche le bilan : sets ajoutés, modifiés, inchangés, et les lignes illisibles ignorées.

Exemple de sortie au premier lancement (les chiffres changent avec le catalogue) :

```text
Catalog synced: 28953 sets (28953 new, 0 updated, 0 unchanged).
Catalog data from Rebrickable.com
```

Pour forcer un téléchargement complet malgré la limite d'une fois par jour (après une erreur, par exemple) :

```sh
brickstreet catalog sync --force
```

Utilise `--force` avec modération.

### Chercher un set

```sh
brickstreet search 75192
brickstreet search millennium falcon
brickstreet search falcon --limit 5
```

- **Par numéro** : `75192` et `75192-1` trouvent tous les deux le Faucon Millenium. Le `-1` est la variante (quelques sets ont été réédités sous le même numéro : `-2`, `-3`…). Un début de numéro marche aussi (`7519`).
- **Par nom** : tous les mots doivent apparaître dans le nom, peu importe les majuscules et l'ordre des mots. Pas besoin de guillemets.
- **Classement** : le numéro exact d'abord, puis les sets les plus récents.
- `--limit` fixe le nombre maximum de résultats (20 par défaut).

La recherche se fait uniquement dans ta base locale : **aucune requête ne part sur Internet**.

Si le catalogue est vide, la commande te le dit :

```text
No results — run `brickstreet catalog sync` first (the local catalog is empty).
```

### Parcourir par thème et suivre beaucoup de sets

```sh
brickstreet catalog themes
brickstreet catalog themes --sub
brickstreet watch many --theme "Icons > Botanical Collection"
brickstreet watch many --search botanical
brickstreet watch many --theme "Star Wars" --from 2018 --min-pieces 200
```

- `catalog themes` liste les grands thèmes ; `--sub` liste les sous-thèmes, au format `Grand thème > Sous-thème`. Certaines gammes connues ne sont que des sous-thèmes chez Rebrickable : les **Botanicals** (fleurs et plantes) sont rangés dans `Icons > Botanical Collection`.
- `watch many` montre combien de sets correspondent, avec quelques exemples, puis demande confirmation. `--theme` prend un grand thème ou un sous-thème ; `--search` cherche dans le nom **et** dans le thème.
- On peut suivre au plus 5 000 sets : au-delà, Brick Owl ne pourrait plus relever chaque set tous les jours.

Dans l'app, l'écran **Catalogue** fait la même chose ; la pastille **✿ Botanicals** et la tuile de l'accueil ouvrent directement la gamme.

## À quelle fréquence le mettre à jour ?

Rebrickable régénère ses fichiers chaque jour, mais les nouveaux sets n'arrivent que quelques fois par mois. Une synchronisation par jour au maximum suffit largement, et c'est déjà ce que la commande impose. Tu peux la lancer à la main de temps en temps ou la laisser à la tâche quotidienne.

## Ce qui est enregistré

- Les sets, dans la table `sets` de ta base chiffrée.
- Chaque synchronisation, dans `collection_runs` (source `rebrickable`, état `ok` ou `failed`, nombre de requêtes). C'est grâce à ça que la commande sait si elle a déjà tourné aujourd'hui, et qu'elle réessaie si la fois précédente a échoué.
- Chaque requête envoyée, dans le journal réseau (`network_log`) : adresse, statut, motif « catalog sync ». Rien d'autre ne part : pas de clé, pas de donnée personnelle.

## En cas de problème

- **`unexpected HTTP status 403`** (ou 503) : le serveur de Rebrickable refuse le téléchargement. BrickStreet ne cherche pas à contourner ce refus. Réessaie plus tard ; si ça dure, signale-le dans une issue GitHub.
- **Erreur réseau** : vérifie ta connexion, puis relance. Une synchronisation ratée ne bloque pas la suivante.
- **Lignes ignorées** : quelques lignes du fichier peuvent avoir un numéro de set inhabituel. Elles sont comptées et ignorées, le reste du catalogue est enregistré normalement.
