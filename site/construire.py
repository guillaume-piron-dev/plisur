#!/usr/bin/env python3
"""Construit le site public de Plisur (site/lisez_moi.md) dans site/public/, sans dépendance hors de Python.

Chaque page de site/pages/ commence par un commentaire <!--meta {...}--> (titre, description, menu, jsonld) ; le gabarit
y ajoute l'en-tête, le pied, la politique de sécurité du contenu et les métadonnées. Le script refuse de construire une
page qui ne respecte pas les règles du site (site/lisez_moi.md) : titre de 60 caractères au plus, description de 155 au plus, un
seul h1, aucun style ni script en ligne, aucune ressource d'un autre site, liens internes existants.

Variables d'environnement (toutes exigées dès que PLISUR_DOMAINE est donné : aucune valeur d'attente ne part en ligne) :
  PLISUR_DEPOT      propriétaire/dépôt sur GitHub (code, versions, signalement des failles)
  PLISUR_DOMAINE    domaine du site, sans https:// : adresses canoniques, plan du site, CNAME, security.txt, dépôt apt
  PLISUR_EDITEUR    éditeur et directeur de la publication, tels qu'ils doivent paraître (mentions légales)
  PLISUR_CONTACT    adresse de contact pour les données personnelles (mentions légales)
Facultatives :
  PLISUR_CHEMIN     dossier du site quand il n'est pas à la racine du domaine (« /plisur » pour
                    https://compte.github.io/plisur/) : liens, images et adresses canoniques ; pas de CNAME
  PLISUR_EMPREINTE  empreinte de la clé qui signe les versions (publication/creer_cle.sh l'affiche) ; avant la première
                    version, la page « Télécharger » dit qu'elle est à paraître
  PLISUR_GOOGLE     jeton de Google Search Console (balise google-site-verification de l'accueil)
Sans PLISUR_DOMAINE, le site se construit avec des valeurs d'attente bien visibles : aperçu seulement.
"""
import html
import json
import os
import re
import shutil
import sys
from pathlib import Path

ICI = Path(__file__).resolve().parent
RACINE = ICI.parent
SORTIE = ICI / "public"
DOMAINE = os.environ.get("PLISUR_DOMAINE", "")
CHEMIN = os.environ.get("PLISUR_CHEMIN", "").rstrip("/")
GOOGLE = os.environ.get("PLISUR_GOOGLE", "")
SITE = f"https://{DOMAINE}{CHEMIN}"
FACULTATIVES = {"PLISUR_EMPREINTE": "à paraître avec la première version"}
VARIABLES = {
    "{depot}": ("PLISUR_DEPOT", "PROPRIETAIRE/DEPOT"),
    "{domaine}": ("PLISUR_DOMAINE", "DOMAINE"),
    "{empreinte}": ("PLISUR_EMPREINTE", "EMPREINTE DE LA CLÉ"),
    "{editeur}": ("PLISUR_EDITEUR", "[ÉDITEUR À COMPLÉTER]"),
    "{contact}": ("PLISUR_CONTACT", "[CONTACT À COMPLÉTER]"),
}
VALEURS = {}
for _cle, (_env, _attente) in VARIABLES.items():
    if DOMAINE and not os.environ.get(_env) and _env in FACULTATIVES:
        VALEURS[_cle] = FACULTATIVES[_env]
        continue
    if DOMAINE and not os.environ.get(_env):
        print(f"site : {_env} manque (exigée dès que PLISUR_DOMAINE est donnée)", file=sys.stderr)
        sys.exit(1)
    VALEURS[_cle] = os.environ.get(_env, _attente)
VALEURS["{chemin}"] = CHEMIN
DEPOT = VALEURS["{depot}"]

MENU = [
    ("nis2", "/nis2.html", "NIS 2"),
    ("post_quantique", "/post_quantique.html", "Post-quantique"),
    ("migration_ftp", "/migration_ftp.html", "Migration FTP"),
    ("securite", "/securite.html", "Sécurité"),
    ("aide", "/aide.html", "Aide"),
]
MENU_EN = [
    ("security", "/en/security.html", "Security"),
    ("download", "/en/download.html", "Download and verify"),
]
# Les pages anglaises (pages/en/) et la page française qui leur correspond.
ANGLAIS = {"en/index": "index", "en/download": "telecharger", "en/security": "securite"}
IMAGES = [
    "communication/gardien/plisur_gardien_nom_clair.png",
    "communication/gardien/plisur_gardien_nom_sombre.png",
    "communication/gardien/plisur_gardien_180.png",
    "communication/gardien/plisur_partage_1280x640.png",
]


