"""Génère le jeu de logos de Plisur (SVG), à partir d'une seule description de la scène.

Inspirations fournies par Guillaume : un médaillon rond, ciel de crépuscule rose et violet, lune, étoiles,
personnages encapuchonnés (image 1) ; la gestion de réseau, les nœuds et les liaisons (image 2).
Idée : le « gardien » encapuchonné se tient dans un trou de serrure de lumière (le pli gardé), et les étoiles forment
une constellation reliée, comme les partenaires d'un réseau d'échange. Redessiné le 23/12/2026 en gardien adulte, comme
l'illustration du gardien (`communication/gardien/`) ; le premier, plus enfantin, est dans l'historique git.
"""

import math
import os
import sys

import uharfbuzz as hb
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

SORTIE = sys.argv[1] if len(sys.argv) > 1 else "svg"
os.makedirs(SORTIE, exist_ok=True)

# --- Palette « Nuit de Plisur » -------------------------------------------------------------------------------
NUIT = "#1E1538"        # nuit profonde : textes, fonds sombres
CREPUSCULE = "#43297A"  # violet du ciel
LAVANDE = "#8E6CC9"
ROSE_AUBE = "#E991B8"
ROSE_CADRE = "#D06C8A"
LUNE = "#FFF4D6"        # lune, étoiles, textes sur fond sombre
MENTHE = "#78C2B1"      # colline
OR = "#F2C46D"          # fermoir-serrure
CAPE = "#3E2470"
VISAGE = "#F7D9E6"


# --- Texte converti en tracés (le logo ne dépend d'aucune police installée) -----------------------------------
def texte_en_trace(texte, police, taille, x, y, espacement=0.0):
    """Tracé SVG du texte, mis en forme par HarfBuzz (crénage compris), ligne de base en (x, y)."""
    donnees = open(police, "rb").read()
    face = hb.Face(donnees)
    font = hb.Font(face)
    tampon = hb.Buffer()
    tampon.add_str(texte)
    tampon.guess_segment_properties()
    hb.shape(font, tampon, {"kern": True, "liga": True})
    tt = TTFont(police)
    glyphes = tt.getGlyphSet()
    noms = tt.getGlyphOrder()
    echelle = taille / tt["head"].unitsPerEm
    plume = SVGPathPen(glyphes)
    avance = 0.0
    for info, pos in zip(tampon.glyph_infos, tampon.glyph_positions):
        nom = noms[info.codepoint]
        gx = x + (avance + pos.x_offset) * echelle
        transformee = TransformPen(plume, (echelle, 0, 0, -echelle, gx, y))
        glyphes[nom].draw(transformee)
        avance += pos.x_advance + espacement / echelle
    largeur = avance * echelle
    return plume.getCommands(), largeur


INTER_GRAS = "/usr/share/fonts/opentype/inter/InterDisplay-Bold.otf"
INTER_MOYEN = "/usr/share/fonts/opentype/inter/Inter-Medium.otf"


# --- Formes de base ----------------------------------------------------------------------------------------------
def etincelle(cx, cy, r, couleur=LUNE, opacite=1.0):
    """Étoile à quatre branches."""
    p = r * 0.28
    d = (f"M{cx},{cy - r} Q{cx + p},{cy - p} {cx + r},{cy} Q{cx + p},{cy + p} {cx},{cy + r} "
         f"Q{cx - p},{cy + p} {cx - r},{cy} Q{cx - p},{cy - p} {cx},{cy - r} Z")
    return f'<path d="{d}" fill="{couleur}" opacity="{opacite}"/>'


# Le gardien redessiné (23/12/2026) : une silhouette adulte encapuchonnée, debout dans un trou de serrure de lumière,
# le visage dans l'ombre, un fermoir d'or ; la lune et la constellation au-dessus des collines. Mêmes formes que
# l'illustration du gardien et la vidéo « De la V1 au gardien » ; la petite version garde la serrure et la silhouette.
CHEMIN_ARCHE = "M196 206 A60 60 0 1 1 316 206 L332 420 L180 420 Z"       # trou de serrure : tête ronde, fût évasé
CHEMIN_CAPUCHE = ("M256 168 C276 168 290 186 290 208 C290 226 286 238 282 246 L230 246 C226 238 222 226 222 208 "
                  "C222 186 236 168 256 168 Z")
