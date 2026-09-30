# 🧱 BrickVest - LEGO Secondary Market Intelligence & ML Valuation

> **Plateforme d'analyse financière et de valorisation prédictive de sets LEGO post-retrait (EOL) sur le marché secondaire.**

---

## 🏛️ Architecture & Organisation des Pages

```text
BrickStreet/
├── brickvest/                     # Package applicatif principal
│   ├── __init__.py                # Métadonnées & version du package
│   ├── config.py                  # Tokens UI, palette fintech LEGO, styles CSS & Material Icons
│   ├── core/                      # Couche Domaine & Entités métier
│   │   ├── __init__.py
│   │   └── models.py              # LegoSet, SetStatus, ROICategory, PredictionResult
│   ├── data/                      # Ingestion, connecteur direct & résolveur universel
│   │   ├── __init__.py
│   │   ├── live_client.py         # Client d'interrogation en direct (sans clé API)
│   │   ├── market_macro.py        # Agrégateur macro-économique du marché LEGO
│   │   ├── mock_sets.py           # Catalogue étendu de référence (40+ sets)
│   │   └── repository.py          # DataRepository avec cache Streamlit (@st.cache_data)
│   ├── ml/                        # Moteur Machine Learning & Explicabilité
│   │   ├── __init__.py
│   │   ├── features.py            # Extraction & feature engineering
│   │   ├── model.py               # Inférence prédictive & calibrage des probabilités
│   │   └── explainability.py      # Moteur d'attribution additive locale (SHAP)
│   ├── visualization/             # Moteur de rendu graphique Plotly (Thème clair)
│   │   ├── __init__.py
│   │   ├── history_chart.py       # Trajectoire temporelle, bande 10-90% & volumes
│   │   ├── gauge_chart.py         # Jauge d'estimation ROI post-retrait
│   │   └── shap_chart.py          # Graphique Waterfall des contributions SHAP
│   └── ui/                        # Composants d'interface Streamlit & Pages dédiées
│       ├── __init__.py
│       ├── components.py          # Header, Cartes métriques, Specs, Facteurs clés
│       ├── sidebar.py             # Menu de navigation latérale SaaS épuré
│       └── pages/                 # Pages dédiées pleine largeur
│           ├── home.py            # 🏠 Page Accueil : Hero Search Bar & Indicateurs Macro
│           ├── analysis.py        # 🎯 Page Fiche d'un Set : Métriques, Historique & ML SHAP
│           ├── screener.py        # 📊 Page Market Screener : Exploration & filtres
│           └── portfolio.py       # 💼 Page Portefeuille : Gestion des positions d'investissement
├── tests/                         # Suite de tests automatisés (Pytest)
│   ├── test_repository.py         # Intégrité des données, connecteur direct & résolveur
│   └── test_ml.py                 # Bornes de prédiction & additivité stricte SHAP
├── app.py                         # Point d'entrée Streamlit avec routeur dynamique
├── pyproject.toml                 # Standard packaging Python & config Pytest
├── requirements.txt               # Dépendances applicatives
└── README.md                      # Documentation technique complète
```

---

## 🧭 Fonctionnalités & Pages

1. **🏠 Accueil & Marché Global** :
   - **Hero Search Bar** : Recherche immédiate par numéro ou nom (ex: `10305`, `75192`, `42115`, `Rivendell`...) avec suggestions populaires cliquables.
   - **Indicateurs Macro de Rentabilité** :
     - Rendement moyen post-retrait (`+34.8%`).
     - Taux de sets profitables (`88.5%`).
     - Plus-value médiane nette constatée (`+78.50 €`).
     - Top gamme la plus rentable (`Star Wars UCS`).
   - **Graphique Temporel Macro** : Évolution de l'Indice Global BrickVest (% moyen gagné vs MSRP dans le temps) avec bande de dispersion et benchmark.
   - **Palmarès des Thèmes** : Classement comparatif des rendements moyens par franchise.
   - **Sélection EOL Imminent** : Détection des sets bientôt retirés du catalogue.

2. **🎯 Fiche d'un Set (Analyse & ML)** :
   - Fiche technique officielle (Nom, Thème, Pièces, Minifigs, MSRP).
   - 4 cartes métriques alignées à hauteur uniforme.
   - Graphique de cours temporel interactif Plotly avec intervalle 10-90% et volumes.
   - Jauge prédictive ROI post-EOL et probabilités par scénario.
   - Waterfall SHAP décomposant la décision de valorisation du modèle.

3. **📊 Market Screener** :
   - Exploration complète du catalogue en plein écran.
   - Filtrage par statut commercial, thème et potentiel ROI.
   - Matrice interactive avec barres de progression et tri dynamique.

4. **💼 Mon Portefeuille** :
   - Simulateur de collection et suivi d'investissement (quantités, prix d'achat réels).
   - Calcul de la valorisation actuelle, de la plus-value latente et de la projection post-EOL à 24 mois.
   - Donut Chart Plotly de répartition par franchise.

---

## 🚀 Démarrage Rapide

```bash
# 1. Activer l'environnement virtuel
source .venv/bin/activate

# 2. Lancer la suite de tests
pytest

# 3. Démarrer l'application
streamlit run app.py
```
