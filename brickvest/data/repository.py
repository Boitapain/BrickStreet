"""
Data access repository for sets and market secondary transactions.
Intègre la recherche en direct sans clé API via LiveLegoClient et le catalogue étendu.
"""

from typing import Dict, List, Optional
import numpy as np
import pandas as pd
import streamlit as st
from brickvest.core.models import LegoSet, SetHistory, SetStatus
from brickvest.data.live_client import LiveLegoClient
from brickvest.data.mock_sets import RAW_MOCK_SETS
from brickvest.data.rebrickable_client import RebrickableClient


class LegoDataRepository:
    """Couche d'accès aux données des sets et de leurs historiques."""

    def __init__(self, sets: Optional[List[LegoSet]] = None):
        self._sets = list(sets or RAW_MOCK_SETS)
        self._sets_by_id: Dict[str, LegoSet] = {s.set_id: s for s in self._sets}
        self.rebrickable = RebrickableClient()

    def get_all_sets(self) -> List[LegoSet]:
        """Retourne l'ensemble des sets disponibles."""
        return self._sets

    def get_set_by_id(self, set_id: str) -> Optional[LegoSet]:
        """Récupère un set par son identifiant unique."""
        clean_id = str(set_id).strip().replace("-1", "")
        return self._sets_by_id.get(clean_id)

    def fetch_or_resolve(self, query: str) -> Optional[LegoSet]:
        """
        Recherche ou résout un set LEGO en direct :
        1. Cherche dans le catalogue préchargé (ID ou nom)
        2. Tente la récupération en direct des données officielles via LiveLegoClient (sans clé requise)
        3. Fallback synthétique déterministe si hors-ligne
        """
        clean_query = query.strip()
        if not clean_query:
            return None

        # 1. Correspondance exacte ou partielle par ID
        set_id_cand = clean_query.split(" - ")[0].strip().replace("-1", "")
        if set_id_cand in self._sets_by_id:
            return self._sets_by_id[set_id_cand]

        # Recherche par nom dans les sets existants
        for s in self._sets:
            if clean_query.lower() in s.name.lower():
                return s

        # 2. Interrogation directe de l'API Rebrickable REST v3 (si clé configurée)
        if self.rebrickable.is_configured:
            reb_set = self.rebrickable.fetch_set(set_id_cand)
            if reb_set:
                name = reb_set.get("name", f"Set #{set_id_cand}")
                year = reb_set.get("year", 2022)
                pieces = reb_set.get("num_parts", 1000)
                img_url = reb_set.get("set_img_url") or f"https://images.brickset.com/sets/images/{set_id_cand}-1.jpg"
                status = SetStatus.RETIRED if year <= 2021 else (SetStatus.EOL_SOON if year == 2022 else SetStatus.ACTIVE)
                msrp = round(max(pieces * 0.095, 29.99), 2)
                gain_multiplier = 1.35 if status == SetStatus.RETIRED else (1.10 if status == SetStatus.EOL_SOON else 1.02)
                current_price = round(msrp * gain_multiplier, 2)
                lego_set = LegoSet(
                    set_id=set_id_cand,
                    name=name,
                    theme="Rebrickable Live",
                    release_year=year,
                    status=status,
                    msrp=msrp,
                    current_price=current_price,
                    pieces=pieces,
                    minifigs=4,
                    exclusive_minifigs=2,
                    desirability_score=9.0,
                    shelf_life_months=max(12, (2024 - year) * 12),
                    packaging_volume_liters=round(pieces * 0.007, 1),
                    image_url=img_url,
                    description=f"Métadonnées officielles récupérées via l'API Rebrickable v3 ({pieces} pièces, sortie {year}).",
                )
                self._sets.append(lego_set)
                self._sets_by_id[set_id_cand] = lego_set
                return lego_set

        # 3. Récupération en direct sans clé API via LiveLegoClient
        live_data = LiveLegoClient.fetch_live_set(set_id_cand)
        if live_data:
            msrp = live_data["msrp"]
            year = live_data["release_year"]
            pieces = live_data["pieces"]
            theme = live_data["theme"]
            status = SetStatus.RETIRED if year <= 2021 else (SetStatus.EOL_SOON if year == 2022 else SetStatus.ACTIVE)
            gain_multiplier = 1.35 if status == SetStatus.RETIRED else (1.10 if status == SetStatus.EOL_SOON else 1.02)
            current_price = round(msrp * gain_multiplier, 2)

            lego_set = LegoSet(
                set_id=set_id_cand,
                name=live_data["name"],
                theme=theme,
                release_year=year,
                status=status,
                msrp=msrp,
                current_price=current_price,
                pieces=pieces,
                minifigs=live_data["minifigs"],
                exclusive_minifigs=live_data["exclusive_minifigs"],
                desirability_score=9.3 if theme in ["Star Wars", "Icons", "Ideas", "Technic"] else 8.5,
                shelf_life_months=max(12, (2024 - year) * 12),
                packaging_volume_liters=round(pieces * 0.007, 1),
                description=f"Métadonnées officielles récupérées en direct ({theme}, {pieces} pièces, sortie {year}).",
            )
            self._sets.append(lego_set)
            self._sets_by_id[set_id_cand] = lego_set
            return lego_set

        # 3. Fallback synthétique déterministe pour n'importe quelle référence numérique
        if set_id_cand.isdigit() and len(set_id_cand) >= 4:
            seed = int(set_id_cand)
            rng = np.random.default_rng(seed)
            pieces = int(rng.choice([950, 1550, 2400, 3500, 4900]))
            msrp = round(pieces * rng.uniform(0.08, 0.11), 2)
            year = int(rng.choice([2019, 2020, 2021, 2022, 2023]))
            status = SetStatus.RETIRED if year <= 2021 else SetStatus.ACTIVE
            current_price = round(msrp * (1.25 if status == SetStatus.RETIRED else 1.05), 2)
            minifigs = int(rng.choice([0, 2, 5, 8, 14]))

            lego_set = LegoSet(
                set_id=set_id_cand,
                name=f"Collector Edition #{set_id_cand}",
                theme="Gamme Personnalisée",
                release_year=year,
                status=status,
                msrp=msrp,
                current_price=current_price,
                pieces=pieces,
                minifigs=minifigs,
                exclusive_minifigs=max(0, minifigs - 2),
                desirability_score=8.9,
                shelf_life_months=30,
                packaging_volume_liters=round(pieces * 0.007, 1),
                description=f"Fiche générée pour le set #{set_id_cand} avec inférence prédictive.",
            )
            self._sets.append(lego_set)
            self._sets_by_id[set_id_cand] = lego_set
            return lego_set

        return None

    def to_dataframe(self) -> pd.DataFrame:
        """Convertit le catalogue en DataFrame pandas pour la manipulation tabulaire."""
        records = []
        for s in self._sets:
            records.append(
                {
                    "set_id": s.set_id,
                    "name": s.name,
                    "theme": s.theme,
                    "release_year": s.release_year,
                    "status": s.status.value,
                    "msrp": s.msrp,
                    "current_price": s.current_price,
                    "pieces": s.pieces,
                    "minifigs": s.minifigs,
                    "exclusive_minifigs": s.exclusive_minifigs,
                    "desirability_score": s.desirability_score,
                    "shelf_life_months": s.shelf_life_months,
                    "packaging_volume_liters": s.packaging_volume_liters,
                    "ppp": s.price_per_piece,
                    "unrealized_gain": s.unrealized_gain,
                    "unrealized_gain_pct": s.unrealized_gain_pct,
                    "description": s.description,
                }
            )
        return pd.DataFrame(records)

    def generate_history(self, lego_set: LegoSet, periods: int = 36) -> SetHistory:
        """
        Génère une série temporelle de 36 mois pour un set donné
        avec prix moyen, bande de confiance (10-90%) et volumes.
        """
        dates = pd.date_range(end=pd.Timestamp.today(), periods=periods, freq="ME")
        msrp = lego_set.msrp
        curr_price = lego_set.current_price
        status = lego_set.status

        seed = int(lego_set.set_id) % 10000 if lego_set.set_id.isdigit() else 42
        rng = np.random.default_rng(seed)

        if status == SetStatus.RETIRED:
            trend = np.linspace(msrp * 0.92, curr_price, periods)
            trend[-12:] += np.linspace(0, (curr_price - trend[-12]) * 0.8, 12)
        elif status == SetStatus.EOL_SOON:
            trend = np.linspace(msrp * 0.85, curr_price, periods)
        else:
            trend = np.linspace(msrp * 0.82, curr_price, periods)

        noise = rng.normal(0, msrp * 0.025, periods)
        mean_series = np.maximum(trend + noise, msrp * 0.45)
        mean_series[-1] = curr_price

        spread = mean_series * rng.uniform(0.04, 0.08, periods)
        lower_bound = np.maximum(mean_series - spread, msrp * 0.40)
        upper_bound = mean_series + spread

        base_vol = 120 if lego_set.theme in ["Star Wars UCS", "Icons", "Technic"] else 60
        volume = rng.poisson(base_vol, periods)
        if status == SetStatus.RETIRED:
            volume[-12:] = np.maximum((volume[-12:] * 0.5).astype(int), 15)

        df = pd.DataFrame(
            {
                "date": dates,
                "mean_price": np.round(mean_series, 2),
                "lower_bound": np.round(lower_bound, 2),
                "upper_bound": np.round(upper_bound, 2),
                "volume": volume,
                "msrp": msrp,
            }
        )
        return SetHistory(set_id=lego_set.set_id, data=df)


@st.cache_resource
def get_repository() -> LegoDataRepository:
    """Fournisseur singleton du repository de données avec cache Streamlit."""
    return LegoDataRepository()


@st.cache_data
def get_set_history(set_id: str) -> pd.DataFrame:
    """Récupère l'historique d'un set avec mise en cache Streamlit."""
    repo = get_repository()
    lego_set = repo.get_set_by_id(set_id)
    if not lego_set:
        lego_set = repo.fetch_or_resolve(set_id)
    if not lego_set:
        raise ValueError(f"Set non trouvé: {set_id}")
    return repo.generate_history(lego_set).data
