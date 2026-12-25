"""Vérifie, sans réseau ni dépendance, une partie des critères RGAA 4.1 sur les pages construites (`public/`) et les
contrastes des couleurs de `style.css`, en clair et en sombre.

Ce qui est vérifié ici, page par page : langue (8.3), titre présent et unique (8.5, 8.6), identifiants uniques (8.2),
un seul titre de niveau 1 et aucun niveau sauté (9.1), alternative de chaque image (1.1), nom de chaque lien (6.2) et
liens au texte vague (6.1), étiquette de chaque champ (11.1), lien d'évitement vers le contenu (12.7), régions
`header`, `nav`, `main`, `footer` (12.6), en-têtes des tableaux, aucun vide (5.6, 5.7), noms cités par
aria-labelledby (7.1), tableaux défilants atteints au clavier (12.8), zoom non bloqué (10.4). Et pour chaque
couple texte et fond utilisé par la feuille de style : contraste d'au moins 4,5:1 (3:1 pour un grand texte) (3.2).

Ce qui ne l'est pas, et reste à regarder à la main : sens des alternatives, ordre de lecture, focus visible et
utilisable au clavier, agrandissement à 200 %, contenus en mouvement, cohérence de la navigation.

Usage : python -I verifier_accessibilite.py [dossier des pages]   (code de sortie 1 s'il y a un écart)
"""

import pathlib
import re
import sys
from html.parser import HTMLParser

ICI = pathlib.Path(__file__).resolve().parent
VAGUES = {"ici", "cliquez ici", "cliquer ici", "lire la suite", "en savoir plus", "plus", "lien"}


class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.lang = None
        self.titre = ""
        self.dans_titre = False
        self.ids = []
        self.niveaux = []
        self.images_sans_alt = 0
        self.liens = []  # (texte, a une alternative d'image, aria-label)
        self.lien = None
        self.champs = []  # (id, a aria-label ou est dans un label)
        self.etiquettes = set()
        self.dans_label = 0
        self.regions = set()
        self.evitement = None
        self.tableaux = 0
        self.th = 0
        self.zoom_bloque = False
        self.references = []  # identifiants cités par aria-labelledby
        self.defiles_muets = 0
        self.dans_th = False
        self.th_texte = ""
        self.th_vides = 0

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if a.get("id"):
            self.ids.append(a["id"])
        self.references += (a.get("aria-labelledby") or "").split()
        # Un tableau qui défile doit pouvoir défiler au clavier : atteint par Tab, et nommé.
        if "defile" in (a.get("class") or "").split():
            if a.get("tabindex") != "0" or not (a.get("aria-label") or a.get("aria-labelledby")):
                self.defiles_muets += 1
        if tag == "html":
            self.lang = a.get("lang")
        elif tag == "title":
            self.dans_titre = True
        elif re.fullmatch(r"h[1-6]", tag):
            self.niveaux.append(int(tag[1]))
        elif tag == "img":
            if "alt" not in a:
                self.images_sans_alt += 1
            if self.lien is not None and a.get("alt"):
                self.lien[1] = True
        elif tag == "a" and "href" in a:
            self.lien = ["", False, a.get("aria-label", "")]
            if self.evitement is None:
                self.evitement = a["href"]
        elif tag in ("input", "select", "textarea") and a.get("type") not in ("hidden", "submit", "button"):
            self.champs.append((a.get("id", ""), bool(a.get("aria-label")) or self.dans_label > 0))
        elif tag == "label":
            self.dans_label += 1
            if a.get("for"):
                self.etiquettes.add(a["for"])
        elif tag in ("header", "nav", "main", "footer"):
            self.regions.add(tag)
        elif tag == "table":
            self.tableaux += 1
        elif tag == "th":
            self.th += 1
            self.dans_th, self.th_texte = True, ""
        elif tag == "meta" and a.get("name") == "viewport":
            v = a.get("content", "").replace(" ", "").lower()
            self.zoom_bloque = "user-scalable=no" in v or "maximum-scale=1" in v

    def handle_endtag(self, tag):
        if tag == "title":
            self.dans_titre = False
        elif tag == "th" and self.dans_th:
            self.dans_th = False
            self.th_vides += not self.th_texte.strip()
        elif tag == "a" and self.lien is not None:
            self.liens.append(tuple(self.lien))
            self.lien = None
        elif tag == "label":
            self.dans_label = max(0, self.dans_label - 1)

    def handle_data(self, data):
        if self.dans_titre:
            self.titre += data
        if self.dans_th:
            self.th_texte += data
        if self.lien is not None:
            self.lien[0] += data


