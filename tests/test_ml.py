"""
Unit tests for ML inference and explainability.
"""

from brickvest.data.repository import LegoDataRepository
from brickvest.ml.model import LegoValuationModel
from brickvest.core.models import ROICategory


def test_ml_prediction_bounds():
    repo = LegoDataRepository()
    model = LegoValuationModel()
    
    for s in repo.get_all_sets():
        pred = model.predict(s)
        assert -5.0 <= pred.roi_predicted_pct <= 95.0
        assert pred.category in [ROICategory.LOW, ROICategory.MODERATE, ROICategory.HIGH]
        assert len(pred.shap_contributions) > 0
        assert sum(pred.probabilities.values()) == 1.0


def test_shap_waterfall_coherence():
    repo = LegoDataRepository()
    model = LegoValuationModel()
    s = repo.get_set_by_id("10305")
    assert s is not None
    pred = model.predict(s)
    
    # Vérification de l'additivité SHAP
    computed_total = pred.base_value_pct + sum(pred.shap_contributions.values())
    assert abs(computed_total - pred.roi_predicted_pct) < 1.0