CHEMIN_CAPE = ("M232 232 C222 266 216 300 212 336 C208 368 204 396 196 422 L316 422 C308 396 304 368 300 336 "
               "C296 300 290 266 280 232 Z")
CHEMIN_VISAGE = "M256 184 C270 184 277 197 277 212 C277 228 268 240 256 240 C244 240 235 228 235 212 C235 197 242 184 256 184 Z"


def defs(p):
    """Dégradés et découpes, préfixés par p pour pouvoir mettre plusieurs logos dans une même page."""
    return f"""<defs>
  <linearGradient id="{p}ciel" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="{NUIT}"/><stop offset=".45" stop-color="{CREPUSCULE}"/>
    <stop offset=".78" stop-color="#7A4F9E"/><stop offset="1" stop-color="{ROSE_AUBE}"/>
  </linearGradient>
  <radialGradient id="{p}halo" cx=".5" cy=".5" r=".5">
    <stop offset="0" stop-color="{LUNE}" stop-opacity=".55"/><stop offset="1" stop-color="{LUNE}" stop-opacity="0"/>
  </radialGradient>
  <linearGradient id="{p}lumiere" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#FFFBEF"/><stop offset=".6" stop-color="{LUNE}"/><stop offset="1" stop-color="#F3D9A8"/>
  </linearGradient>
  <linearGradient id="{p}cape" x1="0" y1="0" x2="1" y2="0">
    <stop offset="0" stop-color="#4A2C82"/><stop offset=".5" stop-color="{CHEMIN_CAPE}"/><stop offset="1" stop-color="#24143F"/>
  </linearGradient>
  <linearGradient id="{p}or" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#F8D78E"/><stop offset=".55" stop-color="{OR}"/><stop offset="1" stop-color="#B98532"/>
  </linearGradient>
  <mask id="{p}croissant"><rect width="512" height="512" fill="#fff"/><circle cx="386" cy="128" r="28" fill="#000"/></mask>
</defs>"""


def gardien(p):
    """La silhouette : cape évasée, capuche, visage dans l'ombre, plis, fermoir d'or."""
    plis = "".join(f'<path d="{d}" stroke="#1A0E33" stroke-opacity=".45" stroke-width="3" fill="none" stroke-linecap="round"/>'
                   for d in ["M242 256 C236 310 230 360 222 418", "M256 258 L256 420", "M270 256 C276 310 282 360 290 418"])
    return f"""<g>
  <path d="{CHEMIN_CAPE}" fill="url(#{p}cape)"/>{plis}
  <path d="{CHEMIN_CAPUCHE}" fill="url(#{p}cape)"/>
  <path d="{CHEMIN_VISAGE}" fill="#120A26"/>
  <circle cx="256" cy="262" r="7" fill="url(#{p}or)"/>
  <path d="M253 266 L259 266 L261 276 L251 276 Z" fill="url(#{p}or)"/>
</g>"""


