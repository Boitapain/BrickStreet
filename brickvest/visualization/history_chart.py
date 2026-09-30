"""
Plotly history chart builder with price trajectories, confidence intervals, and volume.
Optimisé pour thème clair avec la palette LEGO Classic (Bleu, Rouge, Jaune).
"""

import pandas as pd
import plotly.graph_objects as go
from brickvest.config import COLOR_LEGO_BLUE, COLOR_LEGO_RED, COLOR_MUTED


def plot_history(history_df: pd.DataFrame, msrp: float, set_name: str) -> go.Figure:
    """
    Construit le graphique temporel interactif :
    - Bande de négociation ombrée (quantiles 10-90%)
    - Prix catalogue officiel de référence MSRP (Rouge LEGO)
    - Cours moyen constaté sur le marché secondaire (Bleu LEGO)
    - Volume d'échanges mensuel discret
    """
    fig = go.Figure()

    # 1. Bande de confiance (quantiles 10-90%)
    fig.add_trace(
        go.Scatter(
            x=history_df["date"],
            y=history_df["upper_bound"],
            mode="lines",
            line=dict(width=0),
            showlegend=False,
            hoverinfo="skip",
        )
    )
    fig.add_trace(
        go.Scatter(
            x=history_df["date"],
            y=history_df["lower_bound"],
            mode="lines",
            line=dict(width=0),
            fill="tonexty",
            fillcolor="rgba(0, 85, 191, 0.08)",
            name="Fourchette de négociation (10-90%)",
            hoverinfo="skip",
        )
    )

    # 2. Ligne de repère MSRP officiel (Rouge LEGO en pointillés élégants)
    fig.add_trace(
        go.Scatter(
            x=history_df["date"],
            y=history_df["msrp"],
            mode="lines",
            line=dict(color=COLOR_LEGO_RED, width=2, dash="dash"),
            name="Prix Catalogue (MSRP)",
            hovertemplate="<b>MSRP Officiel</b>: %{y:.2f} €<extra></extra>",
        )
    )

    # 3. Trajectoire principale du cours secondaire (Bleu LEGO intense)
    fig.add_trace(
        go.Scatter(
            x=history_df["date"],
            y=history_df["mean_price"],
            mode="lines+markers",
            line=dict(color=COLOR_LEGO_BLUE, width=3.2),
            marker=dict(size=5, color=COLOR_LEGO_BLUE),
            name="Cours Marché Secondaire",
            hovertemplate="<b>Date</b>: %{x|%b %Y}<br><b>Cours Moyen</b>: %{y:.2f} €<extra></extra>",
        )
    )

    # 4. Volume mensuel discret (axe secondaire)
    fig.add_trace(
        go.Bar(
            x=history_df["date"],
            y=history_df["volume"],
            name="Volume Mensuel (Lots)",
            marker_color="rgba(148, 163, 184, 0.22)",
            yaxis="y2",
            hovertemplate="<b>Volume</b>: %{y} transactions<extra></extra>",
        )
    )

    # Mise en page style lumineux & contrasté
    fig.update_layout(
        template="plotly_white",
        paper_bgcolor="rgba(0,0,0,0)",
        plot_bgcolor="#FFFFFF",
        margin=dict(l=10, r=20, t=30, b=10),
        height=380,
        legend=dict(
            orientation="h",
            yanchor="bottom",
            y=1.02,
            xanchor="left",
            x=0,
            font=dict(size=11, color="#334155", family="Plus Jakarta Sans"),
        ),
        xaxis=dict(
            showgrid=True,
            gridcolor="#F1F5F9",
            linecolor="#E2E8F0",
            tickformat="%b %Y",
            tickfont=dict(size=10, color="#64748B"),
        ),
        yaxis=dict(
            title=dict(text="Prix (€)", font=dict(size=11, color="#475569")),
            showgrid=True,
            gridcolor="#F1F5F9",
            linecolor="#E2E8F0",
            tickfont=dict(family="JetBrains Mono", size=10, color="#334155"),
            ticksuffix=" €",
        ),
        yaxis2=dict(
            title=dict(text="Volume", font=dict(size=10, color="#94A3B8")),
            overlaying="y",
            side="right",
            showgrid=False,
            range=[0, history_df["volume"].max() * 4.5],
            tickfont=dict(family="JetBrains Mono", size=9, color="#94A3B8"),
        ),
        hovermode="x unified",
    )

    return fig
