"""
Reusable UI components for BrickVest Streamlit interface.
Optimisé pour thème clair avec la charte LEGO Classic (Rouge, Jaune, Bleu, Blanc)
et intégration des Google Material Icons.
"""

from typing import Dict, List
import streamlit as st
from brickvest.config import (
    COLOR_DANGER,
    COLOR_LEGO_BLUE,
    COLOR_LEGO_RED,
    COLOR_LEGO_YELLOW,
    COLOR_SUCCESS,
    COLOR_WARNING,
)
from brickvest.core.models import LegoSet, PredictionResult, SetStatus


def render_brand_header() -> None:
    """Affiche le header de marque avec logo et Google Material Icon."""
    st.markdown(
        """
        """,
        unsafe_allow_html=True,
    )


def render_set_identity_card(lego_set: LegoSet) -> None:
    """Affiche la fiche d'identité et les caractéristiques techniques du set avec visuel officiel HD."""
    status_cfg = {
        "Actif": {"bg": "#EFF6FF", "color": "#0055BF", "border": "#BFDBFE"},
        "Fin imminente": {"bg": "#FEF3C7", "color": "#B45309", "border": "#FDE68A"},
        "Retiré": {"bg": "#F1F5F9", "color": "#475569", "border": "#E2E8F0"},
    }
    st_meta = status_cfg.get(lego_set.status.value, {"bg": "#F8FAFC", "color": "#64748B", "border": "#E2E8F0"})
    meta_bg = st_meta["bg"]
    meta_color = st_meta["color"]
    meta_border = st_meta["border"]
    status_label = lego_set.status.value

    with st.container(border=True):
        col_img, col_info = st.columns([2.0, 8.0], vertical_alignment="center")

        with col_img:
            img_html = (
                f'<div style="width: 100%; height: 135px; display: flex; align-items: center; justify-content: center; '
                f'background: #FFFFFF; border: 1px solid #E2E8F0; border-radius: 12px; padding: 6px; box-shadow: 0 2px 6px rgba(0,0,0,0.04);">'
                f'<img src="{lego_set.image_url}" alt="{lego_set.name}" style="max-width: 100%; max-height: 100%; object-fit: contain;" '
                f'onerror="this.onerror=null; this.src=\'https://images.brickset.com/sets/images/{lego_set.set_id}-1.jpg\';" />'
                f'</div>'
            )
            st.markdown(img_html, unsafe_allow_html=True)

        with col_info:
            info_html = (
                f'<div style="line-height: 1.35;">'
                f'<div style="display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap; margin-bottom: 0.35rem;">'
                f'<span style="font-size: 0.85rem; font-weight: 800; font-family: \'JetBrains Mono\', monospace; background: #EFF6FF; color: #0055BF; padding: 0.2rem 0.6rem; border-radius: 6px; border: 1px solid #DBEAFE;">#{lego_set.set_id}</span>'
                f'<span style="font-size: 1.35rem; font-weight: 900; color: #0F172A;">{lego_set.name}</span>'
                f'<span style="font-size: 0.78rem; font-weight: 700; color: {meta_color}; background: {meta_bg}; border: 1px solid {meta_border}; padding: 0.15rem 0.5rem; border-radius: 6px;">{status_label}</span>'
                f'<span style="font-size: 0.78rem; color: #64748B; font-weight: 700; background: #F8FAFC; border: 1px solid #E2E8F0; padding: 0.15rem 0.5rem; border-radius: 6px;">{lego_set.theme}</span>'
                f'</div>'
                f'<div style="color: #64748B; font-size: 0.85rem; line-height: 1.4; margin-bottom: 0.65rem;">'
                f'{lego_set.description}'
                f'</div>'
                f'<div style="display: flex; gap: 0.55rem; flex-wrap: wrap;">'
                f'<div class="spec-item"><div class="spec-label">Sortie</div><div class="spec-val">{lego_set.release_year}</div></div>'
                f'<div class="spec-item"><div class="spec-label">Pièces</div><div class="spec-val">{lego_set.pieces:,}</div></div>'
                f'<div class="spec-item"><div class="spec-label">Minifigs</div><div class="spec-val">{lego_set.minifigs} ({lego_set.exclusive_minifigs} excl.)</div></div>'
                f'<div class="spec-item"><div class="spec-label">Ratio €/pièce</div><div class="spec-val">{lego_set.price_per_piece:.3f} €</div></div>'
                f'<div class="spec-item"><div class="spec-label">Catalogue</div><div class="spec-val">{lego_set.shelf_life_months} mois</div></div>'
                f'</div>'
                f'</div>'
            )
            st.markdown(info_html, unsafe_allow_html=True)