def ecarts_page(chemin, html):
    p = Page()
    p.feed(html)
    e = []
    if not p.lang:
        e.append("8.3 : pas de langue sur <html>")
    if not p.titre.strip():
        e.append("8.5 : pas de titre")
    doubles = sorted({i for i in p.ids if p.ids.count(i) > 1})
    if doubles:
        e.append(f"8.2 : identifiants en double : {', '.join(doubles)}")
    if p.niveaux.count(1) != 1:
        e.append(f"9.1 : {p.niveaux.count(1)} titre(s) de niveau 1")
    for avant, apres in zip(p.niveaux, p.niveaux[1:]):
        if apres > avant + 1:
            e.append(f"9.1 : niveau de titre sauté (h{avant} puis h{apres})")
            break
    if p.images_sans_alt:
        e.append(f"1.1 : {p.images_sans_alt} image(s) sans alt")
    for texte, image, aria in p.liens:
        t = " ".join(texte.split())
        if not t and not image and not aria:
            e.append("6.2 : lien sans nom")
        elif t.lower() in VAGUES:
            e.append(f"6.1 : lien au texte vague : « {t} »")
    for ident, ok in p.champs:
        if not ok and ident not in p.etiquettes:
            e.append(f"11.1 : champ sans étiquette ({ident or 'sans id'})")
    if not (p.evitement or "").startswith("#") or p.evitement[1:] not in p.ids:
        e.append("12.7 : le premier lien n'est pas un lien d'évitement vers une ancre de la page")
    manque = {"header", "nav", "main", "footer"} - p.regions
    if manque:
        e.append(f"12.6 : régions absentes : {', '.join(sorted(manque))}")
    if p.tableaux and not p.th:
        e.append("5.6 : tableau sans en-tête")
    if p.th_vides:
        e.append(f"5.6 : {p.th_vides} en-tête(s) de tableau vide(s)")
    if p.defiles_muets:
        e.append(f"12.8 : {p.defiles_muets} tableau(x) qui défile(nt) sans être atteint(s) au clavier ni nommé(s)")
    perdues = sorted({r for r in p.references if r not in p.ids})
    if perdues:
        e.append(f"7.1 : aria-labelledby vers un identifiant absent : {', '.join(perdues)}")
    if p.zoom_bloque:
        e.append("10.4 : zoom bloqué par la balise viewport")
    return p.titre.strip(), e


def couleurs(css):
    """Les variables de couleur en clair, puis en sombre (la seconde définition remplace la première)."""
    clair, sombre = {}, {}
    for nom, val in re.findall(r"--([a-z0-9-]+):\s*(#[0-9A-Fa-f]{6})", css):
        (sombre if nom in clair else clair)[nom] = val
    return clair, {**clair, **sombre}


def lum(hexa):
    c = [int(hexa[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def contraste(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


# Couples texte, fond de style.css : (où, texte, fond, grand texte). Une valeur commençant par # est fixe.
COUPLES = [
    ("texte courant", "ink", "surface", False), ("liens", "brand", "surface", False),
    ("chapô, texte discret, FAQ, sources", "ink-muted", "surface", False), ("surtitre", "accent", "surface", False),
    ("bouton", "ink", "surface-raised", False), ("bouton principal", "on-brand", "brand", False),
    ("carte", "ink-muted", "surface-raised", False), ("date d'une carte", "accent", "surface-raised", False),
    ("état non", "accent", "surface-raised", False), ("code", "ink", "surface-sunken", False),
    ("pied de page", "ink-muted", "surface-sunken", False), ("liens du pied", "brand", "surface-sunken", False),
    ("encart", "ink", "brand-soft", False), ("numéros des étapes", "brand", "brand-soft", False),
    ("bloc foncé", "creme", "nuit", False), ("liens du bloc foncé", "lavande-texte", "nuit", False),
    ("trajet", "creme", "nuit", False), ("trajet, étape", "creme", "nuit-2", False),
    ("trajet, détail d'étape", "#C7BCDD", "nuit-2", False), ("trajet, étape Plisur", "creme", "#43297A", False),
    ("trajet, flèche", "lavande-texte", "nuit", False), ("terminal", "creme", "nuit-3", False),
    ("terminal, invite", "lavande-texte", "nuit-3", False), ("terminal, ok", "ok", "nuit-3", False),
    ("terminal, total", "#C7BCDD", "nuit-3", False), ("texte de carte foncée", "#C7BCDD", "nuit", False),
]


def ecarts_contrastes(css):
    clair, sombre = couleurs(css)
    e = []
    for theme, v in (("clair", clair), ("sombre", sombre)):
        for ou, texte, fond, grand in COUPLES:
            t = texte if texte.startswith("#") else v[texte]
            f = fond if fond.startswith("#") else v[fond]
            r = contraste(t, f)
            if r < (3.0 if grand else 4.5):
                e.append(f"3.2 ({theme}) : {ou} : {t} sur {f}, {r:.2f}:1")
    # La couleur « état oui » change avec le thème (fixe en clair, --ok en sombre).
    for theme, t, f in (("clair", "#1F7A5C", clair["surface-raised"]), ("sombre", sombre["ok"], sombre["surface-raised"])):
        if contraste(t, f) < 4.5:
            e.append(f"3.2 ({theme}) : état oui : {t} sur {f}, {contraste(t, f):.2f}:1")
    return e


def main():
    dossier = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ICI / "public"
    total, titres = 0, {}
    for chemin in sorted(dossier.rglob("*.html")):
        titre, e = ecarts_page(chemin, chemin.read_text(encoding="utf-8"))
        titres.setdefault(titre, []).append(chemin.name)
        for x in e:
            print(f"{chemin.name} : {x}")
        total += len(e)
    for titre, pages in titres.items():
        if len(pages) > 1:
            print(f"8.6 : titre « {titre} » sur {len(pages)} pages : {', '.join(pages)}")
            total += 1
    for x in ecarts_contrastes((ICI / "style.css").read_text(encoding="utf-8")):
        print(x)
        total += 1
    n = len(list(dossier.rglob("*.html")))
    print(f"{n} pages, {len(COUPLES) + 1} couples de couleurs × 2 thèmes : {total} écart(s)")
    return 1 if total else 0


if __name__ == "__main__":
    sys.exit(main())
