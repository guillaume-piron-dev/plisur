# Rend fiche_partenaire.html (A4 à 96 ppp, échelle 2) en FichePartenaire.png, l'image de la diapositive de la fiche.
# Usage, depuis la racine du dépôt : python3 communication/presentation/rendre_fiche.py  (Playwright et Chromium)
from pathlib import Path
from playwright.sync_api import sync_playwright

ICI = Path(__file__).resolve().parent
with sync_playwright() as pw:
    navigateur = pw.chromium.launch()
    page = navigateur.new_page(viewport={"width": 794, "height": 1123}, device_scale_factor=2)
    page.goto((ICI / "fiche_partenaire.html").as_uri())
    page.wait_for_timeout(300)
    page.screenshot(path=str(ICI / "FichePartenaire.png"), clip={"x": 0, "y": 0, "width": 794, "height": 1123})
    navigateur.close()
