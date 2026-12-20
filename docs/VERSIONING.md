# Versioning et releases

BrickStreet suit le **[Semantic Versioning](https://semver.org/lang/fr/)** (`MAJEUR.MINEUR.CORRECTIF`) et les **[Conventional Commits](https://www.conventionalcommits.org/fr/)**. Les releases sont produites automatiquement par **[release-please](https://github.com/googleapis/release-please)** (Apache-2.0) : on ne modifie jamais une version à la main.

## 1. Une seule version pour tout le produit

La source de vérité est [`.release-please-manifest.json`](../.release-please-manifest.json). release-please recopie la version dans :

| Fichier | Champ |
|---|---|
| `version.txt` | tout le fichier |
| `Cargo.toml` (racine) | `workspace.package.version`, hérité par toutes les crates (`version.workspace = true`) |
| `app/src-tauri/Cargo.toml` | `package.version`. Tauri lit la version d'ici, car `tauri.conf.json` n'en déclare pas |
| `app/package.json` | `version` |
| `Cargo.lock`, `app/src-tauri/Cargo.lock` | mis à jour par le job `sync-lockfiles` |

La version apparaît dans l'app (panneau « Santé de l'app ») et dans `brickstreet --version`. Elle sert aussi de tag : `v0.2.0`.

## 2. Comment la version augmente

Tant qu'on est en **0.x**, l'API et les données peuvent encore changer. On ne passe en **1.0.0** qu'au moment où la v1 du PRD est terminée et stable.

| Type de commit | Exemple | En 0.x | À partir de 1.0 |
|---|---|---|---|
| `feat:` | `feat: alertes de prix cible` | 0.**1**.0 → 0.**2**.0 | mineure |
| `fix:` | `fix: arrondi des montants en GBP` | 0.2.**0** → 0.2.**1** | correctif |
| `perf:` | `perf: import CSV en streaming` | correctif | correctif |
| Rupture : `feat!:` ou une ligne `BREAKING CHANGE:` dans le message | `feat!: nouveau format d'export CSV` | mineure | **majeure** |
| `docs:` `refactor:` `build:` `test:` `ci:` `chore:` `style:` | `docs: guide d'installation` | aucune release à elle seule | — |

Pour forcer une version précise (par exemple le passage en 1.0.0), ajoute en bas du message de commit : `Release-As: 1.0.0`.

### Écrire un bon message de commit

```
<type>(<portée facultative>): <résumé à l'impératif, en minuscules>

<corps facultatif : le pourquoi>
```

Exemples :
- `feat(advisor): refuse les réponses sans source`
- `fix(sources): respecter le quota Brickset après minuit UTC`
- `feat(store)!: renommer la table lots en positions`

## 3. Le cycle de travail

```
branche ──► pull request ──► fusion « squash » dans main ──► PR de release automatique ──► fusion ──► tag + release + installeurs
```

1. **Tu travailles sur une branche** (`feat/alertes`, `fix/quota-brickset`…), jamais directement sur `main`.
2. **Tu ouvres une pull request.** Son **titre** doit être un Conventional Commit : le workflow `pr-title` le vérifie. Avec la fusion en *squash*, ce titre devient le seul commit qui atterrit sur `main`.
3. **La CI tourne** (`ci.yml` sur les 3 OS, et `app.yml` si `app/` a changé).
4. **À chaque fusion dans `main`**, release-please ouvre ou met à jour une PR **`chore: release X.Y.Z`**. Elle contient le changement de version dans tous les fichiers et le nouveau bloc du `CHANGELOG.md`. Tant qu'elle n'est pas fusionnée, elle accumule les changements.
5. **Quand tu veux publier, tu fusionnes cette PR.** release-please crée le tag `vX.Y.Z` et la **GitHub Release** avec les notes. Le job `build` y attache le `.dmg` (macOS), le `.msi` et le `.exe` (Windows), l'`.AppImage`, le `.deb` et le `.rpm` (Linux).

Les installeurs ne sont **pas encore signés** (PRD §7) : macOS et Windows affichent un avertissement à l'installation.

## 4. Ce qui a sa propre version

Ces éléments évoluent indépendamment de la version de l'app, et chacun a ses règles :

| Élément | Où | Règle |
|---|---|---|
| **Schéma de la base locale** | `crates/store/src/migrations/NNNN_*.sql` + `PRAGMA user_version` | On n'édite **jamais** une migration déjà publiée : on en ajoute une nouvelle. Toute migration qui casse la compatibilité = commit `feat!:`. |
| **Modèle d'IA** | Épinglé par dépôt, commit et sha256 (voir `scripts/spike-llm.sh`, puis la configuration de l'app) | Changer de modèle = `feat(advisor):`, avec les résultats de la suite de questions pièges dans la PR. |
| **`llama-server`** | Build `llama.cpp` épinglé | Montée de version = `build:`, testée par la suite de questions pièges. |
| **Format d'export CSV** | Colonne ou ligne d'en-tête `format_version` | Changement incompatible = `feat!:`. |

## 5. Réglages GitHub à faire une fois (par toi)

1. **Settings → Actions → General** : coche *Allow GitHub Actions to create and approve pull requests*. Sans ça, release-please ne peut pas ouvrir sa PR.
2. **Settings → General → Pull Requests** : n'autorise que *Allow squash merging*, avec *Default commit message* = *Pull request title*.
3. **Settings → Rules → Rulesets** sur `main` : exige une pull request et les checks `CI` et `pr-title`.
4. *(Facultatif)* Avec le jeton GitHub par défaut, la CI ne se déclenche pas sur la PR de release. Pour qu'elle tourne aussi là, crée un *fine-grained personal access token* limité à ce dépôt (Contents et Pull requests en écriture), et enregistre-le comme secret `RELEASE_PLEASE_TOKEN`. Tu le crées et tu le saisis toi-même : Claude n'y touche pas.

## 6. Fichiers concernés

- [`release-please-config.json`](../release-please-config.json) : règles (sections du changelog en français, fichiers à mettre à jour, comportement en 0.x)
- [`.release-please-manifest.json`](../.release-please-manifest.json) : version actuelle
- [`.github/workflows/release.yml`](../.github/workflows/release.yml) : PR de release, mise à jour des lockfiles, installeurs
- [`.github/workflows/pr-title.yml`](../.github/workflows/pr-title.yml) : contrôle du titre des PR
- `CHANGELOG.md` : créé et tenu à jour par release-please, à ne pas éditer à la main
