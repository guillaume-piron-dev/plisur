#!/usr/bin/env python3
"""Montage de « De la V1 au gardien » (1920 x 1080, 30 i/s) : extrait de la vidéo 3D du 21/12, le modelage pas à pas
dans Blender (images de redesign_blender.py), le rendu final, la comparaison avec l'illustration, le logo.

    python3 montage_redesign.py <v1.mp4> <atelier.mp4> <final.mp4> <diorama.mp4> <logo.png> <sortie.mp4>
"""
import subprocess
import sys

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

V1, ATELIER, FINAL, DIORAMA, GARDIEN, SORTIE = sys.argv[1:7]  # GARDIEN : marque/png/plisur_symbole_1024.png
W, H, FPS = 1920, 1080, 30
POL = "/usr/share/fonts/opentype/inter/"
# Palette « Nuit de Plisur » (marque/generer.py) : NUIT pour les fonds, LUNE pour les titres, OR pour les accents,
# et la couleur d'accroche du logo sur fond sombre (#E7C8EE) pour les textes secondaires.
CREME, LAVANDE, OR, NUIT = (255, 244, 214), (231, 200, 238), (242, 196, 109), (30, 21, 56)


def police(g, t):
    return ImageFont.truetype(POL + f"Inter-{g}.otf", t)


def calque(lignes, ombre=True):
    """Textes sur un calque RGBA plein cadre : [(texte, police, couleur, (x, y))]."""
    im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    for t, f, c, (x, y) in lignes:
        if ombre:
            d.text((x + 2, y + 2), t, font=f, fill=(0, 0, 0, 160))
        d.text((x, y), t, font=f, fill=c + (255,))
    return np.array(im)


def poser(img, cal, alpha=1.0):
    a = (cal[:, :, 3:4].astype(np.float32) / 255.0) * alpha
    img[:] = (img.astype(np.float32) * (1 - a) + cal[:, :, 2::-1].astype(np.float32) * a).astype(np.uint8)
    return img


def lire(chemin, debut=0.0, duree=None):
    cap = cv2.VideoCapture(chemin)
    cap.set(cv2.CAP_PROP_POS_MSEC, debut * 1000)
    n = None if duree is None else int(round(duree * FPS))
    out = []
    while n is None or len(out) < n:
        ok, f = cap.read()
        if not ok:
            break
        if f.shape[1] != W:
            f = cv2.resize(f, (W, H), interpolation=cv2.INTER_AREA)
        out.append(f)
    return out


def fondu(k, n, entree=12, sortie=12):
    return min(1.0, (k + 1) / entree, (n - k) / sortie)


enc = subprocess.Popen(["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s", f"{W}x{H}",
                        "-r", str(FPS), "-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18",
                        "-pix_fmt", "yuv420p", SORTIE + ".muet.mp4"], stdin=subprocess.PIPE)
total = 0


def emettre(f):
    global total
    enc.stdin.write(f.tobytes())
    total += 1


# Tailles : vue sur un téléphone (environ 64 mm de large pour 1920 px, à 30 cm), une capitale d'Inter doit couvrir au
# moins 16 minutes d'angle (ANSI/HFES 100), soit environ 58 px de corps : rien n'est écrit plus petit (marque/lisez_moi.md).
MIN_CORPS = 58
PETIT, MOYEN, GRAND = police("Medium", 58), police("SemiBold", 64), police("Bold", 84)
assert min(f.size for f in (PETIT, MOYEN, GRAND)) >= MIN_CORPS
COLONNE = 400   # colonne de gauche, à côté du médaillon (qui commence vers x = 470)


def a_gauche(texte, f, largeur=COLONNE):
    """Coupe le texte en lignes d'au plus `largeur` pixels ; un mot seul plus large est refusé."""
    lignes, ligne = [], ""
    for mot in texte.split():
        essai = (ligne + " " + mot).strip()
        if f.getlength(essai) > largeur and ligne:
            lignes.append(ligne)
            ligne = mot
        else:
            ligne = essai
    lignes.append(ligne)
    assert all(f.getlength(l) <= largeur for l in lignes), lignes
    return lignes


