"""
Page dédiée au Market Screening et à l'exploration d'opportunités d'investissement LEGO.
"""

import pandas as pd
import plotly.express as px
import streamlit as st
from brickvest.config import COLOR_LEGO_BLUE, COLOR_LEGO_RED, COLOR_LEGO_YELLOW, COLOR_SUCCESS
from brickvest.data import LegoDataRepository
from brickvest.ml import predict_roi


def render_screener_page(repo: LegoDataRepository) -> None:
    """Affiche la page complète du Screener de marché."""
    all_sets = repo.get_all_sets()

    # En-tête de page
    st.markdown(
        """
        <div style="margin-bottom: 1.5rem;">
            <div style="display: flex; align-items: center; gap: 0.6rem;">
                <span class="material-symbols-outlined" style="color: #0055BF; font-size: 2rem;">query_stats</span>
                <h2 style="margin: 0; font-size: 1.6rem; font-weight: 900; color: #0F172A;">Market Screener & Opportunités EOL</h2>
            </div>
            <p style="color: #64748B; font-size: 0.88rem; margin-top: 0.3rem;">
                Explorez l'ensemble du marché secondaire, filtrez par statut commercial et classez les sets selon leur potentiel de rendement post-retrait.
            </p>
        </div>
        """,
        unsafe_allow_html=True,
    )

    # Pré-calcul des scores prédictifs pour tous les sets
    records = []
    for s in all_sets:
        pred = predict_roi(s)
        records.append(
            {
                "set_id": s.set_id,
                "name": s.name,
                "theme": s.theme,
                "release_year": s.release_year,
                "status": s.status.value,
                "msrp": s.msrp,
                "current_price": s.current_price,
                "gain_pct": s.unrealized_gain_pct,
                "pieces": s.pieces,
                "minifigs": s.minifigs,
                "exclusive_minifigs": s.exclusive_minifigs,
                "predicted_roi": pred.roi_predicted_pct,
                "roi_category": pred.category.value,
            }
        )
    df = pd.DataFrame(records)

    # 1. Barre de filtres horizontale supérieure ergonomique
    with st.container():
        st.markdown("<div class='glass-card' style='padding: 1rem 1.25rem; margin-bottom: 1.25rem;'>", unsafe_allow_html=True)
        f_col1, f_col2, f_col3, f_col4 = st.columns([1, 1, 1, 1])

        with f_col1:
            status_options = ["Tous"] + list(df["status"].unique())
            selected_status = st.selectbox("Statut Commercial", options=status_options, index=0)

        with f_col2:
            theme_options = ["Tous"] + sorted(list(df["theme"].unique()))
            selected_theme = st.selectbox("Thème / Franchise", options=theme_options, index=0)

        with f_col3:
            cat_options = ["Tous", "Fort (>50%)", "Modéré (10-40%)", "Faible (<10%)"]
            selected_cat = st.selectbox("Potentiel Prédit (ML)", options=cat_options, index=0)

        with f_col4:
            sort_by = st.selectbox(
                "Trier par",
                options=["ROI Prédit (Décroissant)", "Plus-Value Actuelle", "Prix Catalogue (MSRP)", "Nombre de Pièces"],
                index=0,
            )
        st.markdown("</div>", unsafe_allow_html=True)

    # Application des filtres
    filtered_df = df.copy()
    if selected_status != "Tous":
        filtered_df = filtered_df[filtered_df["status"] == selected_status]
    if selected_theme != "Tous":
        filtered_df = filtered_df[filtered_df["theme"] == selected_theme]
    if selected_cat != "Tous":
        filtered_df = filtered_df[filtered_df["roi_category"] == selected_cat]

    # Application du tri
    if sort_by == "ROI Prédit (Décroissant)":
        filtered_df = filtered_df.sort_values(by="predicted_roi", ascending=False)
    elif sort_by == "Plus-Value Actuelle":
        filtered_df = filtered_df.sort_values(by="gain_pct", ascending=False)
    elif sort_by == "Prix Catalogue (MSRP)":
        filtered_df = filtered_df.sort_values(by="msrp", ascending=False)
    elif sort_by == "Nombre de Pièces":
        filtered_df = filtered_df.sort_values(by="pieces", ascending=False)

    # 2. Cartes métriques récapitulatives de la sélection
    m_col1, m_col2, m_col3, m_col4 = st.columns(4)
    with m_col1:
        st.metric(
            label="Sets Sélectionnés",
            value=f"{len(filtered_df)} / {len(df)}",
            delta="Surveillance active",
            delta_color="off",
        )
    with m_col2:
        avg_roi = filtered_df["predicted_roi"].mean() if len(filtered_df) > 0 else 0.0
        st.metric(
            label="ROI Moyen Prédit (24m)",
            value=f"+{avg_roi:.1f} %",
            delta="Espérance de marché",
            delta_color="normal",
        )
    with m_col3:
        avg_msrp = filtered_df["msrp"].mean() if len(filtered_df) > 0 else 0.0
        st.metric(
            label="Ticket Moyen (MSRP)",
            value=f"{avg_msrp:.0f} €",
            delta="Capitalisation moyenne",
            delta_color="off",
        )
    with m_col4:
        high_roi_count = len(filtered_df[filtered_df["predicted_roi"] >= 45.0])
        st.metric(
            label="Pépites Fort Potentiel",
            value=f"{high_roi_count} sets",
            delta="Score > 50%",
            delta_color="normal",
        )

    st.markdown("<div style='height: 0.5rem;'></div>", unsafe_allow_html=True)

    # 3. Grand Tableau de données interactif plein écran
    st.markdown(
        """
        <div class="glass-card">
            <div class="card-header-title">
                <span class="material-symbols-outlined" style="color: #0055BF;">table_chart</span>
                <span>Matrice Complète des Opportunités de Valorisation</span>
            </div>
        """,
        unsafe_allow_html=True,
    )

    st.dataframe(
        filtered_df[
            [
                "set_id",
                "name",
                "theme",
                "status",
                "msrp",
                "current_price",
                "gain_pct",
                "predicted_roi",
                "roi_category",
                "pieces",
                "exclusive_minifigs",
            ]
        ],
        column_config={
            "set_id": "Réf.",
            "name": "Nom du Set",
            "theme": "Thème",
            "status": "Statut",
            "msrp": st.column_config.NumberColumn("MSRP", format="%.2f €"),
            "current_price": st.column_config.NumberColumn("Cote Marché", format="%.2f €"),
            "gain_pct": st.column_config.NumberColumn("Gain Actuel", format="%+.1f %%"),
            "predicted_roi": st.column_config.ProgressColumn(
                "ROI Prédit Post-EOL",
                format="+%.1f %%",
                min_value=0,
                max_value=100,
            ),
            "roi_category": "Catégorie",
            "pieces": st.column_config.NumberColumn("Pièces", format="%d"),
            "exclusive_minifigs": st.column_config.NumberColumn("Figs Excl.", format="%d"),
        },
        hide_index=True,
        width="stretch",
    )
    st.markdown("</div>", unsafe_allow_html=True)

    # 4. Graphique comparatif de distribution par thème
    st.markdown(
        """
        <div class="glass-card">
            <div class="card-header-title">
                <span class="material-symbols-outlined" style="color: #0055BF;">bar_chart</span>
                <span>Comparaison des Rendements Prédits par Thème</span>
            </div>
        """,
        unsafe_allow_html=True,
    )

    theme_stats = (
        filtered_df.groupby("theme")["predicted_roi"]
        .agg(["mean", "count"])
        .reset_index()
        .sort_values(by="mean", ascending=True)
    )

    fig_theme = px.bar(
        theme_stats,
        x="mean",
        y="theme",
        orientation="h",
        text_auto="+.1f",
        labels={"mean": "ROI Moyen Prédit (%)", "theme": "Thème"},
        color="mean",
        color_continuous_scale=[[0, COLOR_LEGO_YELLOW], [1, COLOR_LEGO_BLUE]],
    )
    fig_theme.update_layout(
        template="plotly_white",
        paper_bgcolor="rgba(0,0,0,0)",
        plot_bgcolor="#FFFFFF",
        height=320,
        margin=dict(l=10, r=20, t=10, b=20),
        xaxis=dict(title="ROI Moyen Prédit (%)", ticksuffix="%"),
        yaxis=dict(title=""),
        coloraxis_showscale=False,
    )
    st.plotly_chart(fig_theme, width="stretch", config={"displayModeBar": False})
    st.markdown("</div>", unsafe_allow_html=True)
