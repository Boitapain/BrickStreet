# L'application

## Lancer l'app

Prérequis : Rust stable (1.92 ou plus) et Node 22 ou plus.

```sh
cd app
npm install          # une seule fois
npm run tauri dev
```

L'app lit **la même base chiffrée** que la commande `brickstreet` : même dossier de données, même clé dans le trousseau. Ce que la collecte quotidienne ramène apparaît donc directement dans l'app.

## Les écrans

| Écran | À quoi il sert |
|---|---|
| **Sets** | Chercher un set dans le catalogue local (par numéro ou par nom), voir les sets suivis. |
| **Fiche set** | Prix public LEGO par région, dates de sortie et de retrait (en rouge à moins de 6 mois), derniers prix BrickLink et Brick Owl, historique des prix vendus, dernières ventes. Bouton « Suivre » pour ajouter le set à la collecte. |
| **Santé des données** | Résultat de la dernière collecte par source, jours manquants par set suivi, requêtes des dernières 24 heures. |
| **Journal réseau** | Chaque requête envoyée par BrickStreet, clés masquées. |

Chaque chiffre affiche sa source et sa date. Quand une donnée manque, l'écran dit pourquoi et quoi faire, sans inventer de valeur.

Pas de photo de set pour l'instant : chaque image chargée depuis Internet serait une requête hors du journal réseau. Elles viendront plus tard, téléchargées par le cœur Rust et inscrites au journal.

## Le style

Quatre couleurs seulement, celles de la boîte de briques : blanc, bleu, rouge, jaune. Pas de noir. Le rouge est réservé aux boutons d'action. Les titres utilisent la police Fredoka (licence OFL), intégrée à l'app : aucune police n'est chargée depuis Internet.

## Travailler le design sans Tauri

```sh
cd app
npm run dev
```

Puis ouvre http://localhost:1420 dans un navigateur. Hors de Tauri, l'app affiche des **données d'exemple inventées**, signalées par un bandeau jaune en bas à droite. Ce mode n'existe qu'en développement : il n'est jamais inclus dans l'app compilée.