def erreur(message):
    print(f"site : {message}", file=sys.stderr)
    sys.exit(1)


def lire_page(chemin):
    texte = chemin.read_text(encoding="utf-8")
    m = re.match(r"<!--meta (\{.*?\})-->\n", texte, re.S)
    if not m:
        erreur(f"{chemin.name} : commentaire <!--meta {{...}}--> manquant en tête")
    return json.loads(m.group(1)), texte[m.end():]


def controler(nom, meta, contenu):
    if len(meta["titre"]) > 60:
        erreur(f"{nom} : titre de {len(meta['titre'])} caractères (60 au plus)")
    if len(meta["description"]) > 155:
        erreur(f"{nom} : description de {len(meta['description'])} caractères (155 au plus)")
    if contenu.count("<h1") != 1:
        erreur(f"{nom} : {contenu.count('<h1')} titres h1 (un seul)")
    if re.search(r"\sstyle=|<style|<script|\son[a-z]+=", contenu):
        erreur(f"{nom} : style, script ou gestionnaire d'événement en ligne (refusés par la politique du site)")
    for src in re.findall(r'\ssrc="([^"]+)"', contenu):
        if re.match(r"[a-z]+:", src):
            erreur(f"{nom} : ressource d'un autre site ({src})")


def rendre(nom, meta, contenu, gabarit):
    courant = ' aria-current="page"'
    anglais = nom.startswith("en/")
    liens = "\n".join(
        f'<a href="{href}"{courant if cle == meta.get("menu") else ""}>{texte}</a>' for cle, href, texte in (MENU_EN if anglais else MENU)
    )
    adresse = "/" if nom == "index" else f"/{nom}.html"
    francais = ANGLAIS[nom] if anglais else nom
    paire = next((en for en, fr in ANGLAIS.items() if fr == francais), None)
    adresse_fr = "/" if francais == "index" else f"/{francais}.html"
    autre = adresse_fr if anglais else f"/{paire or 'en/index'}.html"
    canonique = ""
    if DOMAINE and nom != "404":
        canonique = (
            f'<link rel="canonical" href="{SITE}{adresse}">\n'
            f'<meta property="og:url" content="{SITE}{adresse}">\n'
            f'<meta property="og:image" content="{SITE}/images/plisur_partage_1280x640.png">\n'
            '<meta property="og:image:alt" content="Plisur : une silhouette encapuchonnée devant une serrure éclairée">\n'
            '<meta name="twitter:card" content="summary_large_image">\n'
        )
        if paire:
            canonique += (
                f'<link rel="alternate" hreflang="fr" href="{SITE}{adresse_fr}">\n'
                f'<link rel="alternate" hreflang="en" href="{SITE}/{paire}.html">\n'
            )
        if anglais:
            canonique = canonique.replace(
                "Plisur : une silhouette encapuchonnée devant une serrure éclairée",
                "Plisur: a hooded figure in front of a lit keyhole",
            )
    if GOOGLE and nom == "index":
        canonique += f'<meta name="google-site-verification" content="{html.escape(GOOGLE, quote=True)}">\n'
    jsonld = ""
    if "jsonld" in meta:
        donnees = remplacer(json.dumps(meta["jsonld"], ensure_ascii=False))
        jsonld = f'<script type="application/ld+json">{donnees}</script>\n'
    page = gabarit
    for cle, valeur in [
        ("{titre}", html.escape(meta["titre"])),
        ("{description}", html.escape(meta["description"])),
        ("{canonique}", canonique),
        ("{jsonld}", jsonld),
        ("{liens}", liens),
        ("{autre}", autre),
        ("{contenu}", contenu.strip()),
    ]:
        page = page.replace(cle, valeur)
    page = remplacer(page)
    if nom == "404":
        page = page.replace("<head>\n", '<head>\n<meta name="robots" content="noindex">\n', 1)
    return page


def remplacer(texte):
    for cle, valeur in VALEURS.items():
        texte = texte.replace(cle, html.escape(valeur, quote=True))
    return texte