def scene(p, details=True):
    """Ciel de crépuscule, lune, constellation, trou de serrure de lumière, collines, gardien, dans un carré de 512."""
    etoiles = "".join(etincelle(x, y, r) for x, y, r in [(84, 214, 9), (118, 158, 11), (166, 178, 8), (188, 116, 12)])
    points = "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{LUNE}" opacity="{o}"/>'
                     for x, y, r, o in [(310, 84, 2.2, .9), (430, 230, 2.6, .8), (88, 290, 2, .7),
                                        (338, 200, 1.8, .7), (280, 96, 1.6, .8), (452, 170, 1.8, .6)]) if details else ""
    return f"""<rect width="512" height="512" fill="url(#{p}ciel)"/>
<circle cx="372" cy="140" r="70" fill="url(#{p}halo)"/>
<circle cx="372" cy="140" r="32" fill="{LUNE}" mask="url(#{p}croissant)"/>
<path d="M84 214 L118 158 L166 178 L188 116" stroke="{LUNE}" stroke-opacity=".55" stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
{etoiles}{points}
<circle cx="256" cy="226" r="140" fill="url(#{p}halo)"/>
<path d="{CHEMIN_ARCHE}" fill="url(#{p}lumiere)"/>
<path d="M0 398 C110 352 200 372 256 384 C330 398 420 360 512 372 L512 512 L0 512 Z" fill="#3A2466"/>
<path d="M0 438 C120 404 200 412 256 418 C330 426 420 398 512 412 L512 512 L0 512 Z" fill="{NUIT}"/>
{gardien(p)}"""


def symbole(p="cs-", taille=512):
    """Le médaillon : anneau d'or, filet rose, scène découpée dans le disque."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{taille}" height="{taille}" role="img" aria-label="Plisur">
{defs(p)}
<clipPath id="{p}disque"><circle cx="256" cy="256" r="228"/></clipPath>
<circle cx="256" cy="256" r="252" fill="url(#{p}or)"/>
<circle cx="256" cy="256" r="236" fill="{NUIT}"/>
<circle cx="256" cy="256" r="232" fill="none" stroke="{ROSE_CADRE}" stroke-width="4"/>
<g clip-path="url(#{p}disque)">{scene(p)}</g>
</svg>"""


def icone_app(p="ci-", taille=1024):
    """Icône d'application : la scène plein cadre, carré aux coins arrondis, le gardien un peu plus grand."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{taille}" height="{taille}" role="img" aria-label="Plisur">
{defs(p)}
<clipPath id="{p}carre"><rect width="512" height="512" rx="112"/></clipPath>
<g clip-path="url(#{p}carre)"><g transform="translate(256 300) scale(1.14) translate(-256 -300)">{scene(p)}</g></g>
<rect x="6" y="6" width="500" height="500" rx="108" fill="none" stroke="url(#{p}or)" stroke-width="12"/>
</svg>"""


def favicon(taille=64):
    """32 à 64 px : anneau d'or, nuit, serrure de lumière et silhouette sombre, lune ; rien de plus fin que 2 px."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="{taille}" height="{taille}" role="img" aria-label="Plisur">
<defs><linearGradient id="cf-ciel" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="{NUIT}"/><stop offset=".7" stop-color="{CREPUSCULE}"/><stop offset="1" stop-color="#7A4F9E"/></linearGradient>
<mask id="cf-croissant"><rect width="64" height="64" fill="#fff"/><circle cx="50.6" cy="13.4" r="4.4" fill="#000"/></mask></defs>
<circle cx="32" cy="32" r="31.5" fill="{OR}"/>
<circle cx="32" cy="32" r="28" fill="url(#cf-ciel)"/>
<circle cx="48.4" cy="16" r="5" fill="{LUNE}" mask="url(#cf-croissant)"/>
<path d="M24 25 A8 8 0 1 1 40 25 L42.5 55 L21.5 55 Z" fill="{LUNE}"/>
<path d="M32 19.2 C35 19.2 36.8 21.6 36.8 24.6 C36.8 26.4 36.3 27.8 35.8 28.8 C37 35 38 44 39.5 55 L24.5 55 C26 44 27 35 28.2 28.8 C27.7 27.8 27.2 26.4 27.2 24.6 C27.2 21.6 29 19.2 32 19.2 Z" fill="{CAPE}"/>
<ellipse cx="32" cy="24.8" rx="2.9" ry="3.5" fill="#120A26"/>
<circle cx="32" cy="31.6" r="1.5" fill="{OR}"/>
</svg>"""


