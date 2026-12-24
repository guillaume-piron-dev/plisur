# Montage de la vidéo Plisur (1920 x 1080, 30 i/s, 41 s), entièrement en 2D, à partir de l'illustration du gardien
# (série « Gardien », ../gardien/lisez_moi.md). Aucune 3D, aucun GPU : quelques minutes sur deux cœurs.
#
#   python3 montage.py <dossier de sortie> [--images 12,300,...]
#
# Écrit scene_un.mp4 ... scene_cinq.mp4 et scenes.txt dans le dossier de sortie ; puis, depuis ce dossier :
#   python3 <ce dossier>/son.py son.wav
#   ffmpeg -f concat -safe 0 -i scenes.txt -c copy muet.mp4
#   ffmpeg -i muet.mp4 -i son.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -shortest plisur_video_40s.mp4
# La bande son (son.py) est calée sur les mêmes instants : constellation (cinq notes), arrivées des fichiers dans le
# fermoir (17,63 s ; 21,13 s ; 22,47 s), terminal, nom. Avec --images, écrit seulement ces images (numéros globaux,
# à partir de 0) en PNG, pour vérifier avant d'encoder.
import copy
import os
import subprocess
import sys

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ICI = os.path.dirname(os.path.abspath(__file__))
ILLUSTRATION = os.path.join(ICI, "..", "gardien", "gardien_rendu.webp")
W, H, FPS = 1920, 1080, 30
NUIT = (9, 11, 40)  # le fond de l'illustration, mesuré dans ses coins (RVB)
CREME, OR, LAVANDE, ROSE, GRIS = "#FFF4D6", "#E3C68E", "#C7BCDD", "#E991B8", "#9C97B8"
POLICES = "/usr/share/fonts/opentype/inter/"
# Lisibilité : la vidéo se regarde surtout sur un téléphone (LinkedIn, réseaux), où 1920 px font environ 6,4 cm. Pour
# qu'une capitale couvre au moins 16 minutes d'arc à 30 cm, aucun texte n'a moins de 58 px (marque/lisez_moi.md,
# « Lisibilité ») ; bloc() le vérifie. montage_vertical.py, en 1080 de large, abaisse ce minimum.
MIN_TEXTE = 58
TITRE = ImageFont.truetype(POLICES + "InterDisplay-Bold.otf", 76)
SOUS = ImageFont.truetype(POLICES + "Inter-Medium.otf", 62)
PETIT = ImageFont.truetype(POLICES + "Inter-Medium.otf", 58)
TAILLE_MONO = 58
MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
MONO_B = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
DUREES = {"un": 180, "deux": 195, "trois": 360, "quatre": 255, "cinq": 240}
ORDRE = ["un", "deux", "trois", "quatre", "cinq"]

# Repères dans l'illustration (pixels de gardien_rendu.webp, 1408 x 1760)
CENTRE, RAYON = (705, 775), 570      # le médaillon, anneau d'or compris
ETOILES = [(449, 387), (406, 450), (332, 495), (422, 577), (395, 645)]  # la constellation, dans l'ordre de ses liens
FERMOIR = (704, 560)                 # le fermoir-serrure sur la cape du gardien


# ------------------------------------------------------------------ outils
def lisse(t):
    t = min(max(t, 0.0), 1.0)
    return t * t * (3 - 2 * t)


def mel(a, b, k):
    return tuple(x + (y - x) * k for x, y in zip(a, b)) if isinstance(a, tuple) else a + (b - a) * k


def bgr(hexa):
    h = hexa.lstrip("#")
    return (int(h[4:6], 16), int(h[2:4], 16), int(h[0:2], 16))


