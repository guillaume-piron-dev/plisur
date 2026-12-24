#!/usr/bin/env python3
"""Logo du site : le médaillon du Gardien à côté du nom, et ses icônes d'onglet.

Lit `communication/gardien/gardien_medaillon_1024.png` et le nom déjà tracé dans `marque/png/plisur_nom_*_128.png` ;
écrit `plisur_gardien_nom_clair.png` et `..._sombre.png` (132 px de haut, montrés à 44), `plisur_gardien_180.png` et
`favicon_site.ico` (16 px : la version simplifiée, le détail du médaillon ne s'y lit pas ; 32 et 48 px : le médaillon).
Usage : python communication/gardien/logo_site.py
"""
from pathlib import Path

from PIL import Image

ICI = Path(__file__).resolve().parent
PNG = ICI.parents[1] / "marque" / "png"
HAUT, ESPACE = 132, 24


def main():
    medaillon = Image.open(ICI / "gardien_medaillon_1024.png").convert("RGBA")

    def taille(cote):
        return medaillon.resize((cote, cote), Image.Resampling.LANCZOS)

    for fond in ("clair", "sombre"):
        logo = Image.open(PNG / f"plisur_nom_{fond}_128.png").convert("RGBA")
        nom = logo.crop((round(logo.width * 0.36), 0, logo.width, logo.height))
        gauche, _, droite, _ = nom.getbbox()
        nom = nom.crop((gauche, 0, droite, nom.height))
        nom = nom.resize((round(nom.width * HAUT / nom.height), HAUT), Image.Resampling.LANCZOS)
        image = Image.new("RGBA", (HAUT + ESPACE + nom.width, HAUT))
        image.alpha_composite(taille(HAUT), (0, 0))
        image.alpha_composite(nom, (HAUT + ESPACE, 0))
        image.save(ICI / f"plisur_gardien_nom_{fond}.png")
        print(f"plisur_gardien_nom_{fond}.png", image.size)
    taille(180).save(ICI / "plisur_gardien_180.png")
    petite = Image.open(PNG / "plisur_favicon_16.png").convert("RGBA")
    taille(48).save(ICI / "favicon_site.ico", sizes=[(16, 16), (32, 32), (48, 48)], append_images=[petite, taille(32)])


if __name__ == "__main__":
    main()