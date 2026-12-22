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
| **Accueil** | Chercher un set dans le catalogue local (par numéro ou par nom), ouvrir un thème (dont les Botanicals), voir les sets suivis. |
| **Catalogue** | Parcourir tout le catalogue par thème, sous-thème, années et taille, et suivre une sélection entière en un clic. |
| **Fiche set** | Prix public LEGO par région, dates de sortie et de retrait (en rouge à moins de 6 mois), derniers prix BrickLink et Brick Owl, historique des prix vendus, dernières ventes. Bouton « Suivre » pour ajouter le set à la collecte. |
| **Santé des données** | Résultat de la dernière collecte par source, jours manquants par set suivi, requêtes des dernières 24 heures. |
| **Journal réseau** | Chaque requête envoyée par BrickStreet, clés masquées. |

Chaque chiffre affiche sa source et sa date. Quand une donnée manque, l'écran dit pourquoi et quoi faire, sans inventer de valeur.

### Les photos des sets

Chaque carte montre la photo du set. L'adresse de la photo vient du catalogue Rebrickable. La page ne la charge **pas** elle-même : elle demande `setimg://localhost/<numéro>` au cœur Rust de l'app. Celui-ci :

- télécharge la photo la première fois seulement, au plus 4 en même temps, et uniquement depuis `cdn.rebrickable.com` ou `images.brickset.com` ;
- inscrit chaque téléchargement au **Journal réseau**, avec le motif « set image » ;
- garde la photo dans le dossier de données, sous `images/<numéro>.img`. Les fois suivantes, la photo s'affiche sans connexion.

Ce dossier `images/` n'est pas chiffré : ce sont des photos publiques. Il peut quand même montrer quels sets tu as regardés. Tu peux le supprimer à tout moment, les photos seront téléchargées à nouveau.

Les photos ne s'affichent que dans l'app (`npm run tauri dev`). Dans l'aperçu de développement (`npm run dev`), des boîtes de couleur les remplacent.

## Le style

Un tableau de bord sobre en cartes blanches, avec quatre couleurs seulement : blanc, bleu, rouge, jaune. Pas de noir, le texte le plus foncé est un bleu nuit.

- **Bleu** : l'action (boutons, écran actif) et ce qui va bien.
- **Rouge** : les alertes (retrait proche, échec, prix en baisse).
- **Jaune** : ce qui mérite un coup d'œil (collecte partielle, set pas encore relevé).

Les cartes sont en verre dépoli, posées sur un fond de taches bleues, jaunes et rouges qui bougent doucement. À l'ouverture d'un écran, les cartes arrivent l'une après l'autre, les chiffres défilent jusqu'à leur valeur et les courbes se dessinent. Si ton système demande de réduire les animations, tout reste immobile.

Les chiffres clés sont grands et fins, leur contexte est écrit petit juste en dessous. La police est celle du système (San Francisco sur Mac, Segoe UI sous Windows) : aucune police n'est chargée depuis Internet.

## Travailler le design sans Tauri

```sh
cd app
npm run dev
```

Puis ouvre http://localhost:1420 dans un navigateur. Hors de Tauri, l'app affiche des **données d'exemple inventées**, signalées par un bandeau jaune en bas à droite. Ce mode n'existe qu'en développement : il n'est jamais inclus dans l'app compilée.
