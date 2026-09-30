"""
Feature extraction and engineering for LEGO secondary market valuation.
"""

from typing import Dict, Any
from brickvest.core.models import LegoSet


def extract_features(lego_set: LegoSet) -> Dict[str, Any]:
    """Extrait et prépare les features pour le modèle prédictif."""
    return {
        "theme": lego_set.theme,
        "msrp": lego_set.msrp,
        "pieces": lego_set.pieces,
        "minifigs": lego_set.minifigs,
        "exclusive_minifigs": lego_set.exclusive_minifigs,
        "price_per_piece": lego_set.price_per_piece,
        "shelf_life_months": lego_set.shelf_life_months,
        "desirability_score": lego_set.desirability_score,
        "packaging_volume_liters": lego_set.packaging_volume_liters,
        "is_ucs_or_icons": lego_set.theme in ["Star Wars UCS", "Icons"],
        "has_exclusive_figs": lego_set.exclusive_minifigs > 0,
    }
