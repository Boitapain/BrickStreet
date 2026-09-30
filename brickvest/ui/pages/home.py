"""
Page d'accueil principale de BrickVest.
Architecture épurée en 3 blocs selon les spécifications :
1. Recherche avec autocomplétion instantanée (sélection d'un set redirigeant vers sa fiche)
2. Produits avec Meilleure Croissance (Top Gainers) vs Produits en Chute Libre (Top Losers)
3. Évolution du marché & Indicateurs macroéconomiques
"""

from typing import Callable, List
import pandas as pd
import plotly.express as px
import plotly.graph_objects as go
import streamlit as st
from brickvest.config import (
    COLOR_LEGO_BLUE,
    COLOR_LEGO_DARK,
    COLOR_LEGO_RED,
    COLOR_LEGO_YELLOW,
    COLOR_MUTED,
    COLOR_SUCCESS,
)
from brickvest.core.models import LegoSet
from brickvest.data import LegoDataRepository
from brickvest.data.market_macro import get_macro_market_index_history, get_macro_market_metrics


def render_trend_card(s: LegoSet, rank: int, is_positive: bool, on_navigate_set: Callable[[str], None]) -> None:
    """Affiche une carte-ligne interactive avec hover élégant pour un set Top Croissance / Chute Libre."""
    gain_pct = s.unrealized_gain_pct
    badge_class = "trend-badge-positive" if is_positive else "trend-badge-negative"
    badge_icon = "trending_up" if is_positive else "trending_down"
    sign = "+" if gain_pct > 0 else ""
    safe_name = s.name.replace('"', '&quot;').replace("'", "&#39;")

    card_html = (
        f'<div class="trend-card-wrapper">'
        f'<a href="?set={s.set_id}" target="_self" class="trend-card-overlay" title="Analyser #{s.set_id} - {safe_name}"></a>'
        f'<div class="trend-rank">#{rank}</div>'
        f'<div class="trend-img-box">'
        f'<img src="{s.image_url}" alt="{safe_name}" onerror="this.onerror=null; this.src=\'https://images.brickset.com/sets/images/{s.set_id}-1.jpg\';" />'
        f'</div>'
        f'<div class="trend-info">'
        f'<div class="trend-set-title">{s.name}</div>'
        f'<div class="trend-meta">'
        f'<span class="trend-set-id">#{s.set_id}</span>'
        f'<span class="trend-theme">• {s.theme}</span>'
        f'</div>'
        f'</div>'
        f'<div class="trend-stats">'
        f'<div class="trend-price">{s.current_price:.0f} €</div>'
        f'<div class="trend-badge {badge_class}">'
        f'<span class="material-symbols-outlined" style="font-size: 0.85rem;">{badge_icon}</span>'
        f'<span>{sign}{gain_pct:.1f}%</span>'
        f'</div>'
        f'</div>'
        f'<span class="material-symbols-outlined trend-arrow">chevron_right</span>'
        f'</div>'
    )
    st.markdown(card_html, unsafe_allow_html=True)


