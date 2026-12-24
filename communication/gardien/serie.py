"""Série « Gardien » pour Plisur (lisez_moi.md), tirée de l'illustration retenue par Guillaume : python3 serie.py
Polices : Inter (/usr/share/fonts/opentype/inter, paquet fonts-inter). Écrit les fichiers à côté de ce script."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, ImageFilter

ICI = Path(__file__).parent
SRC = Image.open(Path(__file__).with_name("gardien_rendu.webp")).convert("RGB")
CX, CY, R = 705, 775, 570          # médaillon (anneau d'or compris)
NUIT = (9, 11, 40)                   # le fond de l'illustration elle-même, mesuré dans ses coins
CREME, OR, LAVANDE = (255, 244, 214), (227, 198, 142), (199, 188, 221)
INTER = "/usr/share/fonts/opentype/inter/Inter-{}.otf"
def police(g, t): return ImageFont.truetype(INTER.format(g), t)
def carre(c=1.0):
    r = int(R * c)
    return SRC.crop((CX - r, CY - r, CX + r, CY + r))
def fondu(img, bord=0.08):
    """Le recadrage, bords fondus dans la nuit : pas de couture visible."""
    w, h = img.size
    m = Image.new("L", (w, h), 0)
    b = int(min(w, h) * bord)
    ImageDraw.Draw(m).rectangle((b, b, w - b, h - b), fill=255)
    m = m.filter(ImageFilter.GaussianBlur(b / 2))
    out = Image.new("RGB", (w, h), NUIT)
    out.paste(img, (0, 0), m)
    return out
def rond(taille):
    c = carre().resize((taille, taille), Image.LANCZOS)
    m = Image.new("L", (taille * 4, taille * 4), 0)
    ImageDraw.Draw(m).ellipse((0, 0, taille * 4 - 1, taille * 4 - 1), fill=255)
    out = Image.new("RGBA", (taille, taille), (0, 0, 0, 0))
    out.paste(c, (0, 0), m.resize((taille, taille), Image.LANCZOS))
    return out
# Ces images s'affichent souvent sur toute la largeur d'un téléphone (6,4 cm) : pour qu'une capitale couvre 16 minutes
# d'arc à 30 cm, il faut 38 px sur 1280 de large et 47 px sur 1584 (marque/lisez_moi.md, « Lisibilité »).
MIN_PARTAGE, MIN_BANNIERE = 38, 47
def textes(d, x, y, l, tailles, interl=(1.1, 1.25, 1.25), lignes_3=True):
    lignes = [("Plisur", police("Bold", tailles[0]), CREME),
              ("Serveur SFTP chiffré,\npost-quantique, libre", police("SemiBold", tailles[1]), OR)]
    if lignes_3:
        lignes.append(("Seul le destinataire\npeut lire.", police("Regular", tailles[2]), LAVANDE))
    for (t, f, c), k in zip(lignes, interl):
        for ligne in t.split("\n"):
            assert d.textlength(ligne, font=f) <= l, (ligne, d.textlength(ligne, font=f), l)
            d.text((x, y), ligne, font=f, fill=c)
            y += int(f.size * k)
        y += int(f.size * 0.35)
    return y
# 1. médaillon rond, transparent autour (présentation, vidéo)
rond(1024).save(ICI / "gardien_medaillon_1024.png")
carre(0.985).resize((1024, 1024), Image.LANCZOS).save(ICI.parent / "presentation" / "heros_carre.png")
# 2. aperçu de partage (GitHub, liens) 1280 x 640
im = Image.new("RGB", (1280, 640), NUIT)
im.paste(fondu(carre(1.06).resize((580, 580), Image.LANCZOS)), (30, 30))
assert min(120, 52, 46) >= MIN_PARTAGE
bas = textes(ImageDraw.Draw(im), 650, 90, 600, tailles=(120, 52, 46))
assert bas <= 620, bas
im.save(ICI / "plisur_partage_1280x640.png")
# 3. bannière LinkedIn 1584 x 396 : la photo de profil couvre le bas à gauche, tout est à droite
im = Image.new("RGB", (1584, 396), NUIT)
im.paste(fondu(carre(1.06).resize((372, 372), Image.LANCZOS)), (1584 - 372 - 24, 12))
assert min(110, 52) >= MIN_BANNIERE
bas = textes(ImageDraw.Draw(im), 600, 40, 560, tailles=(110, 52, 0), lignes_3=False)
assert bas <= 380, bas
im.save(ICI / "plisur_banniere_1584x396.png")
# 4. avatar 400 x 400
im = Image.new("RGB", (400, 400), NUIT)
im.paste(carre(1.04).resize((400, 400), Image.LANCZOS), (0, 0))
im.save(ICI / "plisur_avatar_400.png")
print("série écrite")
