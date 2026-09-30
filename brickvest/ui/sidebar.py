"""
Navigation sidebar component for BrickVest multi-page application.
Menu de navigation SaaS épuré, sans tableaux ni formulaires de clé API.
"""

from typing import Optional
import streamlit as st
from brickvest.data import LegoDataRepository


def render_sidebar(repo: LegoDataRepository) -> str:
    """
    Affiche la barre de navigation latérale et retourne la page sélectionnée.
    Pages : 'Home', 'Analyse', 'Screener', 'Portfolio'.
    """
    with st.sidebar:
        # 1. Logo & Titre
        st.markdown(
            """
            <div style="padding: 0.5rem 0 1rem 0; border-bottom: 1px solid #E2E8F0; margin-bottom: 1.25rem;">
                <div style="display: flex; align-items: center; gap: 0.5rem;">
                    <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.8rem;">token</span>
                    <span style="font-size: 1.25rem; font-weight: 900; color: #0F172A; letter-spacing: -0.02em;">
                        BRICK<span style="color:#D11013;">V</span><span style="color:#F5CD2F;">E</span><span style="color:#0055BF;">ST</span>
                    </span>
                </div>
                <div style="font-size: 0.76rem; color: #64748B; font-weight: 600; margin-top: 0.2rem;">
                    LEGO Secondary Market Terminal
                </div>
            </div>
            """,
            unsafe_allow_html=True,
        )

        # 2. Menu de Navigation Principal
        st.markdown(
            "<p style='font-size: 0.72rem; color: #94A3B8; font-weight: 700; text-transform: uppercase; letter-spacing: 0.08em; margin-bottom: 0.5rem;'>Navigation</p>",
            unsafe_allow_html=True,
        )

        nav_options = {
            "Accueil & Marché": "Home",
            "Fiche d'un Set": "Analyse",
            "Market Screener": "Screener",
            "Mon Portefeuille": "Portfolio",
        }

        # Synchronisation avec session_state si la page a été changée par un clic ou une recherche
        current_page = st.session_state.get("current_page", "Home")
        page_to_label = {v: k for k, v in nav_options.items()}
        expected_label = page_to_label.get(current_page, "Accueil & Marché")

        # Synchroniser l'état du radio AVANT l'instanciation du widget
        if st.session_state.get("sidebar_nav_radio") != expected_label:
            st.session_state["sidebar_nav_radio"] = expected_label

        selected_label = st.radio(
            label="Menu principal",
            options=list(nav_options.keys()),
            label_visibility="collapsed",
            key="sidebar_nav_radio",
        )
        selected_page = nav_options[selected_label]
        st.session_state.current_page = selected_page

        st.markdown("<div style='height: 1.5rem;'></div>", unsafe_allow_html=True)

        st.markdown("---")

        # 4. Métriques marché en pied de menu
        total_tracked = len(repo.get_all_sets())
        st.markdown(
            f"""
            <div style="font-size: 0.74rem; color: #64748B; line-height: 1.7;">
                <div style="display: flex; justify-content: space-between;">
                    <span>Catalogue :</span>
                    <strong style="color: #0F172A;">{total_tracked}+ sets</strong>
                </div>
                <div style="display: flex; justify-content: space-between;">
                    <span>Rendement EOL moyen :</span>
                    <strong style="color: #10B981;">+34.8%</strong>
                </div>
                <div style="display: flex; justify-content: space-between;">
                    <span>Moteur prédictif :</span>
                    <strong style="color: #0055BF;">Gradient Boosting</strong>
                </div>
            </div>
            """,
            unsafe_allow_html=True,
        )

        return selected_page
