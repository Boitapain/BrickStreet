"""
Application configuration, theme tokens, and custom styling for BrickVest.
Thème clair moderne avec la palette officielle LEGO classique (Rouge, Jaune, Bleu, Blanc)
et intégration des Google Material Icons.
"""

# ==============================================================================
# PALETTE DE COULEURS OFFICIELLES LEGO CLASSIQUE
# ==============================================================================
COLOR_LEGO_RED = "#D11013"        # Rouge LEGO iconique
COLOR_LEGO_YELLOW = "#F5CD2F"     # Jaune LEGO classique
COLOR_LEGO_BLUE = "#0055BF"       # Bleu LEGO classique
COLOR_LEGO_GREEN = "#10B981"      # Vert pour ROI élevé
COLOR_LEGO_DARK = "#0F172A"       # Texte sombre principal
COLOR_BG_LIGHT = "#F8FAFC"        # Fond de page clair perle
COLOR_CARD_BG = "#FFFFFF"         # Fond des cartes blanc pur
COLOR_BORDER = "#E2E8F0"          # Bordure douce
COLOR_MUTED = "#64748B"           # Texte secondaire

COLOR_PRIMARY = COLOR_LEGO_BLUE
COLOR_SUCCESS = COLOR_LEGO_GREEN
COLOR_WARNING = "#D97706"         # Ambre chaud lisible sur blanc
COLOR_DANGER = COLOR_LEGO_RED

STATUS_COLORS = {
    "Actif": COLOR_SUCCESS,
    "Fin imminente": COLOR_WARNING,
    "Retiré": COLOR_DANGER,
}