def colonne(texte, f, couleur, y_milieu=H // 2):
    """Un texte dans la colonne de gauche, centré verticalement."""
    lignes = a_gauche(texte, f)
    pas = int(f.size * 1.18)
    y0 = y_milieu - pas * len(lignes) // 2
    return calque([(l, f, couleur, (60, y0 + pas * i)) for i, l in enumerate(lignes)])


def carton_centre(blocs):
    """Un carton : [(texte, police, couleur)], chaque texte coupé à 1680 px, le tout centré."""
    lignes = [(l, f, c) for t, f, c in blocs for l in a_gauche(t, f, 1680)]
    hauteur = sum(int(f.size * 1.22) for _, f, _ in lignes)
    y = (H - hauteur) // 2
    sortie = []
    for l, f, c in lignes:
        sortie.append((l, f, c, ((W - int(f.getlength(l))) // 2, y)))
        y += int(f.size * 1.22)
    return calque(sortie, ombre=False)


# 1. La version 1 (vidéo du 21/12), cinq secondes.
c1 = calque([("Version 1 · 21/12/2026", MOYEN, CREME, (80, 60)),
             ("le petit gardien, dans Blender", PETIT, LAVANDE, (80, 150))])
# Un voile sombre sous ces deux lignes : le ciel étoilé de la V1 ne doit pas les brouiller.
voile = np.zeros((H, W, 4), np.uint8)
voile[30:240, 40:1100] = (*NUIT, 150)   # RGBA, comme les calques
v1 = lire(V1, 31.5, 5.0)
for k, f in enumerate(v1):
    f = (f.astype(np.float32) * fondu(k, len(v1))).astype(np.uint8)
    poser(f, voile, fondu(k, len(v1), 20, 20))
    emettre(poser(f, c1, fondu(k, len(v1), 20, 20)))

# 2. Le carton du redesign, trois secondes.
carton = np.full((H, W, 3), NUIT[::-1], np.uint8)
c2 = carton_centre([("Le redesign : un gardien plus adulte", GRAND, CREME),
                    ("modelé pas à pas dans Blender 5.0,", MOYEN, OR), ("piloté par un script", MOYEN, OR)])
n = int(3 * FPS)
for k in range(n):
    emettre(poser(carton.copy(), c2, fondu(k, n, 15, 15)))

# 3. L'atelier (Workbench), avec l'étape en cours, dans la colonne de gauche.
ETAPES = [(0, "Le médaillon et l'arche"), (130, "La cape"), (250, "Plis et capuche"), (355, "Visage et fermoir"),
          (410, "Les collines"), (500, "La lune, les étoiles")]
ETAPE = police("Bold", 64)
cal_etapes = {e: colonne(t, ETAPE, CREME) for e, t in ETAPES}
atelier = lire(ATELIER)
for k, f in enumerate(atelier):
    e = max(x for x, _ in ETAPES if x <= k)
    suiv = min([x for x, _ in ETAPES if x > k] + [len(atelier)])
    a = min(1.0, (k - e + 1) / 10, (suiv - k) / 10)
    emettre(poser(f, cal_etapes[e], a))

# 4. Le rendu final (Cycles).
c4 = colonne("Rendu final, Cycles", ETAPE, CREME)
final = lire(FINAL)
for k, f in enumerate(final):
    emettre(poser(f, c4, fondu(k, len(final), 15, 15)))

# 5. Les formes de l'illustration, découpées et posées en profondeur (diorama_blender.py).
c5a = carton_centre([("Puis les formes de l'illustration, découpées et posées en profondeur", GRAND, CREME),
                     ("la cape, l'arche et le cadre, en relief", MOYEN, OR)])
n = int(3 * FPS)
for k in range(n):
    emettre(poser(carton.copy(), c5a, fondu(k, n, 15, 15)))
c5 = colonne("L'illustration en profondeur", ETAPE, CREME)
dio = lire(DIORAMA)
for k, f in enumerate(dio):
    f = (f.astype(np.float32) * fondu(k, len(dio), 15, 15)).astype(np.uint8)
    emettre(poser(f, c5, fondu(k, len(dio), 15, 15)))

# 6. La fin : le nouveau symbole de Plisur (le gardien redessiné, marque/) et le nom.
sym = Image.open(GARDIEN).convert("RGBA").resize((460, 460), Image.LANCZOS)
fondlogo = Image.new("RGBA", (W, H), NUIT + (255,))
fondlogo.alpha_composite(sym, (150, (H - 460) // 2 - 40))
d = ImageDraw.Draw(fondlogo)
X = 680
NOM = police("Bold", 170)
for t, f, c, y in [("Plisur", NOM, CREME, H // 2 - 110), ("Transfert de fichiers chiffré,", MOYEN, LAVANDE, H // 2 - 10),
                   ("post-quantique", MOYEN, LAVANDE, H // 2 + 70), ("logiciel libre (AGPL)", PETIT, OR, H // 2 + 160)]:
    assert X + f.getlength(t) <= W - 60, t
    d.text((X, y), t, font=f, fill=c + (255,), anchor="ls")
d.text((W // 2, H - 90), "Guillaume Piron · Montpellier", font=PETIT, fill=LAVANDE + (255,), anchor="mm")
fl = cv2.cvtColor(np.array(fondlogo.convert("RGB")), cv2.COLOR_RGB2BGR)
n = int(5 * FPS)
for k in range(n):
    emettre((fl.astype(np.float32) * fondu(k, n, 20, 25)).astype(np.uint8))

enc.stdin.close()
enc.wait()

# Bande son : une nappe douce (accords tenus), fondue au début et à la fin.
duree = total / FPS
sr = 48000
t = np.arange(int(duree * sr)) / sr
accords = [(196.0, 246.9, 293.7), (174.6, 220.0, 261.6), (196.0, 246.9, 293.7), (220.0, 261.6, 329.6)]
son = np.zeros_like(t)
seg = duree / len(accords)
for i, acc in enumerate(accords):
    m = (t >= i * seg) & (t < (i + 1) * seg + 1.0)
    env = np.clip(np.minimum((t - i * seg) / 1.5, ((i + 1) * seg + 1.0 - t) / 1.5), 0, 1)
    for fq in acc:
        son += m * env * (np.sin(2 * np.pi * fq * t) + 0.3 * np.sin(2 * np.pi * 2 * fq * t)) / 3
son *= np.clip(np.minimum(t / 2.0, (duree - t) / 3.0), 0, 1)
son = (son / np.max(np.abs(son)) * 0.25 * 32767).astype(np.int16)
st = np.stack([son, son], axis=1)
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "s16le", "-ar", str(sr), "-ac", "2", "-i", "-",
                "-i", SORTIE + ".muet.mp4", "-map", "1:v", "-map", "0:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k",
                "-shortest", SORTIE], input=st.tobytes(), check=True)
print(f"{SORTIE} : {total} images, {duree:.1f} s")
