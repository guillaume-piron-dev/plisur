#!/usr/bin/env python3
"""Icônes de l'application, tirées du médaillon du Gardien.

Écrit `plisur_gardien.ico` (exécutable Windows, raccourci, « Applications installées »), l'icône de la fenêtre
(`crates/plisur_interface/ui/plisur_gardien_256.png`) et les images du paquet MSIX.
Sous 64 px, le médaillon entier ne se lit plus : on y resserre la vue sur la silhouette et la serrure de lumière, avec
un anneau d'or qui la détache d'une barre des tâches claire ou sombre.
Usage : python communication/gardien/icones.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

ICI = Path(__file__).resolve().parent
RACINE = ICI.parents[1]
OR = (214, 170, 92, 255)
MEDAILLON = Image.open(ICI / "gardien_medaillon_1024.png").convert("RGBA")


def serre(cote, centre_y=330, rayon=300):
    grand = 8 * cote
    vue = MEDAILLON.crop((512 - rayon, centre_y - rayon, 512 + rayon, centre_y + rayon))
    vue = vue.resize((grand, grand), Image.Resampling.LANCZOS)
    masque = Image.new("L", (grand, grand), 0)
    ImageDraw.Draw(masque).ellipse((0, 0, grand - 1, grand - 1), fill=255)
    vue.putalpha(masque)
    ImageDraw.Draw(vue).ellipse((0, 0, grand - 1, grand - 1), outline=OR, width=round(grand * 0.045))
    return vue.resize((cote, cote), Image.Resampling.LANCZOS)


def icone(cote):
    if cote < 48:
        return serre(cote)
    if cote < 64:
        return serre(cote, 400, 380)
    return MEDAILLON.resize((cote, cote), Image.Resampling.LANCZOS)


def main():
    tailles = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [icone(c) for c in tailles]
    images[-1].save(ICI / "plisur_gardien.ico", sizes=[(c, c) for c in tailles], append_images=images[:-1])
    # La fenêtre réduit elle-même cette image à 16 ou 32 px : la vue resserrée.
    serre(256).save(RACINE / "crates/plisur_interface/ui/plisur_gardien_256.png")
    msix = RACINE / "installeur/windows/msix/Images"
    for nom, cote in (("Square44x44Logo", 44), ("StoreLogo", 50), ("Square150x150Logo", 150)):
        icone(cote).save(msix / f"{nom}.png")


if __name__ == "__main__":
    main()
