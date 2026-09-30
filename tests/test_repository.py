"""
Unit tests for data repository, live client and models.
"""

from brickvest.data.repository import LegoDataRepository
from brickvest.data.live_client import LiveLegoClient
from brickvest.core.models import SetStatus


def test_repository_load():
    repo = LegoDataRepository()
    sets = repo.get_all_sets()
    assert len(sets) >= 30, "Expected at least 30 sets in extended catalog"


def test_get_by_id():
    repo = LegoDataRepository()
    s = repo.get_set_by_id("10305")
    assert s is not None
    assert "Lion Knights" in s.name
    assert s.theme == "Icons"
    assert s.price_per_piece > 0


def test_live_client_resolution():
    # Test d'interrogation en direct sans clé API
    data = LiveLegoClient.fetch_live_set("75308")
    if data:
        assert data["set_id"] == "75308"
        assert "R2-D2" in data["name"]
        assert data["pieces"] == 2314


def test_fetch_or_resolve_universal():
    repo = LegoDataRepository()
    s = repo.fetch_or_resolve("88888")
    assert s is not None
    assert s.set_id == "88888"
    assert s.pieces > 0
    assert s.msrp > 0


def test_generate_history():
    repo = LegoDataRepository()
    s = repo.get_set_by_id("75192")
    assert s is not None
    hist = repo.generate_history(s, periods=36)
    assert len(hist.data) == 36
    assert "mean_price" in hist.data.columns
    assert "lower_bound" in hist.data.columns
    assert "upper_bound" in hist.data.columns
    assert "volume" in hist.data.columns