def favicon_16(taille=16):
    """16 px : l'anneau, la serrure de lumière, la silhouette ; chaque forme au moins 2 px."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="{taille}" height="{taille}" role="img" aria-label="Plisur">
<circle cx="8" cy="8" r="8" fill="{OR}"/><circle cx="8" cy="8" r="6.6" fill="{NUIT}"/>
<path d="M5 6 A3 3 0 1 1 11 6 L11.8 14.4 L4.2 14.4 Z" fill="{LUNE}"/>
<path d="M8 4.1 C9 4.1 9.5 4.9 9.5 5.8 C9.5 6.4 9.3 6.8 9.1 7.1 L9.7 14.4 L6.3 14.4 L6.9 7.1 C6.7 6.8 6.5 6.4 6.5 5.8 C6.5 4.9 7 4.1 8 4.1 Z" fill="{CAPE}"/>
</svg>"""


def mono(couleur, p="cm-", taille=512):
    """Une seule couleur (impression, gravure, tampon) : anneau, serrure ajourée, silhouette, lune, constellation."""
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="{taille}" height="{taille}" role="img" aria-label="Plisur">
<defs><mask id="{p}croissant"><rect width="512" height="512" fill="#fff"/><circle cx="386" cy="128" r="28" fill="#000"/></mask>
<mask id="{p}visage"><rect width="512" height="512" fill="#fff"/><path d="{CHEMIN_VISAGE}" fill="#000"/></mask></defs>
<g fill="{couleur}">
<path d="M256 4a252 252 0 1 0 0.01 0Z M256 28a228 228 0 1 1 -0.01 0Z" fill-rule="evenodd"/>
<circle cx="372" cy="140" r="32" mask="url(#{p}croissant)"/>
<path d="M84 214 L118 158 L166 178 L188 116" stroke="{couleur}" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/>
{''.join(etincelle(x, y, r, couleur) for x, y, r in [(84, 214, 10), (118, 158, 12), (166, 178, 9), (188, 116, 13)])}
<path d="M60 420 C150 396 210 408 256 414 C320 422 400 400 452 408" stroke="{couleur}" stroke-width="8" fill="none" stroke-linecap="round"/>
<path d="{CHEMIN_ARCHE}" fill="none" stroke="{couleur}" stroke-width="8" stroke-linejoin="round"/>
<g mask="url(#{p}visage)"><path d="{CHEMIN_CAPE}"/><path d="{CHEMIN_CAPUCHE}"/></g>
</g></svg>"""


def horizontal(sombre, p):
    """Symbole + nom + accroche. Fond transparent ; « sombre » = textes clairs, pour fond foncé."""
    texte = LUNE if sombre else NUIT
    accroche = "#E7C8EE" if sombre else "#6B4E9B"
    nom, largeur_nom = texte_en_trace("Plisur", INTER_GRAS, 190, 480, 236, espacement=-2)
    sous, largeur_sous = texte_en_trace("Transfert de fichiers chiffré · post-quantique", INTER_MOYEN, 40, 486, 316)
    largeur = int(max(480 + largeur_nom, 486 + largeur_sous) + 40)
    corps = symbole(p).split("\n", 1)[1].rsplit("</svg>", 1)[0]
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {largeur} 420" width="{largeur}" height="420" role="img" aria-label="Plisur, transfert de fichiers chiffré, post-quantique">
<g transform="translate(20 20) scale(0.75)">{corps}</g>
<path d="{nom}" fill="{texte}"/>
<path d="{sous}" fill="{accroche}"/>
</svg>"""


