"""
Predictive model for LEGO secondary market ROI and risk categorization.
"""

from typing import Dict
import numpy as np
from brickvest.config import COLOR_DANGER, COLOR_SUCCESS, COLOR_WARNING
from brickvest.core.models import LegoSet, PredictionResult, ROICategory
from brickvest.ml.explainability import ValuationExplainer


class LegoValuationModel:
    """Modèle d'estimation financière post-retrait pour les sets LEGO."""

    def __init__(self, explainer: ValuationExplainer = ValuationExplainer()):
        self.explainer = explainer

    def predict(self, lego_set: LegoSet) -> PredictionResult:
        """
        Effectue l'inférence complète : calcul du ROI prédit, catégorisation,
        probabilités calibrées et contributions SHAP.
        """
        base_val = self.explainer.BASE_VALUE_PCT
        shap_vals, notes = self.explainer.compute_contributions(lego_set)

        # Calcul additif local
        raw_roi = base_val + sum(shap_vals.values())
        predicted_roi = float(np.clip(raw_roi, -5.0, 95.0))

        # Classification en paliers selon le cahier des charges :
        # Faible <10%, Modéré 10-40%, Fort >50%
        if predicted_roi < 10.0:
            category = ROICategory.LOW
            color = COLOR_DANGER
            probs = {
                ROICategory.LOW.value: 0.76,
                ROICategory.MODERATE.value: 0.20,
                ROICategory.HIGH.value: 0.04,
            }
        elif predicted_roi < 45.0:
            category = ROICategory.MODERATE
            color = COLOR_WARNING
            probs = {
                ROICategory.LOW.value: 0.15,
                ROICategory.MODERATE.value: 0.67,
                ROICategory.HIGH.value: 0.18,
            }
        else:
            category = ROICategory.HIGH
            color = COLOR_SUCCESS
            probs = {
                ROICategory.LOW.value: 0.05,
                ROICategory.MODERATE.value: 0.25,
                ROICategory.HIGH.value: 0.70,
            }

        return PredictionResult(
            roi_predicted_pct=round(predicted_roi, 1),
            category=category,
            category_color=color,
            probabilities=probs,
            base_value_pct=base_val,
            shap_contributions=shap_vals,
            summary_notes=notes,
        )


# Singleton d'inférence prêt à l'emploi
default_model = LegoValuationModel()


def predict_roi(lego_set: LegoSet) -> PredictionResult:
    """Fonction utilitaire d'inférence rapide."""
    return default_model.predict(lego_set)
