"""
Local explainability module computing SHAP-like additive contributions.
"""

from typing import Dict, List, Tuple
from brickvest.core.models import LegoSet


class ValuationExplainer:
    """Moteur d'explicabilité locale des décisions du modèle prédictif."""

    BASE_VALUE_PCT: float = 22.0  # Espérance de gain médiane post-retrait sur le marché global

    @classmethod
    def compute_contributions(cls, lego_set: LegoSet) -> Tuple[Dict[str, float], List[str]]:
        """
        Calcule les contributions additives (valeurs de Shapley locales) de chaque feature
        ainsi que les justifications d'affaires pour les investisseurs.
        """
        shap_vals: Dict[str, float] = {}
        notes: List[str] = []

        # 1. Thème et Franchise
        theme = lego_set.theme
        if theme in ["Star Wars UCS", "Icons"]:
            shap_vals["Notoriété & Fidélité du Thème"] = +14.5
            notes.append(f"Forte prime historique constatée sur la gamme premium **{theme}**.")
        elif theme == "Ideas":
            shap_vals["Notoriété & Fidélité du Thème"] = +11.0
            notes.append("Les sets **LEGO Ideas** bénéficient d'un culte collectionneur très prononcé.")
        elif theme in ["Harry Potter", "Marvel"]:
            shap_vals["Notoriété & Fidélité du Thème"] = +5.5
            notes.append(f"Licence forte ({theme}), mais sujette à de régulières rééditions par LEGO.")
        else:
            shap_vals["Notoriété & Fidélité du Thème"] = -9.0
            notes.append(f"Gamme grand public ({theme}) avec faible rétention de cote à l'EOL.")

        # 2. Minifigurines Exclusives
        excl = lego_set.exclusive_minifigs
        if excl >= 10:
            shap_vals["Minifigurines Exclusives"] = +18.0
            notes.append(f"Présence exceptionnelle de **{excl} minifigurines exclusives** (catalyseur majeur).")
        elif excl >= 3:
            shap_vals["Minifigurines Exclusives"] = +7.5
            notes.append(f"**{excl} figurines exclusives** offrant une valeur plancher intrinsèque.")
        elif excl > 0:
            shap_vals["Minifigurines Exclusives"] = +2.0
        else:
            shap_vals["Minifigurines Exclusives"] = -7.0
            notes.append("Absence de minifigurines : la valeur repose à 100% sur le modèle d'exposition.")

        # 3. Barrière du Ticket d'entrée MSRP
        msrp = lego_set.msrp
        if msrp >= 700:
            shap_vals["Ticket d'entrée MSRP (>700€)"] = -8.5
            notes.append("Ticket d'entrée très lourd (>700€) : pool d'acheteurs secondaires plus restreint.")
        elif msrp >= 400:
            shap_vals["Ticket d'entrée MSRP (400-700€)"] = -3.0
        elif msrp <= 120:
            shap_vals["Ticket d'entrée accessible (<120€)"] = +6.0
            notes.append("Prix d'achat initial accessible (<120€), liquidité maximale à la revente.")
        else:
            shap_vals["Ticket d'entrée MSRP (Modéré)"] = +1.5

        # 4. Ratio Prix / Pièce (Price-per-piece PPP)
        ppp = lego_set.price_per_piece
        if ppp < 0.08:
            shap_vals["Rentabilité Pièces (PPP attractif)"] = +5.5
            notes.append(f"Ratio prix/pièce avantageux ({ppp:.2f} €/pc) plébiscité par les AFOLs.")
        elif ppp > 0.12:
            shap_vals["Rentabilité Pièces (PPP défavorable)"] = -4.0
            notes.append(f"Ratio prix/pièce élevé ({ppp:.2f} €/pc) limitant l'intérêt des bulkers.")
        else:
            shap_vals["Rentabilité Pièces (Standard)"] = +0.5

        # 5. Durée de vie catalogue (Shelf Life)
        shelf_life = lego_set.shelf_life_months
        if shelf_life <= 24:
            shap_vals["Durée catalogue courte (<2 ans)"] = +10.0
            notes.append(f"Commercialisation courte ({shelf_life} mois) : offre secondaire contenue.")
        elif shelf_life >= 60:
            shap_vals["Longévité catalogue étendue (>5 ans)"] = -9.5
            notes.append(f"Sur-exposition catalogue ({shelf_life} mois) : saturation potentielle des stocks.")
        else:
            shap_vals["Durée catalogue nominale"] = +1.0

        # 6. Sentiment de désirabilité communautaire
        score_diff = lego_set.desirability_score - 8.0
        shap_vals["Désirabilité & Sentiment AFOL"] = round(score_diff * 4.5, 1)

        return shap_vals, notes