def render_home_page(repo: LegoDataRepository, on_navigate_set: Callable[[str], None]) -> None:
    """Affiche la page d'accueil d'analyse et de macro-marché LEGO."""
    all_sets = repo.get_all_sets()
    sets_df = repo.to_dataframe()

    # ==============================================================================
    # 1. BLOC RECHERCHE AUTOCOMPLÈTE (Dropdown avec saisie instantanée)
    # ==============================================================================
    st.markdown(
        """
        <div style="text-align: center; padding: 1.5rem 0 1rem 0;">
            <div style="display: inline-flex; align-items: center; gap: 0.4rem; background: #EFF6FF; border: 1px solid #BFDBFE; padding: 0.35rem 0.85rem; border-radius: 9999px; margin-bottom: 0.8rem;">
                <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1rem;">insights</span>
                <span style="font-size: 0.76rem; color: #0055BF; font-weight: 800; font-family: 'JetBrains Mono', monospace; text-transform: uppercase;">
                    LEGO Asset Pricing & Secondary Market Terminal
                </span>
            </div>
            <h1 style="font-size: 2.2rem; font-weight: 900; color: #0F172A; letter-spacing: -0.03em; margin: 0 0 0.5rem 0;">
                Estimez la cote et la rentabilité de <span style="color:#0055BF;">n'importe quel set LEGO</span>
            </h1>
            <p style="font-size: 0.95rem; color: #64748B; max-width: 680px; margin: 0 auto 1.25rem auto; line-height: 1.5;">
                Sélectionnez un set dans la liste pour accéder immédiatement à sa cote, son historique et son score prédictif post-retrait (EOL).
            </p>
        </div>
        """,
        unsafe_allow_html=True,
    )

    # Dictionnaire d'options pour l'autocomplétion (format identique à l'exemple : "3862-1: Harry Potter Hogwarts")
    options_map = {}
    for s in all_sets:
        label = f"{s.set_id}-1: {s.theme} {s.name}"
        options_map[label] = s.set_id

    # Barre de recherche avec autocomplétion native - Simple barre blanche centrée avec icône Google Material
    search_col1, search_col2, search_col3 = st.columns([1.0, 8.0, 1.0])
    with search_col2:
        selected_option = st.selectbox(
            label="Recherche de set LEGO",
            options=list(options_map.keys()),
            index=None,
            placeholder="Tapez un nom, une franchise ou une référence (ex: Harry Potter, Star Wars, 71043, 10305...)",
            label_visibility="collapsed",
            key="home_hero_autocomplete",
        )

        if selected_option:
            target_id = options_map[selected_option]
            if "home_hero_autocomplete" in st.session_state:
                del st.session_state["home_hero_autocomplete"]
            on_navigate_set(target_id)
            st.rerun()

    st.markdown("<div style='height: 2rem;'></div>", unsafe_allow_html=True)

    # ==============================================================================
    # 2. PRODUIT AVEC MEILLEURE CROISSANCE | PRODUIT EN CHUTE LIBRE
    # ==============================================================================
    col_gainers, col_losers = st.columns(2, gap="large")

    # Top 5 Croissance (Plus-values relatives les plus élevées)
    top_gainers = sorted(all_sets, key=lambda s: s.unrealized_gain_pct, reverse=True)[:5]

    # Top 5 Chute libre (Plus fortes moins-values ou décotes vs MSRP)
    top_losers = sorted(all_sets, key=lambda s: s.unrealized_gain_pct)[:5]

    with col_gainers:
        st.markdown(
            """
            <div style="display: flex; align-items: center; justify-content: space-between; margin-bottom: 0.75rem;">
                <div style="display: flex; align-items: center; gap: 0.5rem;">
                    <span class="material-symbols-outlined" style="color: #16A34A; font-size: 1.5rem;">trending_up</span>
                    <div>
                        <h3 style="font-size: 1.15rem; font-weight: 800; color: #0F172A; margin: 0;">
                            Produits avec Meilleure Croissance
                        </h3>
                        <div style="font-size: 0.76rem; color: #64748B;">Plus-values post-retrait (EOL) les plus fortes</div>
                    </div>
                </div>
                <span style="font-size: 0.72rem; font-weight: 800; color: #16A34A; background: #F0FDF4; border: 1px solid #BBF7D0; padding: 0.2rem 0.5rem; border-radius: 9999px;">
                    Top Gainers
                </span>
            </div>
            """,
            unsafe_allow_html=True,
        )
        for rank, s in enumerate(top_gainers, start=1):
            render_trend_card(s, rank=rank, is_positive=True, on_navigate_set=on_navigate_set)

    with col_losers:
        st.markdown(
            """
            <div style="display: flex; align-items: center; justify-content: space-between; margin-bottom: 0.75rem;">
                <div style="display: flex; align-items: center; gap: 0.5rem;">
                    <span class="material-symbols-outlined" style="color: #DC2626; font-size: 1.5rem;">trending_down</span>
                    <div>
                        <h3 style="font-size: 1.15rem; font-weight: 800; color: #0F172A; margin: 0;">
                            Produits en Chute Libre
                        </h3>
                        <div style="font-size: 0.76rem; color: #64748B;">Décotes et sous-performances sur le marché</div>
                    </div>
                </div>
                <span style="font-size: 0.72rem; font-weight: 800; color: #DC2626; background: #FEF2F2; border: 1px solid #FECACA; padding: 0.2rem 0.5rem; border-radius: 9999px;">
                    Top Losers
                </span>
            </div>
            """,
            unsafe_allow_html=True,
        )
        for rank, s in enumerate(top_losers, start=1):
            render_trend_card(s, rank=rank, is_positive=False, on_navigate_set=on_navigate_set)

    st.markdown("<hr style='border: none; border-top: 1px solid #E2E8F0; margin: 2.25rem 0 2rem 0;' />", unsafe_allow_html=True)

    # ==============================================================================
    # 3. ÉVOLUTION DU MARCHÉ & INDICATEURS MACRO
    # ==============================================================================
    macro_metrics = get_macro_market_metrics(sets_df.to_dict(orient="records"))

    st.markdown(
        """
        <div style="display: flex; align-items: center; gap: 0.5rem; margin-bottom: 0.75rem;">
            <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.6rem;">query_stats</span>
            <div>
                <h2 style="font-size: 1.35rem; font-weight: 900; color: #0F172A; margin: 0;">
                    Évolution du Marché LEGO & Indicateurs Clés
                </h2>
                <div style="font-size: 0.8rem; color: #64748B;">Performance agrégée des sets de collection post-retrait (EOL) vs indices traditionnels</div>
            </div>
        </div>
        """,
        unsafe_allow_html=True,
    )

    kpi1, kpi2, kpi3, kpi4 = st.columns(4)
    with kpi1:
        st.metric(
            label="Rendement Moyen Post-EOL",
            value=f"+{macro_metrics['mean_gain_pct']}%",
            delta="+12.5% vs S&P 500",
            delta_color="normal",
            help="Plus-value moyenne constatée sur les sets retirés du catalogue par rapport à leur prix d'origine (MSRP).",
        )
    with kpi2:
        st.metric(
            label="Taux de Sets Gagnants",
            value=f"{macro_metrics['profitable_ratio']}%",
            delta="Sets en plus-value",
            delta_color="normal",
            help="Proportion des sets dont la cote marchande dépasse le prix officiel d'achat en magasin.",
        )
    with kpi3:
        st.metric(
            label="Gain Médian Net par Boîte",
            value=f"+{macro_metrics['median_gain_eur']:.2f} €",
            delta="Marché secondaire",
            delta_color="normal",
            help="Plus-value médiane absolue par set neuf scellé (MISB).",
        )
    with kpi4:
        st.metric(
            label="Gamme N°1 en Rentabilité",
            value=macro_metrics["best_theme"],
            delta=f"+{macro_metrics['best_theme_roi']}% moyen",
            delta_color="normal",
            help="Franchise affichant la plus forte rétention et progression de valeur après le retrait du catalogue.",
        )

    st.markdown("<div style='height: 1rem;'></div>", unsafe_allow_html=True)

    # Graphique Macro et Palmarès par Franchise
    macro_hist = get_macro_market_index_history(periods=36)
    col_graph_macro, col_themes_macro = st.columns([12, 8])

    with col_graph_macro:
        st.markdown(
            """
            <div class="glass-card">
                <div class="card-header-title">
                    <span class="material-symbols-outlined" style="color: #0055BF;">trending_up</span>
                    <span>Indice Global LEGO BrickVest : % de Gain Moyen Cumulé</span>
                </div>
            """,
            unsafe_allow_html=True,
        )

        fig_macro = go.Figure()

        # Bande de dispersion marché
        fig_macro.add_trace(
            go.Scatter(
                x=macro_hist["date"],
                y=macro_hist["upper_bound"],
                mode="lines",
                line=dict(width=0),
                showlegend=False,
                hoverinfo="skip",
            )
        )
        fig_macro.add_trace(
            go.Scatter(
                x=macro_hist["date"],
                y=macro_hist["lower_bound"],
                mode="lines",
                line=dict(width=0),
                fill="tonexty",
                fillcolor="rgba(0, 85, 191, 0.08)",
                name="Fourchette de dispersion (Top/Flop)",
                hoverinfo="skip",
            )
        )

        # Benchmark Marché Actions
        fig_macro.add_trace(
            go.Scatter(
                x=macro_hist["date"],
                y=macro_hist["benchmark_sp500"],
                mode="lines",
                line=dict(color=COLOR_MUTED, width=1.8, dash="dot"),
                name="Benchmark Marché Actions",
                hovertemplate="<b>Benchmark</b>: +%{y:.1f}%<extra></extra>",
            )
        )

        # Indice LEGO BrickVest Principal
        fig_macro.add_trace(
            go.Scatter(
                x=macro_hist["date"],
                y=macro_hist["lego_index_gain_pct"],
                mode="lines+markers",
                line=dict(color=COLOR_LEGO_BLUE, width=3.5),
                marker=dict(size=4, color=COLOR_LEGO_BLUE),
                name="Indice Marché LEGO (% moyen gagné)",
                hovertemplate="<b>Date</b>: %{x|%b %Y}<br><b>Gain Moyen Cumulé</b>: +%{y:.2f}%<extra></extra>",
            )
        )

        fig_macro.update_layout(
            template="plotly_white",
            paper_bgcolor="rgba(0,0,0,0)",
            plot_bgcolor="#FFFFFF",
            margin=dict(l=10, r=20, t=30, b=10),
            height=340,
            legend=dict(
                orientation="h",
                yanchor="bottom",
                y=1.02,
                xanchor="left",
                x=0,
                font=dict(size=11, color="#334155"),
            ),
            xaxis=dict(
                showgrid=True,
                gridcolor="#F1F5F9",
                linecolor="#E2E8F0",
                tickformat="%b %Y",
                tickfont=dict(size=10, color="#64748B"),
            ),
            yaxis=dict(
                title=dict(text="Plus-Value Moyenne vs MSRP (%)", font=dict(size=11, color="#475569")),
                showgrid=True,
                gridcolor="#F1F5F9",
                linecolor="#E2E8F0",
                tickfont=dict(family="JetBrains Mono", size=10, color="#334155"),
                ticksuffix=" %",
            ),
            hovermode="x unified",
        )
        st.plotly_chart(fig_macro, width="stretch", config={"displayModeBar": False})
        st.markdown("</div>", unsafe_allow_html=True)

    with col_themes_macro:
        st.markdown(
            """
            <div class="glass-card">
                <div class="card-header-title">
                    <span class="material-symbols-outlined" style="color: #0055BF;">leaderboard</span>
                    <span>Palmarès de Rentabilité par Franchise</span>
                </div>
            """,
            unsafe_allow_html=True,
        )

        theme_stats = (
            sets_df.groupby("theme")["unrealized_gain_pct"]
            .mean()
            .reset_index()
            .sort_values(by="unrealized_gain_pct", ascending=True)
        )

        fig_bar = px.bar(
            theme_stats,
            x="unrealized_gain_pct",
            y="theme",
            orientation="h",
            text_auto="+.1f",
            labels={"unrealized_gain_pct": "Gain Moyen (%)", "theme": ""},
            color="unrealized_gain_pct",
            color_continuous_scale=[[0, COLOR_LEGO_YELLOW], [1, COLOR_LEGO_BLUE]],
        )
        fig_bar.update_layout(
            template="plotly_white",
            paper_bgcolor="rgba(0,0,0,0)",
            plot_bgcolor="#FFFFFF",
            height=340,
            margin=dict(l=10, r=20, t=10, b=10),
            xaxis=dict(title="Plus-Value Moyenne (%)", ticksuffix="%"),
            yaxis=dict(title=""),
            coloraxis_showscale=False,
        )
        st.plotly_chart(fig_bar, width="stretch", config={"displayModeBar": False})
        st.markdown("</div>", unsafe_allow_html=True)
