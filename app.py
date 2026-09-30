"""
BrickVest - Application de Portefeuille & Intelligence de Marché LEGO
Point d'entrée principal Streamlit orchestrant les pages et modules du package brickvest.
Interface plein écran moderne avec barre de navigation supérieure (Top Navbar).
Thème clair moderne aux couleurs classiques LEGO (Rouge, Jaune, Bleu, Blanc) et Google Material Icons.
"""

import importlib
import streamlit as st

import brickvest.config
import brickvest.ui.navbar
import brickvest.ui.pages.analysis
import brickvest.ui.pages.home
import brickvest.ui.pages.screener

importlib.reload(brickvest.config)
importlib.reload(brickvest.ui.navbar)
importlib.reload(brickvest.ui.pages.home)
importlib.reload(brickvest.ui.pages.analysis)
importlib.reload(brickvest.ui.pages.screener)

from brickvest.config import CUSTOM_CSS
from brickvest.data import get_repository
from brickvest.ui.navbar import render_top_navbar
from brickvest.ui.pages.analysis import render_analysis_page
from brickvest.ui.pages.home import render_home_page
from brickvest.ui.pages.screener import render_screener_page


def configure_app() -> None:
    """Configure les paramètres d'affichage et injecte le style CSS."""
    st.set_page_config(
        page_title="BrickVest | LEGO Market Intelligence",
        page_icon="https://fonts.gstatic.com/s/i/short-term/release/materialsymbolsoutlined/view_in_ar/default/24px.svg",
        layout="wide",
        initial_sidebar_state="collapsed",
    )
    st.markdown(CUSTOM_CSS, unsafe_allow_html=True)


def main() -> None:
    """Point d'entrée de l'application avec routage dynamique via barre supérieure."""
    configure_app()

    # 1. Initialisation de l'état de navigation
    if "set" in st.query_params:
        target_param = st.query_params.get("set", "").strip()
        if target_param:
            st.session_state.selected_set_id = target_param
            st.session_state.current_page = "Analyse"
            del st.query_params["set"]

    if "page" in st.query_params:
        target_page = st.query_params.get("page", "").strip()
        if target_page:
            st.session_state.current_page = target_page
            del st.query_params["page"]

    if "current_page" not in st.session_state:
        st.session_state.current_page = "Home"
    if "selected_set_id" not in st.session_state:
        st.session_state.selected_set_id = "10305"

    # 2. Chargement du repository (avec cache Streamlit)
    repo = get_repository()

    # 3. Barre de navigation supérieure (Top Navbar)
    render_top_navbar()

    # 4. Fonctions de rappel de navigation fluide
    def navigate_to_set(set_id: str) -> None:
        st.session_state.selected_set_id = str(set_id).strip()
        st.session_state.current_page = "Analyse"

    def navigate_to_home() -> None:
        st.session_state.current_page = "Home"

    # 5. Routage vers la page sélectionnée
    current_page = st.session_state.current_page
    if current_page == "Home":
        render_home_page(repo, on_navigate_set=navigate_to_set)
    elif current_page == "Analyse":
        render_analysis_page(repo, on_back_home=navigate_to_home)
    elif current_page == "Screener":
        render_screener_page(repo)


if __name__ == "__main__":
    main()