def horizontal_court(sombre):
    """Version courte pour les petites hauteurs (barre de navigation, 32 à 64 px de haut) : symbole favicon et nom,
    sans accroche ; à 44 px de haut, une accroche ferait 4 px et ne se lirait pas."""
    texte = LUNE if sombre else NUIT
    nom, largeur_nom = texte_en_trace("Plisur", INTER_GRAS, 44, 76, 47, espacement=-0.5)
    largeur = int(76 + largeur_nom + 4)
    corps = favicon().split("\n", 1)[1].rsplit("</svg>", 1)[0]
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {largeur} 64" width="{largeur}" height="64" role="img" aria-label="Plisur">
{corps}
<path d="{nom}" fill="{texte}"/>
</svg>"""


def banniere():
    """Bannière GitHub (aperçu social 1280×640). Elle s'affiche souvent sur toute la largeur d'un téléphone (6 cm
    environ) : aucun texte sous 40 px, pour qu'une capitale couvre au moins 16 minutes d'arc à 30 cm."""
    nom, _ = texte_en_trace("Plisur", INTER_GRAS, 176, 590, 250, espacement=-2)
    sous = []
    for k, ligne in enumerate(["Le serveur SFTP qui ne", "garde rien en clair."]):
        tr, lg = texte_en_trace(ligne, INTER_MOYEN, 50, 596, 336 + k * 62)
        assert 596 + lg <= 1240, (ligne, lg)
        sous.append(tr)
    puces = [("Post-quantique", 596, 506), ("Logiciel libre", 596, 580)]
    textes_puces = ""
    for t, x, y in puces:
        tr, lg = texte_en_trace(t, INTER_MOYEN, 40, x + 50, y)
        assert x + lg + 76 <= 1240, (t, lg)
        textes_puces += (f'<rect x="{x}" y="{y - 44}" width="{lg + 76}" height="60" rx="30" fill="#ffffff" fill-opacity=".08" stroke="#E7C8EE" stroke-opacity=".35"/>'
                         f'{etincelle(x + 26, y - 14, 11, OR)}<path d="{tr}" fill="#F6E9F2"/>')
    corps = symbole("cb-").split("\n", 1)[1].rsplit("</svg>", 1)[0]
    reseau = ('<path d="M60 80 L150 52 L250 74 M1180 80 L1100 150 L1210 200" '
              'stroke="#FFF4D6" stroke-opacity=".18" stroke-width="2" fill="none"/>'
              + "".join(etincelle(x, y, r, LUNE, .5) for x, y, r in
                        [(60, 80, 6), (150, 52, 7), (250, 74, 5), (1180, 80, 6),
                         (1100, 150, 5), (1210, 200, 7), (560, 610, 4), (1240, 610, 5)]))
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 640" width="1280" height="640" role="img" aria-label="Plisur, le serveur SFTP qui ne garde rien en clair">
<defs><linearGradient id="bn-fond" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="{NUIT}"/><stop offset=".6" stop-color="#2E1D59"/><stop offset="1" stop-color="#5A3687"/></linearGradient>
<radialGradient id="bn-lueur" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="{ROSE_AUBE}" stop-opacity=".35"/><stop offset="1" stop-color="{ROSE_AUBE}" stop-opacity="0"/></radialGradient></defs>
<rect width="1280" height="640" fill="url(#bn-fond)"/>
<circle cx="310" cy="320" r="320" fill="url(#bn-lueur)"/>
{reseau}
<g transform="translate(60 90) scale(0.9)">{corps}</g>
<path d="{nom}" fill="{LUNE}"/>{''.join(f'<path d="{t}" fill="#E7C8EE"/>' for t in sous)}
{textes_puces}
</svg>"""


fichiers = {
    "plisur_symbole.svg": symbole(),
    "plisur_icone_app.svg": icone_app(),
    "plisur_favicon.svg": favicon(),
    "plisur_favicon_16.svg": favicon_16(),
    "plisur_mono_nuit.svg": mono(NUIT),
    "plisur_mono_blanc.svg": mono("#FFFFFF", p="cw-"),
    "plisur_horizontal_clair.svg": horizontal(False, "hc-"),
    "plisur_horizontal_sombre.svg": horizontal(True, "hs-"),
    "plisur_banniere_github.svg": banniere(),
    "plisur_nom_clair.svg": horizontal_court(False),
    "plisur_nom_sombre.svg": horizontal_court(True),
}
for nom, contenu in fichiers.items():
    with open(os.path.join(SORTIE, nom), "w", encoding="utf-8") as f:
        f.write(contenu)
print("\n".join(sorted(fichiers)))
