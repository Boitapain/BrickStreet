# La collecte quotidienne

## C'est quoi ?

Pour juger si un prix est bon, BrickStreet a besoin d'un **historique** : le prix d'un set aujourd'hui, mais aussi il y a une semaine, un mois, six mois. Aucune API ne donne un historique complet. BrickStreet le construit donc lui-même : chaque jour, il relève les prix des sets que tu suis (`brickstreet watch add`) et les range dans ta base locale chiffrée.

La commande qui fait ce relevé :

```sh
brickstreet collect
```

## Ce qui est relevé

| Source | Ce qui est enregistré | Clé nécessaire |
|---|---|---|
| BCE (Banque centrale européenne) | les taux de change du jour | aucune |
| Brickset | le prix de vente LEGO officiel (US, UK, CA, DE), les dates de sortie et de retrait | `brickset_api_key` |
| BrickLink | prix vendus et en vente, neuf et occasion, plus chaque vente datée des 6 derniers mois | les 4 clés `bricklink_*` |
| Brick Owl | l'historique des prix vendus | `brickowl_api_key` |

Une source sans clé est **ignorée, pas en erreur** : la collecte continue avec les autres. `brickstreet collect` te dit quelle clé ajouter (voir [keys-status.md](keys-status.md)).

Les prix sont stockés tels que la source les donne, dans leur devise d'origine. Les taux BCE sont gardés jour par jour pour pouvoir convertir plus tard sans fausser l'historique.

## Les règles qui rendent la collecte sûre

- **Une fois par jour.** Si tu relances `collect` le même jour (jour UTC), BrickStreet ne refait aucun appel pour ce qui est déjà enregistré. Tu peux donc la lancer à la main sans risque.
- **Les quotas sont respectés.** Brickset autorise 100 appels par jour, BrickLink 5 000, Brick Owl a ses propres limites. BrickStreet compte ses appels et s'arrête avant la limite. Brickset est interrogé par lots : 100 sets suivis = 1 seul appel.
- **Pas de doublons.** BrickLink renvoie les ventes des 6 derniers mois à chaque fois. Une vente déjà connue n'est pas ajoutée une seconde fois.
- **Rattrapage.** Si ton Mac était éteint pendant trois jours, les ventes BrickLink de ces trois jours seront récupérées à la collecte suivante, puisqu'elles sont datées. Les relevés « prix du jour » de ces trois jours manqueront : BrickStreet n'invente jamais un chiffre pour boucher un trou.
- **Une source en panne n'arrête pas les autres.** L'erreur est notée, la suite continue.
- **Tout est tracé.** Chaque appel réseau est inscrit dans le journal (`brickstreet status`), clés masquées.

## Les commandes

### Voir ce qui serait fait, sans rien faire

```sh
brickstreet collect --dry-run
```

Aucun appel réseau, aucune écriture. Affiche le nombre de sets suivis et, par source, le nombre d'appels maximum ou la raison pour laquelle elle sera ignorée.

### Lancer une collecte

```sh
brickstreet collect
```

Exemple de résultat :

```text
Collection of 2026-12-20 (UTC) for 3 watched sets:
  ECB        ok         1 calls    31 rows saved
  Brickset   ok         1 calls     9 rows saved
  BrickLink  ok        12 calls    57 rows saved
  Brick Owl  skipped    0 calls     0 rows saved  (no API key (brickowl_api_key); ...)
```

Les états possibles : `ok`, `partial` (quota atteint, la suite viendra demain), `skipped` (pas de clé), `failed` (erreur réseau ou réponse illisible).

## La planification automatique

Pour que la collecte tourne **tous les jours sans y penser, même écran verrouillé**, BrickStreet inscrit une tâche dans le planificateur intégré à ton système :

| Système | Planificateur | Ce qui est écrit |
|---|---|---|
| macOS | launchd | `~/Library/LaunchAgents/io.github.brickstreet.collect.plist` |
| Linux | minuteur systemd de l'utilisateur (sans `sudo`) | `~/.config/systemd/user/brickstreet-collect.service` et `.timer` |
| Windows | Planificateur de tâches | la tâche `BrickStreet\Collect`, décrite par un fichier XML gardé dans le dossier `schedule/` de tes données |

```sh
brickstreet schedule install
```

La commande t'affiche exactement ce qu'elle va écrire et lancer, puis te demande confirmation. Options :

- `--at 07:30` : choisir l'heure (par défaut 09:00, heure locale) ;
- `--yes` : ne pas demander confirmation.

Bon à savoir :

- **Écran verrouillé** : la tâche tourne quand même, ta session reste ouverte.
- **Ordinateur en veille ou éteint à l'heure prévue** : la collecte est lancée dès que possible après (au réveil sur macOS, au démarrage suivant sous Linux grâce à `Persistent=true`, dès que possible sous Windows grâce à « StartWhenAvailable »). Les ventes BrickLink des jours manqués sont de toute façon rattrapées.
- **Session fermée** : pas de collecte, car la tâche a besoin de tes clés, rangées dans le trousseau de ta session.
- Au premier lancement, macOS peut te demander d'autoriser `brickstreet` à accéder au trousseau : choisis « Toujours autoriser ».
- Sous Windows, la tâche utilise le dossier de données par défaut. Si tu as défini `BRICKSTREET_DATA_DIR`, l'installation refuse et te l'explique.
- Journaux : dossier `logs/` de tes données (macOS et Linux). Sous Windows, le résultat de chaque collecte se lit dans l'écran « Santé des données » de l'app ou avec `brickstreet status`.

Vérifier l'état :

```sh
brickstreet schedule status
```

Retirer la tâche :

```sh
brickstreet schedule uninstall
```
