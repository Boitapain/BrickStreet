"""
Plotly waterfall chart builder for local SHAP attribution values.
Optimisé pour thème clair avec la palette LEGO Classic (Rouge, Bleu, Vert).
"""

from typing import Dict
import plotly.graph_objects as go
from brickvest.config import COLOR_LEGO_BLUE, COLOR_LEGO_RED, COLOR_SUCCESS


def plot_shap(shap_contribs: Dict[str, float], base_value: float, final_val: float) -> go.Figure:
    """
    Construit le graphique waterfall SHAP interactif pour l'explicabilité
    de la décision de valorisation du modèle sur fond clair.
    """
    sorted_items = sorted(shap_contribs.items(), key=lambda x: abs(x[1]), reverse=True)
    features = [item[0] for item in sorted_items]
    impacts = [item[1] for item in sorted_items]

    x_labels = ["Valeur de Base (E[Y])"] + features + ["Score Final Prédit"]
    y_values = [base_value] + impacts + [final_val]
    measures = ["absolute"] + ["relative"] * len(features) + ["total"]

    text_labels = [f"{base_value:+.1f}%"] + [f"{v:+.1f}%" for v in impacts] + [f"{final_val:.1f}%"]

    fig = go.Figure(
        go.Waterfall(
            name="Attribution SHAP",
            orientation="v",
            measure=measures,
            x=x_labels,
            textposition="outside",
            text=text_labels,
            textfont=dict(family="JetBrains Mono", size=10, color="#1E293B"),
            y=y_values,
            connector=dict(line=dict(color="#CBD5E1", width=1.5, dash="dot")),
            increasing=dict(marker=dict(color=COLOR_SUCCESS)),       # Vert hausse
            decreasing=dict(marker=dict(color=COLOR_LEGO_RED)),       # Rouge LEGO baisse
            totals=dict(marker=dict(color=COLOR_LEGO_BLUE)),         # Bleu LEGO total
            hoverinfo="x+text",
        )
    )

    fig.update_layout(
        template="plotly_white",
        paper_bgcolor="rgba(0,0,0,0)",
        plot_bgcolor="#FFFFFF",
        margin=dict(l=10, r=10, t=30, b=50),
        height=330,
        showlegend=False,
        xaxis=dict(
            tickangle=-20,
            tickfont=dict(size=11, color="#334155", family="Plus Jakarta Sans"),
            linecolor="#E2E8F0",
            gridcolor="#F8FAFC",
        ),
        yaxis=dict(
            title=dict(text="Impact sur le ROI (%)", font=dict(size=11, color="#64748B")),
            gridcolor="#F1F5F9",
            linecolor="#E2E8F0",
            tickfont=dict(family="JetBrains Mono", size=10, color="#64748B"),
            ticksuffix="%",
        ),
    )

    return fig
