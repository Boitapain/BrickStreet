"""
Barre de navigation supérieure moderne (Top Navbar) pour BrickVest.
Remplace avantageusement la sidebar pour offrir une interface plein écran de type terminal SaaS.
"""

import streamlit as st


def render_top_navbar() -> None:
    """Affiche la barre de navigation supérieure avec le logo et les onglets de pages."""
    current_page = st.session_state.get("current_page", "Home")

    col_logo, col_links = st.columns([5.5, 4.5], vertical_alignment="center")

    with col_logo:
        st.markdown(
            """
            <div style="display: flex; align-items: center; gap: 0.65rem; padding: 0.2rem 0;">
                <span class="material-symbols-outlined" style="color: #0055BF; font-size: 2.1rem;">token</span>
                <div>
                    <div style="font-size: 1.4rem; font-weight: 900; color: #0F172A; letter-spacing: -0.02em; line-height: 1;">
                        BRICK<span style="color:#D11013;">V</span><span style="color:#F5CD2F;">E</span><span style="color:#0055BF;">ST</span>
                    </div>
                    <div style="font-size: 0.72rem; color: #64748B; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; margin-top: 0.15rem;">
                        LEGO Secondary Market Intelligence
                    </div>
                </div>
            </div>
            """,
            unsafe_allow_html=True,
        )

    with col_links:
        t1, t2, t3 = st.columns(3)

        with t1:
            is_active = current_page == "Home"
            btn_type = "primary" if is_active else "secondary"
            if st.button("Accueil", key="nav_top_home", type=btn_type, width="stretch"):
                st.session_state.current_page = "Home"
                st.rerun()

        with t2:
            is_active = current_page == "Analyse"
            btn_type = "primary" if is_active else "secondary"
            if st.button("Fiche d'un Set", key="nav_top_analyse", type=btn_type, width="stretch"):
                st.session_state.current_page = "Analyse"
                st.rerun()

        with t3:
            is_active = current_page == "Screener"
            btn_type = "primary" if is_active else "secondary"
            if st.button("Market Screener", key="nav_top_screener", type=btn_type, width="stretch"):
                st.session_state.current_page = "Screener"
                st.rerun()

    st.markdown("<hr style='border: none; border-top: 1px solid #E2E8F0; margin: 0.7rem 0 1.25rem 0;' />", unsafe_allow_html=True)