# ==============================================================================
# CSS CUSTOM POUR THÈME CLAIR LEGO CLASSIC & GOOGLE MATERIAL ICONS
# ==============================================================================
CUSTOM_CSS = """
<style>
    @import url('https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;600;700&family=Plus+Jakarta+Sans:wght@400;500;600;700;800;900&display=swap');
    @import url('https://fonts.googleapis.com/css2?family=Material+Symbols+Outlined:opsz,wght,FILL,GRAD@20..48,100..700,0..1,-50..200');

    html, body, [class*="css"] {
        font-family: 'Plus Jakarta Sans', -apple-system, BlinkMacSystemFont, sans-serif;
    }

    /* Google Material Symbols Outlined Utility */
    .material-symbols-outlined {
        font-family: 'Material Symbols Outlined' !important;
        font-weight: 600 !important;
        font-style: normal;
        font-size: 1.35rem;
        line-height: 1;
        letter-spacing: normal;
        text-transform: none;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        vertical-align: -0.18em;
        white-space: nowrap;
        word-wrap: normal;
        direction: ltr;
        -webkit-font-smoothing: antialiased;
    }

    /* Masquer la toolbar native Streamlit (Deploy, menu burger 3 points, etc.) */
    header[data-testid="stHeader"],
    div[data-testid="stToolbar"],
    .stAppToolbar,
    [data-testid="stAppToolbar"] {
        display: none !important;
        visibility: hidden !important;
        height: 0px !important;
        min-height: 0px !important;
        padding: 0 !important;
        margin: 0 !important;
    }

    /* Supprimer le grand espace vide au sommet de la page */
    .block-container {
        padding-top: 1.5rem !important;
        padding-bottom: 2rem !important;
        padding-left: 2rem !important;
        padding-right: 2rem !important;
    }

    /* Arrière-plan global clair */
    .stApp {
        background-color: #F8FAFC;
        color: #0F172A;
    }

    /* Liseré haut tricolore LEGO */
    .stApp::before {
        content: "";
        position: fixed;
        top: 0;
        left: 0;
        right: 0;
        height: 5px;
        background: linear-gradient(90deg, #D11013 0%, #D11013 33.3%, #F5CD2F 33.3%, #F5CD2F 66.6%, #0055BF 66.6%, #0055BF 100%);
        z-index: 999999;
    }

    /* Header Branding Lumineux */
    .brand-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 1.25rem 1.75rem;
        margin-bottom: 1.5rem;
        background: #FFFFFF;
        border: 1px solid #E2E8F0;
        border-radius: 16px;
        box-shadow: 0 4px 20px -2px rgba(15, 23, 42, 0.05), 0 2px 6px -1px rgba(15, 23, 42, 0.02);
        position: relative;
        overflow: hidden;
    }
    .brand-header::before {
        content: "";
        position: absolute;
        top: 0;
        left: 0;
        bottom: 0;
        width: 6px;
        background: linear-gradient(180deg, #D11013 0%, #F5CD2F 50%, #0055BF 100%);
    }
    .brand-title {
        font-size: 1.75rem;
        font-weight: 900;
        letter-spacing: -0.04em;
        color: #0F172A;
        margin: 0;
        display: flex;
        align-items: center;
        gap: 0.6rem;
    }
    .brand-title span.brick-red { color: #D11013; }
    .brand-title span.brick-yellow { color: #EAB308; }
    .brand-title span.brick-blue { color: #0055BF; }

    .brand-subtitle {
        font-size: 0.88rem;
        color: #64748B;
        font-weight: 500;
        margin-top: 0.25rem;
    }
    .brand-badge {
        background: #EFF6FF;
        color: #0055BF;
        border: 1px solid #BFDBFE;
        font-size: 0.75rem;
        font-weight: 700;
        padding: 0.45rem 0.9rem;
        border-radius: 9999px;
        font-family: 'JetBrains Mono', monospace;
        letter-spacing: 0.03em;
        display: inline-flex;
        align-items: center;
        gap: 0.4rem;
    }

    /* Cartes Métriques Blanches Épurées avec hauteur uniforme garantie */
    div[data-testid="stMetric"] {
        background: #FFFFFF !important;
        border: 1px solid #E2E8F0 !important;
        border-radius: 14px !important;
        padding: 1.15rem 1.35rem !important;
        box-shadow: 0 4px 15px -2px rgba(15, 23, 42, 0.04), 0 2px 4px -1px rgba(15, 23, 42, 0.02) !important;
        transition: all 0.2s ease-in-out !important;
        min-height: 132px !important;
        display: flex !important;
        flex-direction: column !important;
        justify-content: space-between !important;
    }
    div[data-testid="stMetric"]:hover {
        border-color: #0055BF !important;
        box-shadow: 0 10px 25px -4px rgba(0, 85, 191, 0.08), 0 4px 8px -2px rgba(0, 85, 191, 0.04) !important;
        transform: translateY(-2px);
    }
    div[data-testid="stMetricLabel"] {
        color: #64748B !important;
        font-size: 0.78rem !important;
        font-weight: 700 !important;
        text-transform: uppercase;
        letter-spacing: 0.06em;
    }
    div[data-testid="stMetricValue"] {
        color: #0F172A !important;
        font-family: 'JetBrains Mono', monospace !important;
        font-weight: 800 !important;
        font-size: 1.65rem !important;
    }

    /* Cartes Conteneurs Blanches */
    .glass-card {
        background: #FFFFFF;
        border: 1px solid #E2E8F0;
        border-radius: 14px;
        padding: 1.35rem 1.5rem;
        margin-bottom: 1.25rem;
        box-shadow: 0 4px 15px -2px rgba(15, 23, 42, 0.04), 0 2px 4px -1px rgba(15, 23, 42, 0.02);
    }
    .card-header-title {
        font-size: 1.05rem;
        font-weight: 800;
        color: #0F172A;
        display: flex;
        align-items: center;
        gap: 0.5rem;
        margin-bottom: 0.75rem;
    }

    /* Mini Fiche Spécifications */
    .spec-item {
        background: #F8FAFC;
        border: 1px solid #E2E8F0;
        border-radius: 10px;
        padding: 0.5rem 0.85rem;
        text-align: center;
    }
    .spec-label {
        font-size: 0.68rem;
        color: #64748B;
        text-transform: uppercase;
        font-weight: 700;
        letter-spacing: 0.05em;
    }
    .spec-val {
        font-size: 0.95rem;
        color: #0F172A;
        font-weight: 800;
        font-family: 'JetBrains Mono', monospace;
    }

    /* Badges de Statut (ne se brise jamais sur deux lignes) */
    .status-pill {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        padding: 0.35rem 0.85rem;
        border-radius: 9999px;
        font-size: 0.78rem;
        font-weight: 800;
        letter-spacing: 0.02em;
        white-space: nowrap !important;
        flex-shrink: 0 !important;
    }

    /* Masquer complètement la barre latérale Streamlit */
    section[data-testid="stSidebar"],
    div[data-testid="collapsedControl"] {
        display: none !important;
    }

    /* Barre de recherche blanche style Google avec icône Material pour Streamlit 1.64 */
    div[data-testid="stSelectbox"] div:has(> input),
    div[data-testid="stSelectbox"] [class*="e1fp86qc0"],
    div[data-testid="stSelectbox"] > div:last-child > div > div,
    div[data-testid="stSelectbox"] div[data-baseweb="select"] > div,
    .stSelectbox div:has(> input) {
        background-color: #FFFFFF !important;
        border: 2px solid #0055BF !important;
        border-radius: 9999px !important;
        color: #0F172A !important;
        font-weight: 600 !important;
        height: 56px !important;
        min-height: 56px !important;
        max-height: 56px !important;
        box-shadow: 0 6px 20px -2px rgba(0, 85, 191, 0.15), 0 2px 6px -1px rgba(0, 0, 0, 0.04) !important;
        transition: all 0.2s ease-in-out !important;
        display: flex !important;
        align-items: center !important;
        background-image: url('data:image/svg+xml;utf8,<svg xmlns="http://www.w3.org/2000/svg" height="24px" viewBox="0 -960 960 960" width="24px" fill="%230055BF"><path d="M784-120 532-372q-30 24-69 38t-83 14q-109 0-184.5-75.5T120-580q0-109 75.5-184.5T380-840q109 0 184.5 75.5T640-580q0 44-14 83t-38 69l252 252-56 56ZM380-400q75 0 127.5-52.5T560-580q0-75-52.5-127.5T380-760q-75 0-127.5 52.5T200-580q0 75 52.5 127.5T380-400Z"/></svg>') !important;
        background-repeat: no-repeat !important;
        background-position: 18px center !important;
        background-size: 24px 24px !important;
        padding-left: 52px !important;
        padding-right: 14px !important;
        box-sizing: border-box !important;
    }

    div[data-testid="stSelectbox"] div:has(> input):hover,
    div[data-testid="stSelectbox"] [class*="e1fp86qc0"]:hover,
    .stSelectbox div:has(> input):hover {
        border-color: #003F8A !important;
        box-shadow: 0 8px 26px -2px rgba(0, 85, 191, 0.25) !important;
    }

    div[data-testid="stSelectbox"] div:has(> input)[data-focus-within],
    div[data-testid="stSelectbox"] [class*="e1fp86qc0"][data-focus-within],
    .stSelectbox div:has(> input)[data-focus-within] {
        border-color: #0055BF !important;
        box-shadow: 0 0 0 4px rgba(0, 85, 191, 0.22), 0 8px 28px -2px rgba(0, 85, 191, 0.25) !important;
    }

    div[data-testid="stSelectbox"] input {
        font-size: 1.05rem !important;
        font-weight: 600 !important;
        color: #0F172A !important;
        background: transparent !important;
        border: none !important;
        outline: none !important;
    }

    div[data-testid="stSelectbox"] input::placeholder {
        color: #64748B !important;
        font-size: 0.95rem !important;
        font-weight: 500 !important;
    }

    /* Style du menu déroulant (dropdown) */
    div[data-testid="stSelectboxVirtualDropdown"] {
        border-radius: 16px !important;
        box-shadow: 0 16px 40px -4px rgba(15, 23, 42, 0.16) !important;
        border: 1px solid #CBD5E1 !important;
        background-color: #FFFFFF !important;
        overflow: hidden !important;
        margin-top: 6px !important;
    }

    /* Cartes Lignes Produits Top Gainers / Losers (Clic intégrale & Hover élégant) */
    .trend-card-wrapper,
    .trend-card-row {
        position: relative !important;
        display: flex !important;
        align-items: center !important;
        justify-content: space-between !important;
        gap: 0.85rem !important;
        background: #FFFFFF !important;
        border: 1px solid #E2E8F0 !important;
        border-radius: 12px !important;
        padding: 0.75rem 1.15rem !important;
        margin-bottom: 0.65rem !important;
        text-decoration: none !important;
        color: inherit !important;
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.03) !important;
        transition: all 0.2s cubic-bezier(0.16, 1, 0.3, 1) !important;
        cursor: pointer !important;
        overflow: hidden !important;
    }
    .trend-card-wrapper:hover,
    .trend-card-row:hover {
        background: #FFFFFF !important;
        border-color: #0055BF !important;
        transform: translateY(-2px) !important;
        box-shadow: 0 8px 24px -2px rgba(0, 85, 191, 0.14), 0 3px 6px -2px rgba(0, 0, 0, 0.04) !important;
    }
    .trend-card-wrapper:hover .trend-set-title,
    .trend-card-row:hover .trend-set-title {
        color: #0055BF !important;
    }
    .trend-card-wrapper:hover .trend-arrow,
    .trend-card-row:hover .trend-arrow {
        color: #0055BF !important;
        transform: translateX(4px) !important;
    }
    .trend-card-overlay {
        position: absolute !important;
        top: 0 !important;
        left: 0 !important;
        right: 0 !important;
        bottom: 0 !important;
        width: 100% !important;
        height: 100% !important;
        z-index: 5 !important;
        cursor: pointer !important;
        background: transparent !important;
        text-decoration: none !important;
    }
    .trend-rank {
        font-size: 1.05rem !important;
        font-weight: 900 !important;
        color: #94A3B8 !important;
        font-family: 'JetBrains Mono', monospace !important;
        min-width: 28px !important;
        text-align: center !important;
        flex-shrink: 0 !important;
    }
    .trend-img-box {
        width: 52px !important;
        height: 46px !important;
        display: flex !important;
        align-items: center !important;
        justify-content: center !important;
        background: #FFFFFF !important;
        border: 1px solid #E2E8F0 !important;
        border-radius: 8px !important;
        padding: 2px !important;
        box-shadow: 0 1px 2px rgba(0, 0, 0, 0.03) !important;
        flex-shrink: 0 !important;
    }
    .trend-img-box img {
        max-width: 100% !important;
        max-height: 100% !important;
        object-fit: contain !important;
    }
    .trend-info {
        flex: 1 1 0% !important;
        min-width: 0 !important;
        display: flex !important;
        flex-direction: column !important;
        justify-content: center !important;
    }
    .trend-set-title {
        font-size: 0.92rem !important;
        font-weight: 800 !important;
        color: #0F172A !important;
        white-space: nowrap !important;
        overflow: hidden !important;
        text-overflow: ellipsis !important;
        transition: color 0.15s ease !important;
        line-height: 1.25 !important;
    }
    .trend-meta {
        display: flex !important;
        align-items: center !important;
        gap: 0.35rem !important;
        margin-top: 0.2rem !important;
        font-size: 0.72rem !important;
        color: #64748B !important;
    }
    .trend-set-id {
        font-weight: 800 !important;
        font-family: 'JetBrains Mono', monospace !important;
        color: #0055BF !important;
    }
    .trend-stats {
        display: flex !important;
        align-items: center !important;
        gap: 0.65rem !important;
        flex-shrink: 0 !important;
    }
    .trend-price {
        font-size: 0.95rem !important;
        font-weight: 800 !important;
        font-family: 'JetBrains Mono', monospace !important;
        color: #0F172A !important;
        white-space: nowrap !important;
    }
    .trend-badge {
        font-size: 0.74rem !important;
        font-weight: 800 !important;
        border-radius: 6px !important;
        padding: 0.18rem 0.45rem !important;
        display: inline-flex !important;
        align-items: center !important;
        gap: 0.15rem !important;
        white-space: nowrap !important;
    }
    .trend-badge-positive {
        color: #16A34A !important;
        background: #F0FDF4 !important;
        border: 1px solid #BBF7D0 !important;
    }
    .trend-badge-negative {
        color: #DC2626 !important;
        background: #FEF2F2 !important;
        border: 1px solid #FECACA !important;
    }
    .trend-arrow {
        color: #CBD5E1 !important;
        font-size: 1.25rem !important;
        transition: all 0.2s ease !important;
        flex-shrink: 0 !important;
    }

    /* Breadcrumb navigation en haut de fiche set */
    .analysis-breadcrumb-bar {
        display: flex !important;
        align-items: center !important;
        gap: 0.5rem !important;
        font-size: 0.88rem !important;
        font-weight: 600 !important;
        color: #64748B !important;
        margin-bottom: 1.1rem !important;
        flex-wrap: wrap !important;
    }
    .breadcrumb-back-link {
        display: inline-flex !important;
        align-items: center !important;
        gap: 0.35rem !important;
        color: #0055BF !important;
        text-decoration: none !important;
        font-weight: 700 !important;
        padding: 0.35rem 0.75rem !important;
        background: #EFF6FF !important;
        border: 1px solid #DBEAFE !important;
        border-radius: 8px !important;
        transition: all 0.15s ease !important;
    }
    .breadcrumb-back-link:hover {
        background: #DBEAFE !important;
        color: #00449E !important;
        transform: translateX(-2px) !important;
    }
    .breadcrumb-separator {
        color: #CBD5E1 !important;
        font-size: 0.85rem !important;
        margin: 0 0.15rem !important;
    }
    .breadcrumb-theme {
        color: #64748B !important;
        font-weight: 600 !important;
    }
    .breadcrumb-current {
        color: #0F172A !important;
        font-weight: 800 !important;
    }
</style>
"""