def render_metric_cards(lego_set: LegoSet) -> None:
    """Affiche les 4 cartes métriques avec hauteur et structure uniformisées."""
    col1, col2, col3, col4 = st.columns(4)

    msrp = lego_set.msrp
    current = lego_set.current_price
    delta_val = lego_set.unrealized_gain
    delta_pct = lego_set.unrealized_gain_pct

    with col1:
        st.metric(
            label="Prix Catalogue (MSRP)",
            value=f"{msrp:.2f} €",
            delta="Prix officiel boutique",
            delta_color="off",
            help="Prix officiel conseillé par The LEGO Group.",
        )

    with col2:
        st.metric(
            label="Cote Marchande Estimée",
            value=f"{current:.2f} €",
            delta=f"{delta_val:+.2f} € ({delta_pct:+.1f}%)",
            delta_color="normal",
            help="Cours moyen constaté sur le marché secondaire (lots neufs/scellés).",
        )

    with col3:
        st.metric(
            label="Plus-Value Constatée",
            value=f"{delta_pct:+.1f} %",
            delta=f"{delta_val:+.2f} €",
            delta_color="normal",
            help="Rendement actuel par rapport au prix d'achat officiel en magasin.",
        )

    with col4:
        status_enum = lego_set.status
        if status_enum == SetStatus.ACTIVE:
            status_desc = "En production standard"
            delta_status = "Catalogue ouvert"
        elif status_enum == SetStatus.EOL_SOON:
            status_desc = "Retrait fin d'année (EOL)"
            delta_status = "Dernières séries"
        else:
            status_desc = "Hors catalogue (EOL officiel)"
            delta_status = "Marché secondaire uniquement"

        st.metric(
            label="Statut Commercial",
            value=status_enum.value,
            delta=delta_status,
            delta_color="off" if status_enum == SetStatus.ACTIVE else "inverse",
            help=f"Statut LEGO : {status_desc}",
        )


def render_probability_bars(probabilities: Dict[str, float]) -> None:
    """Affiche les barres de progression de probabilités par palier de ROI."""
    st.markdown(
        """
        <div style="display: flex; align-items: center; gap: 0.35rem; margin-bottom: 0.4rem;">
            <span class="material-symbols-outlined" style="color: #64748B; font-size: 1.1rem;">analytics</span>
            <span style='font-size: 0.75rem; color: #475569; font-weight: 700; text-transform: uppercase;'>Probabilités par scénario :</span>
        </div>
        """,
        unsafe_allow_html=True,
    )
    for label, prob in probabilities.items():
        pct = int(prob * 100)
        bar_color = (
            COLOR_LEGO_RED
            if "Faible" in label
            else COLOR_WARNING
            if "Modéré" in label
            else COLOR_SUCCESS
        )
        st.markdown(
            f"""
            <div style="margin-bottom: 0.45rem;">
                <div style="display: flex; justify-content: space-between; font-size: 0.8rem; font-family: 'JetBrains Mono', monospace; margin-bottom: 0.15rem;">
                    <span style="color: #334155; font-weight: 600;">{label}</span>
                    <span style="color: {bar_color}; font-weight: 800;">{pct}%</span>
                </div>
                <div style="width: 100%; height: 7px; background: #F1F5F9; border-radius: 4px; overflow: hidden; border: 1px solid #E2E8F0;">
                    <div style="width: {pct}%; height: 100%; background: {bar_color}; border-radius: 3px;"></div>
                </div>
            </div>
            """,
            unsafe_allow_html=True,
        )


def render_summary_drivers(notes: List[str], lego_set: LegoSet, pred: PredictionResult) -> None:
    """Affiche les facteurs déterminants d'explicabilité et la synthèse du modèle."""
    st.markdown(
        """
        <div style="display: flex; align-items: center; gap: 0.35rem; margin-bottom: 0.4rem;">
            <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.15rem;">psychology</span>
            <span style='font-size: 0.75rem; color: #475569; font-weight: 700; text-transform: uppercase;'>Facteurs Déterminants (Key Drivers) :</span>
        </div>
        """,
        unsafe_allow_html=True,
    )
    for note in notes:
        st.markdown(
            f"""
            <div style="background: #F8FAFC; border: 1px solid #E2E8F0; border-left-width: 4px; border-left-color: #0055BF; padding: 0.55rem 0.85rem; border-radius: 0 8px 8px 0; margin-bottom: 0.5rem; font-size: 0.82rem; color: #334155; line-height: 1.4;">
                {note}
            </div>
            """,
            unsafe_allow_html=True,
        )

    st.markdown(
        f"""
        <div style="background: #EFF6FF; border: 1px dashed #93C5FD; border-radius: 10px; padding: 0.75rem 0.95rem; margin-top: 0.85rem;">
            <div style="display: flex; align-items: center; gap: 0.35rem; margin-bottom: 0.2rem;">
                <span class="material-symbols-outlined" style="color: #0055BF; font-size: 1.15rem;">auto_awesome</span>
                <span style="font-size: 0.75rem; color: #0055BF; font-weight: 800; letter-spacing: 0.03em;">SYNTHÈSE DU MODÈLE :</span>
            </div>
            <p style="font-size: 0.82rem; color: #1E293B; margin: 0; line-height: 1.45;">
                Le set <strong>#{lego_set.set_id}</strong> présente une espérance de gain post-retrait calibrée à 
                <strong style="color: #0055BF; font-family: 'JetBrains Mono', monospace; font-size: 0.95rem;">+{pred.roi_predicted_pct}%</strong> à horizon 24 mois.
            </p>
        </div>
        """,
        unsafe_allow_html=True,
    )