def security_txt():
    """RFC 9116, comme `cargo xtask security-txt` : à régénérer avant un an (pages.yml le fait chaque mois)."""
    import datetime

    expire = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0) + datetime.timedelta(days=364)
    return (
        f"Contact: https://github.com/{DEPOT}/security/advisories/new\n"
        f"Expires: {expire.strftime('%Y-%m-%dT%H:%M:%SZ')}\n"
        f"Policy: https://github.com/{DEPOT}/blob/main/SECURITY.md\n"
        f"Canonical: https://{DOMAINE or VALEURS['{domaine}']}{CHEMIN}/.well-known/security.txt\n"
        "Preferred-Languages: fr, en\n"
    )


def liens_internes(pages, fichiers):
    for nom, texte in pages.items():
        for href in re.findall(r'href="(/[^"#]*)', texte):
            cible = "index.html" if href == "/" else href.lstrip("/")
            if cible not in fichiers:
                erreur(f"{nom} : lien interne cassé {href}")


def sous_chemin(texte):
    """Les liens et images internes, écrits depuis la racine (« /aide.html »), ramenés sous PLISUR_CHEMIN."""
    return re.sub(r'(\s(?:href|src|srcset)=")/(?!/)', rf"\g<1>{CHEMIN}/", texte)


def main():
    gabarit = (ICI / "gabarit.html").read_text(encoding="utf-8")
    if SORTIE.exists():
        shutil.rmtree(SORTIE)
    (SORTIE / "images").mkdir(parents=True)
    pages = {}
    gabarit_en = (ICI / "gabarit_en.html").read_text(encoding="utf-8")
    (SORTIE / "en").mkdir()
    for chemin in sorted((ICI / "pages").rglob("*.html")):
        nom = chemin.relative_to(ICI / "pages").with_suffix("").as_posix()
        meta, contenu = lire_page(chemin)
        controler(nom, meta, contenu)
        contenu = contenu.replace("{clients}", (ICI / "pages" / "_clients.inc").read_text(encoding="utf-8").strip())
        pages[nom] = rendre(nom, meta, contenu, gabarit_en if nom.startswith("en/") else gabarit)
    for nom, texte in pages.items():
        (SORTIE / f"{nom}.html").write_text(sous_chemin(texte), encoding="utf-8")
    shutil.copy(ICI / "style.css", SORTIE / "style.css")
    for image in IMAGES:
        shutil.copy(RACINE / image, SORTIE / "images" / Path(image).name)
    shutil.copy(RACINE / "communication/gardien/favicon_site.ico", SORTIE / "favicon.ico")
    (SORTIE / ".nojekyll").write_text("", encoding="utf-8")
    (SORTIE / ".well-known").mkdir()
    (SORTIE / ".well-known" / "security.txt").write_text(security_txt(), encoding="utf-8")
    fichiers = {p.relative_to(SORTIE).as_posix() for p in SORTIE.rglob("*") if p.is_file()}
    liens_internes(pages, fichiers)
    robots = "User-agent: *\nAllow: /\n"
    if DOMAINE:
        if not CHEMIN:
            (SORTIE / "CNAME").write_text(DOMAINE + "\n", encoding="utf-8")
        adresses = "".join(
            f"<url><loc>{SITE}{'/' if n == 'index' else f'/{n}.html'}</loc></url>"
            for n in sorted(pages) if n != "404"
        )
        (SORTIE / "sitemap.xml").write_text(
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{adresses}</urlset>\n',
            encoding="utf-8",
        )
        robots += f"Sitemap: {SITE}/sitemap.xml\n"
    if not CHEMIN:  # les robots ne lisent que celui de la racine du domaine
        (SORTIE / "robots.txt").write_text(robots, encoding="utf-8")
    restes = sorted({m for p in pages.values() for m in re.findall(r"\{[a-z_]+\}", p)})
    if restes:
        erreur(f"variables non remplacées : {', '.join(restes)}")
    attente = "" if DOMAINE else " (aperçu : valeurs d'attente, PLISUR_DOMAINE non donnée)"
    print(f"site : {len(pages)} pages dans {SORTIE}{attente}")


if CHEMIN and not re.fullmatch(r"(/[A-Za-z0-9._-]+)+", CHEMIN):
    erreur(f"PLISUR_CHEMIN invalide : {CHEMIN} (attendu : /dossier)")

if __name__ == "__main__":
    main()
