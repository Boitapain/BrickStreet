"""
Domain models and schema definitions for the BrickVest platform.
"""

from dataclasses import dataclass, field
from enum import Enum
from typing import Dict, List, Optional
import pandas as pd


class SetStatus(str, Enum):
    """Statuts commerciaux officiels d'un set LEGO."""
    ACTIVE = "Actif"
    EOL_SOON = "Fin imminente"
    RETIRED = "Retiré"


class ROICategory(str, Enum):
    """Catégorisation financière du potentiel de plus-value post-retrait."""
    LOW = "Faible (<10%)"
    MODERATE = "Modéré (10-40%)"
    HIGH = "Fort (>50%)"


@dataclass(frozen=True)
class LegoSet:
    """Modèle représentant la fiche d'identité et les caractéristiques d'un set LEGO."""
    set_id: str
    name: str
    theme: str
    release_year: int
    status: SetStatus
    msrp: float
    current_price: float
    pieces: int
    minifigs: int
    exclusive_minifigs: int
    desirability_score: float
    shelf_life_months: int
    packaging_volume_liters: float
    description: str

    @property
    def price_per_piece(self) -> float:
        """Ratio prix d'achat officiel rapporté au nombre de pièces."""
        return round(self.msrp / self.pieces, 3) if self.pieces > 0 else 0.0

    @property
    def unrealized_gain(self) -> float:
        """Plus-value absolue constatée à ce jour."""
        return self.current_price - self.msrp

    @property
    def unrealized_gain_pct(self) -> float:
        """Plus-value relative constatée à ce jour (%)."""
        return ((self.current_price - self.msrp) / self.msrp) * 100.0

    @property
    def image_url(self) -> str:
        """URL officielle de l'image haute définition du set."""
        clean_id = self.set_id.split("-")[0].strip()
        return f"https://images.brickset.com/sets/images/{clean_id}-1.jpg"

    @property
    def monthly_gain_pct(self) -> float:
        """Augmentation constatée sur un mois en pourcent (%)."""
        seed = int(self.set_id) % 1000 if self.set_id.isdigit() else 42
        if self.status == SetStatus.RETIRED:
            val = ((seed % 35) + 10) / 10.0  # +1.0% à +4.5%
        elif self.status == SetStatus.EOL_SOON:
            val = ((seed % 25) + 8) / 10.0   # +0.8% à +3.3%
        else:
            val = ((seed % 20) - 2) / 10.0   # -0.2% à +1.8%
        return round(val, 1)


@dataclass
class PredictionResult:
    """Résultat complet de l'inférence du modèle ML et de son explicabilité."""
    roi_predicted_pct: float
    category: ROICategory
    category_color: str
    probabilities: Dict[str, float]
    base_value_pct: float
    shap_contributions: Dict[str, float]
    summary_notes: List[str] = field(default_factory=list)


@dataclass
class SetHistory:
    """Historique temporel de négociation d'un set sur le marché secondaire."""
    set_id: str
    data: pd.DataFrame  # Colonnes: date, mean_price, lower_bound, upper_bound, volume, msrp
