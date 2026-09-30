"""
Page d'analyse détaillée et de valorisation prédictive d'un set LEGO spécifique.
Intègre la recherche universelle mondiale en direct et le bouton de retour à la vue marché.
"""

from typing import Callable, Optional
import streamlit as st
from brickvest.data import LegoDataRepository
from brickvest.ml import predict_roi
from brickvest.ui.components import (
    render_metric_cards,
    render_probability_bars,
    render_set_identity_card,
    render_summary_drivers,
)
from brickvest.visualization import (
    plot_history,
    plot_prediction_gauge,
    plot_shap,
)


def render_analysis_page(repo: LegoDataRepository, on_back_home: Callable[[], None]) -> None:
    """Affiche la page d'analyse détaillée d'un set LEGO."""
    all_sets = repo.get_all_sets()

    active_id = st.session_state.get("selected_set_id", "10305")

    # Options disponibles dans le catalogue
    options = [f"{s.set_id} - {s.name} ({s.theme})" for s in all_sets]

    # Callbacks de recherche réactifs
    def on_catalog_change() -> None:
        chosen = st.session_state.get("analysis_select_box")
        if chosen:
            chosen_id = chosen.split(" - ")[0].strip()
            st.session_state.selected_set_id = chosen_id
            st.session_state._analysis_synced_id = chosen_id

    def on_manual_submit() -> None:
        manual = st.session_state.get("analysis_manual_input", "").strip()
        if manual:
            st.session_state.selected_set_id = manual
            st.session_state._analysis_synced_id = manual
            st.session_state["analysis_manual_input"] = ""

    # Synchroniser l'état du selectbox si selected_set_id a changé depuis l'extérieur (ex: Accueil)
    if st.session_state.get("_analysis_synced_id") != active_id:
        matching = [opt for opt in options if opt.startswith(active_id)]
        if matching:
            st.session_state["analysis_select_box"] = matching[0]
        st.session_state["_analysis_synced_id"] = active_id

    # Résolution des données du set
    lego_set = repo.fetch_or_resolve(active_id)
    if not lego_set:
        st.warning(f"Set introuvable pour la référence : {active_id}. Veuillez vérifier le numéro de set.")
        if st.button("← Retour au Marché"):
            on_back_home()
            st.rerun()
        return

    # 1. Breadcrumbs élégants & retour Marché en haut (remplace l'ancien bouton)
    breadcrumb_html = (
        f'<div class="analysis-breadcrumb-bar">'
        f'<a href="?page=Home" target="_self" class="breadcrumb-back-link" title="Retourner à la vue globale du marché">'
        f'<span class="material-symbols-outlined">arrow_back</span>'
        f'<span>Marché</span>'
        f'</a>'
        f'<span class="breadcrumb-separator">/</span>'
        f'<span class="breadcrumb-theme">{lego_set.theme}</span>'
        f'<span class="breadcrumb-separator">/</span>'
        f'<span class="breadcrumb-current">#{lego_set.set_id} {lego_set.name}</span>'
        f'</div>'
    )
    st.markdown(breadcrumb_html, unsafe_allow_html=True)

    # 2. Barre de recherche avec autocomplétion catalogue & champ direct
    col_search, col_direct = st.columns([3.8, 1.2], vertical_alignment="center")
    with col_search:
        st.selectbox(
            label="Changer de set LEGO",
            options=options,
            label_visibility="collapsed",
            key="analysis_select_box",
            on_change=on_catalog_change,
        )

    with col_direct:
        st.text_input(
            label="Recherche directe mondiale",
            placeholder="Autre réf (ex: 42115)...",
            label_visibility="collapsed",
            key="analysis_manual_input",
            on_change=on_manual_submit,
        )

    # Inférence du modèle ML et historique des prix
    prediction = predict_roi(lego_set)
    history_df = repo.generate_history(lego_set).data

    # 2. Fiche d'identité synthétique
    render_set_identity_card(lego_set)

    # 3. Ligne 1 : 4 Cartes Métriques (st.metric avec hauteurs parfaitement égales)
    render_metric_cards(lego_set)

    st.markdown("<div style='height: 0.5rem;'></div>", unsafe_allow_html=True)

    # 4. Ligne 2 : Évolution Temporelle (Gauche) & Score Prédictif (Droite)
    col_hist, col_pred = st.columns([12, 8])

    with col_hist:
        st.markdown(
            """
            <div class="glass-card">
                <div class="card-header-title">
                    <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.35rem;">show_chart</span>
                    <span>Évolution du Cours Temporel & Liquidité</span>
                </div>
            """,
            unsafe_allow_html=True,
        )
        fig_hist = plot_history(history_df, lego_set.msrp, lego_set.name)
        st.plotly_chart(fig_hist, width="stretch", config={"displayModeBar": False})
        st.markdown("</div>", unsafe_allow_html=True)

    with col_pred:
        st.markdown(
            f"""
            <div class="glass-card">
                <div class="card-header-title" style="justify-content: space-between; align-items: center; flex-wrap: nowrap; gap: 0.5rem;">
                    <div style="display: flex; align-items: center; gap: 0.4rem; white-space: nowrap; font-size: 1.05rem; font-weight: 800;">
                        <span class="material-symbols-outlined" style="color: #D11013; font-size: 1.35rem;">ads_click</span>
                        <span>Potentiel Post-EOL</span>
                    </div>
                    <span class="status-pill" style="background: {prediction.category_color}18; color: {prediction.category_color}; border: 1px solid {prediction.category_color}45;">
                        {prediction.category.value}
                    </span>
                </div>
            """,
            unsafe_allow_html=True,
        )
        fig_gauge = plot_prediction_gauge(prediction)
        st.plotly_chart(fig_gauge, width="stretch", config={"displayModeBar": False})
        render_probability_bars(prediction.probabilities)
        st.markdown("</div>", unsafe_allow_html=True)

    # 5. Ligne 3 : Explicabilité de la décision (Waterfall SHAP & Facteurs Clés)
    st.markdown(
        """
        <div class="glass-card">
            <div class="card-header-title">
                <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.35rem;">insights</span>
                <span>Explicabilité de la Prédiction (Attribution Locale SHAP)</span>
            </div>
            <p style="font-size: 0.84rem; color: #64748B; margin-top: -0.2rem; margin-bottom: 0.85rem; line-height: 1.45;">
                Décomposition des vecteurs d'influence positifs (<span style="color: #10B981; font-weight:700;">+ haussiers</span>) 
                et négatifs (<span style="color: #D11013; font-weight:700;">- pénalisants</span>) par rapport au rendement médian 
                du marché LEGO (Baseline = <strong>22.0%</strong>).
            </p>
        """,
        unsafe_allow_html=True,
    )

    col_shap, col_drivers = st.columns([12, 8])

    with col_shap:
        fig_shap = plot_shap(
            prediction.shap_contributions,
            prediction.base_value_pct,
            prediction.roi_predicted_pct,
        )
        st.plotly_chart(fig_shap, width="stretch", config={"displayModeBar": False})

    with col_drivers:
        render_summary_drivers(prediction.summary_notes, lego_set, prediction)

    st.markdown("</div>", unsafe_allow_html=True)
