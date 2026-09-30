"""
Plotly gauge chart builder for ROI expectations and classification.
Optimisé pour thème clair avec la palette LEGO Classic.
"""

import plotly.graph_objects as go
from brickvest.core.models import PredictionResult


def plot_prediction_gauge(pred: PredictionResult) -> go.Figure:
    """
    Construit une jauge d'estimation de plus-value post-EOL avec zones de classification
    et typographie soignée pour thème clair.
    """
    fig = go.Figure(
        go.Indicator(
            mode="gauge+number",
            value=pred.roi_predicted_pct,
            number=dict(
                suffix=" %",
                font=dict(family="JetBrains Mono", size=42, color="#0F172A"),
            ),
            gauge=dict(
                axis=dict(
                    range=[-10, 80],
                    tickwidth=1,
                    tickcolor="#94A3B8",
                    tickfont=dict(family="JetBrains Mono", size=10, color="#64748B"),
                    ticksuffix="%",
                ),
                bar=dict(color=pred.category_color, thickness=0.28),
                bgcolor="#F1F5F9",
                borderwidth=1,
                bordercolor="#E2E8F0",
                steps=[
                    {"range": [-10, 10], "color": "rgba(209, 16, 19, 0.15)"},    # Rouge LEGO doux
                    {"range": [10, 40], "color": "rgba(245, 205, 47, 0.35)"},    # Jaune LEGO doux
                    {"range": [40, 80], "color": "rgba(16, 185, 129, 0.22)"},    # Vert succès
                ],
                threshold=dict(
                    line=dict(color="#0F172A", width=3),
                    thickness=0.8,
                    value=pred.roi_predicted_pct,
                ),
            ),
        )
    )

    fig.update_layout(
        template="plotly_white",
        paper_bgcolor="rgba(0,0,0,0)",
        plot_bgcolor="rgba(0,0,0,0)",
        margin=dict(l=20, r=20, t=25, b=5),
        height=220,
    )
    return fig
