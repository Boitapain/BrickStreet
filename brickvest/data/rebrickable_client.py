"""
Rebrickable REST API client for real-time LEGO set metadata fetching.
Supporte les requêtes avec clé API Rebrickable et le mode de résolution dynamique.
"""

import os
from typing import Any, Dict, Optional
import requests
import streamlit as st


class RebrickableClient:
    """Client pour l'API REST v3 de Rebrickable."""

    BASE_URL = "https://rebrickable.com/api/v3/lego"

    def __init__(self, api_key: Optional[str] = None):
        # Cherche la clé passée en paramètre, ou dans l'environnement, ou dans st.secrets
        self.api_key = api_key or os.getenv("REBRICKABLE_API_KEY", "")
        if not self.api_key:
            try:
                if hasattr(st, "secrets") and "REBRICKABLE_API_KEY" in st.secrets:
                    self.api_key = st.secrets["REBRICKABLE_API_KEY"]
            except Exception:
                pass

    @property
    def is_configured(self) -> bool:
        """Vérifie si une clé API est configurée."""
        return bool(self.api_key and len(self.api_key.strip()) > 8)

    def _get_headers(self) -> Dict[str, str]:
        return {
            "Accept": "application/json",
            "Authorization": f"key {self.api_key.strip()}" if self.api_key else "",
        }

    def fetch_set(self, set_num: str) -> Optional[Dict[str, Any]]:
        """
        Interroge l'API Rebrickable pour un numéro de set (ex: '10305' ou '10305-1').
        """
        if not self.is_configured:
            return None

        # Rebrickable utilise le format 'XXXXX-1'
        clean_num = set_num.strip()
        if "-" not in clean_num:
            clean_num = f"{clean_num}-1"

        url = f"{self.BASE_URL}/sets/{clean_num}/"
        try:
            response = requests.get(url, headers=self._get_headers(), timeout=6)
            if response.status_code == 200:
                return response.json()
            return None
        except Exception:
            return None

    def search_sets(self, query: str, page_size: int = 10) -> Optional[list]:
        """Recherche des sets par mot-clé ou référence."""
        if not self.is_configured or not query:
            return None

        url = f"{self.BASE_URL}/sets/"
        params = {"search": query, "page_size": page_size}
        try:
            response = requests.get(url, headers=self._get_headers(), params=params, timeout=6)
            if response.status_code == 200:
                data = response.json()
                return data.get("results", [])
            return None
        except Exception:
            return None