def bloc(lignes, largeur_max=820, ombre=True):
    """Texte en RGBA, avec une ombre douce pour rester lisible sur l'image. lignes : [(texte, police, couleur, espace)]"""
    d0 = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    rangs = []
    for texte, police, couleur, espace in lignes:
        assert police.size >= MIN_TEXTE, f"« {texte} » en {police.size} px : illisible sur un téléphone (minimum {MIN_TEXTE})"
        mots, ligne = texte.split(" "), ""
        for m in mots:
            essai = (ligne + " " + m).strip()
            if d0.textlength(essai, font=police) > largeur_max and ligne:
                rangs.append((ligne, police, couleur, 0))
                ligne = m
            else:
                ligne = essai
        rangs.append((ligne, police, couleur, espace))
    hauteurs = [int(p.size * 1.22) + e for _, p, _, e in rangs]
    larg = int(max(d0.textlength(t, font=p) for t, p, _, _ in rangs)) + 60
    haut = sum(hauteurs) + 60
    im = Image.new("RGBA", (larg, haut), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    y = 30
    for (t, p, c, _), h in zip(rangs, hauteurs):
        d.text((30, y), t, font=p, fill=c)
        y += h
    if ombre:
        a = im.split()[3].filter(ImageFilter.GaussianBlur(14))
        fond = Image.new("RGBA", im.size, NUIT + (0,))
        fond.putalpha(a.point(lambda v: int(v * 0.8)))
        fond.alpha_composite(im)
        im = fond
    return np.array(im)  # RGBA


def poser(img, rgba, x, y, opacite=1.0):
    """Pose un bloc RGBA sur l'image BGR, en place, sur sa seule zone."""
    if opacite <= 0:
        return
    h, w = rgba.shape[:2]
    x0, y0, x1, y1 = max(x, 0), max(y, 0), min(x + w, W), min(y + h, H)
    if x1 <= x0 or y1 <= y0:
        return
    zone = rgba[y0 - y:y1 - y, x0 - x:x1 - x]
    a = (zone[:, :, 3:4].astype(np.float32) / 255.0) * opacite
    src = zone[:, :, 2::-1].astype(np.float32)
    dst = img[y0:y1, x0:x1].astype(np.float32)
    img[y0:y1, x0:x1] = (src * a + dst * (1 - a)).astype(np.uint8)


def apparition(t, entree, sortie, fondu=14):
    """Opacité d'un titre visible de l'image d'entrée à l'image de sortie, avec fondus."""
    return lisse((t - entree) / fondu) * (1 - lisse((t - (sortie - fondu)) / fondu))


def halo(img, seuil=205, force=0.75):
    petit = cv2.resize(img, (W // 4, H // 4), interpolation=cv2.INTER_AREA)
    lum = cv2.cvtColor(petit, cv2.COLOR_BGR2GRAY)
    masque = np.clip((lum.astype(np.int16) - seuil) * 5, 0, 255).astype(np.uint8)
    vif = cv2.bitwise_and(petit, petit, mask=masque)
    g = cv2.addWeighted(cv2.GaussianBlur(vif, (0, 0), 4), 0.7, cv2.GaussianBlur(vif, (0, 0), 14), 0.8, 0)
    return cv2.addWeighted(img, 1.0, cv2.resize(g, (W, H), interpolation=cv2.INTER_LINEAR), force, 0)


def fondu_nuit(img, a):
    if a <= 0:
        return img
    nuit = np.empty_like(img)
    nuit[:] = NUIT[::-1]
    return cv2.addWeighted(img, 1 - a, nuit, a, 0)


def entree_sortie(img, t, n, f=9):
    return fondu_nuit(img, max(1 - lisse(t / f), lisse((t - (n - f)) / f)))


_VOILE = {}


def voile(img, cote):
    """Assombrit doucement un côté (bas ou gauche) pour la lisibilité des titres."""
    if cote not in _VOILE:
        if cote == "bas":
            g = np.clip((np.arange(H) - H * 0.52) / (H * 0.48), 0, 1)[:, None] * np.ones((1, W))
        else:
            g = np.clip(1 - np.arange(W) / (W * 0.55), 0, 1)[None, :] * np.ones((H, 1))
        _VOILE[cote] = (g ** 1.4 * 0.7)[:, :, None].astype(np.float32)
    a = _VOILE[cote]
    nuit = np.array(NUIT[::-1], np.float32)
    return (img.astype(np.float32) * (1 - a) + nuit * a).astype(np.uint8)


def etoiles_fond(graine=7, nombre=170):
    """Étoiles seules sur du noir (à ajouter) : le fond hors de l'illustration."""
    rng = np.random.default_rng(graine)
    img = np.zeros((H, W, 3), np.uint8)
    for _ in range(nombre):
        x, y, r = int(rng.integers(0, W)), int(rng.integers(0, H)), float(rng.uniform(0.8, 2.0))
        lum = float(rng.uniform(0.45, 1.0))
        cv2.circle(img, (x, y), int(round(r)), tuple(int(c * lum) for c in bgr(CREME)), -1, lineType=cv2.LINE_AA)
    return cv2.GaussianBlur(img, (0, 0), 0.6)


def degager(etoiles, poses):
    """Ôte les étoiles sous les textes (une étoile entre deux mots se lit comme un point). poses : [(bloc, x, y)]"""
    etoiles = etoiles.copy()
    for b, x, y in poses:
        h, w = b.shape[:2]
        etoiles[max(y + 18, 0):y + h - 18, max(x + 18, 0):x + w - 18] = 0
    return etoiles


# ------------------------------------------------------------------ l'illustration et la caméra
class Gardien:
    """L'illustration posée sur la nuit, bords fondus ; vue(s, focale, ancre) la cadre comme une caméra 2D :
    le point focale (pixels de l'illustration) arrive en ancre (pixels de l'écran), à l'échelle s."""

    def __init__(self, chemin, graine=7):
        src = cv2.cvtColor(np.array(Image.open(chemin).convert("RGB")), cv2.COLOR_RGB2BGR)
        r = int(RAYON * 1.12)
        self.x0, self.y0 = CENTRE[0] - r, CENTRE[1] - r
        carre = src[self.y0:self.y0 + 2 * r, self.x0:self.x0 + 2 * r]
        b = int(2 * r * 0.08)
        m = np.zeros((2 * r, 2 * r), np.uint8)
        cv2.rectangle(m, (b, b), (2 * r - b, 2 * r - b), 255, -1)
        m = cv2.GaussianBlur(m, (0, 0), b / 2)
        a = (m.astype(np.float32) / 255)[:, :, None]
        nuit = np.array(NUIT[::-1], np.float32)
        self.image = (carre.astype(np.float32) * a + nuit * (1 - a)).astype(np.uint8)
        self.masque = m
        self.etoiles = etoiles_fond(graine)

    def vue(self, s, focale, ancre):
        tx, ty = ancre[0] - s * (focale[0] - self.x0), ancre[1] - s * (focale[1] - self.y0)
        m = np.float32([[s, 0, tx], [0, s, ty]])
        img = cv2.warpAffine(self.image, m, (W, H), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT,
                             borderValue=tuple(int(c) for c in NUIT[::-1]))
        msk = cv2.warpAffine(self.masque, m, (W, H), flags=cv2.INTER_LINEAR, borderValue=0)
        inv = cv2.merge([255 - msk] * 3)
        img = cv2.add(img, cv2.multiply(self.etoiles, inv, scale=1 / 255))
        ecran = lambda p: (ancre[0] + s * (p[0] - focale[0]), ancre[1] + s * (p[1] - focale[1]))
        return img, ecran


# ------------------------------------------------------------------ éclats, fichiers
def _tache(taille=256):
    g = cv2.getGaussianKernel(taille, taille / 6.0)
    t = g @ g.T
    return (t / t.max()).astype(np.float32)


TACHE = _tache()


def eclat(img, x, y, rayon, couleur, force):
    """Lueur ajoutée (additive) centrée en (x, y)."""
    if force <= 0.01 or rayon < 2:
        return
    d = int(rayon * 2)
    t = cv2.resize(TACHE, (d, d), interpolation=cv2.INTER_AREA)
    x0, y0 = int(x) - d // 2, int(y) - d // 2
    xa, ya, xb, yb = max(x0, 0), max(y0, 0), min(x0 + d, W), min(y0 + d, H)
    if xb <= xa or yb <= ya:
        return
    t = t[ya - y0:yb - y0, xa - x0:xb - x0, None] * force
    c = np.array(bgr(couleur), np.float32)[None, None, :]
    zone = img[ya:yb, xa:xb].astype(np.float32) + t * c
    img[ya:yb, xa:xb] = np.clip(zone, 0, 255).astype(np.uint8)


def anneau(img, x, y, r, couleur, opacite, epaisseur=2):
    if opacite <= 0.01 or r < 1:
        return
    d = int(r + epaisseur + 4)
    xa, ya, xb, yb = max(int(x) - d, 0), max(int(y) - d, 0), min(int(x) + d, W), min(int(y) + d, H)
    if xb <= xa or yb <= ya:
        return
    zone = img[ya:yb, xa:xb]
    calque = zone.copy()
    cv2.circle(calque, (int(x) - xa, int(y) - ya), int(r), bgr(couleur), epaisseur, lineType=cv2.LINE_AA)
    img[ya:yb, xa:xb] = cv2.addWeighted(calque, opacite, zone, 1 - opacite, 0)


def _sprite_fichier(chiffre, l=36, h=46, k=4, marge=12):
    """Un fichier (feuille au coin plié) : clair (crème, lignes de texte) ou chiffré (or, serrure)."""
    L, Hh, M = l * k, h * k, marge * k
    im = Image.new("RGBA", (L + 2 * M, Hh + 2 * M), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    fond = OR if chiffre else CREME
    coin = 11 * k
    d.polygon([(M, M), (M + L - coin, M), (M + L, M + coin), (M + L, M + Hh), (M, M + Hh)], fill=fond)
    d.polygon([(M + L - coin, M), (M + L - coin, M + coin), (M + L, M + coin)], fill="#B9A06E" if chiffre else "#D9CBA8")
    if chiffre:
        cx, cy = M + L // 2, M + Hh // 2 - 2 * k
        d.ellipse((cx - 5 * k, cy - 5 * k, cx + 5 * k, cy + 5 * k), fill=NUIT)
        d.polygon([(cx - 3 * k, cy + 2 * k), (cx + 3 * k, cy + 2 * k), (cx + 4 * k, cy + 13 * k), (cx - 4 * k, cy + 13 * k)], fill=NUIT)
    else:
        for i, lg in enumerate((0.62, 0.74, 0.55, 0.68)):
            y = M + 17 * k + i * 7 * k
            d.rounded_rectangle((M + 6 * k, y, M + 6 * k + int((L - 12 * k) * lg), y + 3 * k), k, fill="#8E84B0")
    # ombre de nuit autour : le fichier reste lisible quand il passe devant la lumière de la serrure
    a = im.split()[3]
    ombre = Image.new("RGBA", im.size, NUIT + (0,))
    ombre.putalpha(Image.merge("L", [a.filter(ImageFilter.MaxFilter(2 * k + 1))]).filter(ImageFilter.GaussianBlur(4 * k))
                   .point(lambda v: int(min(255, v * 1.6) * 0.85)))
    ombre.alpha_composite(im)
    return np.array(ombre.resize((im.width // k, im.height // k), Image.LANCZOS))


FICHIER_CLAIR, FICHIER_CHIFFRE = _sprite_fichier(False), _sprite_fichier(True)


def poser_fichier(img, x, y, taille, chiffre=0.0, opacite=1.0):
    """Pose un fichier centré en (x, y) ; taille = facteur d'échelle ; chiffre de 0 (clair) à 1 (chiffré)."""
    if taille <= 0.05 or opacite <= 0.01:
        return
    for sprite, o in ((FICHIER_CLAIR, 1 - chiffre), (FICHIER_CHIFFRE, chiffre)):
        if o * opacite <= 0.01:
            continue
        w, h = max(int(sprite.shape[1] * taille), 2), max(int(sprite.shape[0] * taille), 2)
        sp = cv2.resize(sprite, (w, h), interpolation=cv2.INTER_AREA if taille < 1 else cv2.INTER_LINEAR)
        poser(img, sp, int(x - w / 2), int(y - h / 2), o * opacite)


def trajet(a, b, u, bombe=150):
    """Courbe d'une étoile au fermoir (pixels de l'illustration), u de 0 à 1."""
    c = ((a[0] + b[0]) / 2 + 40, min(a[1], b[1]) - bombe)
    return tuple((1 - u) ** 2 * p + 2 * (1 - u) * u * q + u ** 2 * r for p, q, r in zip(a, c, b))


def doux(u):
    u = min(max(u, 0.0), 1.0)
    return 0.5 - 0.5 * np.cos(np.pi * u)


# ------------------------------------------------------------------ scènes
def scene_un(g):
    t1 = bloc([("Chaque jour, vos partenaires", TITRE, CREME, 0), ("vous déposent des fichiers.", TITRE, CREME, 0)], 1300)
    cloches = [20, 40, 60, 80, 100]  # une note par étoile (son.py)
    departs = [(112, 2), (126, 1), (140, 3)]  # (image, étoile) : les fichiers partent vers le gardien

    def image(t):
        k = lisse(t / 180)
        s = mel(1.18, 1.0, k)
        img, ecran = g.vue(s, mel((420.0, 520.0), (480.0, 560.0), k), mel((700.0, 400.0), (700.0, 420.0), k))
        # la constellation s'allume, lien après lien
        for i, c in enumerate(cloches):
            if t >= c and i + 1 < len(ETOILES):
                u = lisse((t - c) / 18)
                a, b = ecran(ETOILES[i]), ecran(ETOILES[i + 1])
                fin = (a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u)
                calque = img.copy()
                cv2.line(calque, (int(a[0]), int(a[1])), (int(fin[0]), int(fin[1])), bgr(OR), 2, cv2.LINE_AA)
                img = cv2.addWeighted(calque, 0.8, img, 0.2, 0)
        img = halo(img, 222, 0.35)
        for i, c in enumerate(cloches):
            if t >= c - 2:
                x, y = ecran(ETOILES[i])
                flash = np.exp(-(t - c) / 10) if t >= c else lisse((t - c + 2) / 2)
                eclat(img, x, y, 24 * s * (1 + 0.5 * flash), OR, 0.3 + 0.55 * flash + 0.06 * np.sin(t / 7 + i * 1.7))
        for depart, e in departs:
            if t > depart:
                u = doux((t - depart) / 80)
                x, y = ecran(trajet(ETOILES[e], FERMOIR, u))
                poser_fichier(img, x, y, s * (0.7 + 0.5 * lisse((t - depart) / 10)), 0.0, lisse((t - depart) / 8))
        img = voile(img, "bas")
        poser(img, t1, 110, H - 60 - t1.shape[0] - int(8 * lisse((t - 24) / 18)), apparition(t, 24, 176))
        return entree_sortie(img, t, DUREES["un"])
    return image


def scene_deux():
    t1 = bloc([("Depuis 2023, quatre logiciels de transfert très répandus ont été piratés.", TITRE, CREME, 0)], 800)
    t2 = bloc([("Sur le serveur, les fichiers étaient en clair.", TITRE, ROSE, 0)], 800)
    y1 = (H - t1.shape[0] - t2.shape[0] - 30) // 2
    y2 = y1 + t1.shape[0] + 30
    # Quatre fichiers aux noms courts : en 58 px, un nom long ne tient pas dans la carte.
    fichiers = ["facture-12.pdf", "livraisons.csv", "plans-v4.dwg", "paie-nov.xlsx"]
    mono, mono_b = ImageFont.truetype(MONO, TAILLE_MONO), ImageFont.truetype(MONO_B, TAILLE_MONO)
    f_entete = ImageFont.truetype(POLICES + "Inter-Medium.otf", MIN_TEXTE)
    pas = 104
    cx, cw = 980, 900
    ch = 130 + pas * len(fichiers) + 10
    cy = (H - ch) // 2
    fond = cv2.add(np.full((H, W, 3), NUIT[::-1], np.uint8), degager(etoiles_fond(3), [(t1, 90, y1), (t2, 90, y2)]))
    d0 = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    for nom in fichiers:
        assert 40 + d0.textlength(nom, font=mono) + 40 + d0.textlength("en clair", font=mono_b) + 40 <= cw, nom

    def carte(t):
        lu = [(t - 70 - 16 * k) for k in range(len(fichiers))]
        im = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((0, 0, cw - 1, ch - 1), 26, fill="#151A44", outline="#2F376F", width=3)
        d.text((40, 30), "serveur de transfert", font=f_entete, fill=GRIS)
        for k, nom in enumerate(fichiers):
            y = 130 + k * pas
            if lu[k] > 0:
                a = lisse(lu[k] / 8)
                d.rounded_rectangle((20, y - 14, cw - 20, y + 76), 12, fill=(208, 108, 138, int(70 * a)))
            d.text((40, y), nom, font=mono, fill=CREME)
            etat = "LU" if lu[k] > 0 else "en clair"
            d.text((cw - 40, y), etat, font=mono_b, fill=ROSE if lu[k] > 0 else GRIS, anchor="ra")
        return np.array(im)

    def image(t):
        img = fond.copy()
        poser(img, carte(t), cx, cy + int(10 * (1 - lisse((t - 6) / 20))), lisse((t - 6) / 20))
        # barre de lecture de l'intrus
        if 66 <= t <= 150:
            y = int(cy + 120 + (t - 66) / 72 * pas * len(fichiers))
            if y < cy + ch - 20:
                cv2.line(img, (cx + 14, y), (cx + cw - 14, y), bgr(ROSE), 3, cv2.LINE_AA)
        poser(img, t1, 90, y1, apparition(t, 14, 200))
        poser(img, t2, 90, y2, apparition(t, 118, 200))
        return entree_sortie(halo(img, 230, 0.5), t, DUREES["deux"])
    return image


def scene_trois(g):
    t1 = bloc([("Avec Plisur, chaque fichier est chiffré dès son arrivée.", TITRE, CREME, 0)], 760)
    t2 = bloc([("Pour son destinataire,", TITRE, CREME, 0), ("et lui seul.", TITRE, OR, 0)], 760)
    t3 = bloc([("Piraté, le serveur ne livre aucun fichier déjà déposé.", TITRE, CREME, 14), ("Il n'a pas la clé.", SOUS, OR, 0)], 660)
    # (départ, arrivée, étoile) : les arrivées tombent sur les cloches de son.py (17,63 s ; 21,13 s ; 22,47 s)
    fichiers = [(69, 154, 2), (199, 259, 1), (239, 299, 3)]

    def image(t):
        k = lisse(t / 360)
        s = mel(0.86, 1.1, k)
        img, ecran = g.vue(s, mel((705.0, 775.0), (704.0, 620.0), k), mel((1330.0, 540.0), (1330.0, 560.0), k))
        img = halo(img, 222, 0.35)
        fx, fy = ecran(FERMOIR)
        arrivees = [a for _, a, _ in fichiers if t >= a]
        if arrivees:  # le fermoir garde une lueur dès le premier fichier reçu
            eclat(img, fx, fy, 60 * s, OR, 0.35 * lisse((t - arrivees[0]) / 20) + 0.05 * np.sin(t / 9))
        for depart, arrivee, e in fichiers:
            if depart < t < arrivee:
                u = doux((t - depart) / (arrivee - depart))
                for j in range(1, 5):  # traîne
                    uj = doux((t - depart - 3 * j) / (arrivee - depart))
                    if uj > 0:
                        x, y = ecran(trajet(ETOILES[e], FERMOIR, uj))
                        eclat(img, x, y, 14 * s, OR, 0.22 * (5 - j) / 4)
                x, y = ecran(trajet(ETOILES[e], FERMOIR, u))
                reste = arrivee - t
                poser_fichier(img, x, y, s * (0.7 + 0.55 * lisse((t - depart) / 10)) * lisse(reste / 12) ** 0.6,
                              lisse((22 - reste) / 14), lisse((t - depart) / 8))
            if 0 <= t - arrivee < 40:  # arrivée : éclat d'or et anneau qui s'élargit
                d = t - arrivee
                eclat(img, fx, fy, 110 * s, OR, 1.3 * np.exp(-d / 9))
                anneau(img, fx, fy, (12 + 150 * lisse(d / 30)) * s, OR, 0.8 * (1 - lisse(d / 34)))
        img = voile(img, "gauche")
        for bl, d, f in ((t1, 36, 150), (t2, 160, 248), (t3, 258, 356)):
            poser(img, bl, 80, (H - bl.shape[0]) // 2 - int(8 * lisse((t - d) / 18)), apparition(t, d, f))
        return entree_sortie(img, t, DUREES["trois"])
    return image


def scene_quatre():
    sys.path.insert(0, ICI)
    from terminal_banc import LIGNES, terminal
    titre = bloc([("Ne nous croyez pas : vérifiez.", TITRE, CREME, 0)], 1600)
    # En 58 px, la ligne entière d'une vérification ne tient pas : son nom seul, comme dans la vidéo verticale ; quatre
    # vérifications parmi les six de l'extrait, pour que le terminal tienne dans l'image. L'en-tête dit d'où vient la sortie.
    gardees = ("kex_mlkem", "enveloppe_post_quantique", "clair_jamais_sur_disque", "dechiffrement_identique")
    verifs = [(tag, texte.partition(" · ")[0]) for tag, texte in LIGNES if tag == "OK" and texte.partition(" · ")[0] in gardees]
    total = [l for l in LIGNES if l[0] == "" and "réussies" in l[1]][0]
    sur = total[1].split()[2]  # « banc : 211 vérifications… »
    lignes = [LIGNES[0]] + verifs + [("...", f"extrait : {len(verifs)} des {sur} vérifications"), total]
    entete = "banc de test · Debian 13 · 24/12/2026"
    yt = 60 + titre.shape[0] + 10
    fond = cv2.add(np.full((H, W, 3), NUIT[::-1], np.uint8), degager(etoiles_fond(11), [(titre, 70, 60)]))
    commande = lignes[0][1]
    cache = {}
    essai = terminal(lignes, largeur=1760, taille=TAILLE_MONO, entete=entete, taille_entete=MIN_TEXTE)
    assert yt + essai.size[1] <= H - 30, (yt, essai.size)

    def image(t):
        img = fond.copy()
        poser(img, titre, 70, 60, apparition(t, 4, 400))
        # la commande se tape, puis une ligne toutes les 14 images
        tape = int(np.clip((t - 16) / 22, 0, 1) * len(commande))
        n = 1 + max(0, (t - 46) // 14 + 1) if t >= 46 else 1
        n = min(n, len(lignes))
        cle = (tape, n)
        if cle not in cache:
            vues = [("$", commande[:tape])] + list(lignes[1:n if t >= 46 else 1])
            cache[cle] = np.array(terminal(vues, largeur=1760, taille=TAILLE_MONO, entete=entete,
                                           taille_entete=MIN_TEXTE).convert("RGBA"))
        poser(img, cache[cle], 80, yt, lisse((t - 4) / 12))
        return entree_sortie(halo(img, 225, 0.6), t, DUREES["quatre"])
    return image


def scene_cinq(g):
    mot = bloc([("Plisur", ImageFont.truetype(POLICES + "InterDisplay-Bold.otf", 150), CREME, 0)], 900, ombre=False)
    f_accroche = ImageFont.truetype(POLICES + "Inter-Medium.otf", 64)
    accroche = bloc([("Le serveur SFTP qui", f_accroche, OR, 0), ("ne garde rien en clair.", f_accroche, OR, 0)], 900, ombre=False)
    preuves = bloc([("Post-quantique, libre", PETIT, LAVANDE, 0), ("et vérifiable.", PETIT, LAVANDE, 0)], 900, ombre=False)
    signe = bloc([("Guillaume Piron", PETIT, GRIS, 0)], 900, ombre=False)
    for b in (accroche, preuves):
        assert b.shape[0] < 2.6 * 64 * 1.22 + 60, "une ligne a été coupée en deux"
    g = copy.copy(g)
    g.etoiles = degager(g.etoiles, [(mot, 960, 190), (accroche, 968, 400), (preuves, 972, 610), (signe, 972, 850)])

    def image(t):
        k = lisse((t - 48) / 50)
        s = mel(1.0, 0.6, k)
        img, ecran = g.vue(s, mel((704.0, 640.0), (705.0, 775.0), k), mel((960.0, 560.0), (540.0, 540.0), k))
        img = halo(img, 222, 0.35)
        fx, fy = ecran(FERMOIR)
        eclat(img, fx, fy, 60 * s, OR, 0.35 + 0.05 * np.sin(t / 9))
        poser(img, mot, 960, 190, lisse((t - 96) / 16))
        poser(img, accroche, 968, 400, lisse((t - 112) / 16))
        poser(img, preuves, 972, 610, lisse((t - 128) / 16))
        poser(img, signe, 972, 850, lisse((t - 140) / 16))
        return entree_sortie(img, t, DUREES["cinq"], f=12)
    return image


# ------------------------------------------------------------------ rendu
def ecrire(fabrique, n, chemin):
    tmp = chemin[:-4] + ".partiel.mp4"
    p = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s", f"{W}x{H}",
                          "-r", str(FPS), "-i", "-", "-vf", "noise=alls=2:allf=t", "-c:v", "libx264", "-preset", "veryfast",
                          "-crf", "17", "-pix_fmt", "yuv420p", "-r", str(FPS), tmp], stdin=subprocess.PIPE)
    for t in range(n):
        p.stdin.write(fabrique(t).tobytes())
    p.stdin.close()
    if p.wait() == 0:
        os.replace(tmp, chemin)
    else:
        raise SystemExit(f"ffmpeg a échoué pour {chemin}")


def main():
    sortie = sys.argv[1]
    os.makedirs(sortie, exist_ok=True)
    g = Gardien(ILLUSTRATION)
    scenes = {"un": scene_un(g), "deux": scene_deux(), "trois": scene_trois(g), "quatre": scene_quatre(), "cinq": scene_cinq(g)}
    if "--images" in sys.argv:
        for n in (int(x) for x in sys.argv[sys.argv.index("--images") + 1].split(",")):
            debut = 0
            for nom in ORDRE:
                if n < debut + DUREES[nom]:
                    cv2.imwrite(os.path.join(sortie, f"image_{n:04d}.png"), scenes[nom](n - debut))
                    break
                debut += DUREES[nom]
        return
    liste = os.path.join(sortie, "scenes.txt")
    with open(liste, "w") as f:
        for nom in ORDRE:
            chemin = os.path.join(os.path.abspath(sortie), f"scene_{nom}.mp4")
            ecrire(scenes[nom], DUREES[nom], chemin)
            f.write(f"file '{chemin}'\n")
            print("scène", nom, "écrite", flush=True)


if __name__ == "__main__":
    main()
