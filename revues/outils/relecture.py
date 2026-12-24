#!/usr/bin/env python3
"""Relecture outillée de ce qui sera public (Guillaume, 22/12 : « pas une coquille »).

LanguageTool, en local et sans rien envoyer ailleurs, sur chaque fichier `.md` suivi par git, les pages du site, les
textes de la présentation (`communication/presentation/deck.js`) et les cartons de la vidéo
(`communication/video/montage.py`). Le français et l'anglais sont reconnus paragraphe par paragraphe.

    java -cp languagetool-server.jar org.languagetool.server.HTTPServer --port 8081      (LanguageTool 6.6)
    python revues/outils/relecture.py --sortie <rapport.md> [--serveur http://localhost:8081]

Le rapport liste, fichier par fichier et ligne par ligne, ce que LanguageTool signale, puis les mots qu'il ne
connaît pas, du plus fréquent au plus rare : une coquille apparaît en général une fois ; un terme du projet, plusieurs.
Les mots du projet (`mots_du_projet.txt`, à côté) ne sont plus signalés. Bibliothèque standard seulement.
"""
import argparse
import json
import re
import subprocess
import sys
import urllib.parse
import urllib.request
from collections import Counter, defaultdict
from pathlib import Path

RACINE = Path(__file__).resolve().parents[2]
ICI = Path(__file__).resolve().parent

# Choix typographiques du projet, pas des fautes : espace ordinaire avant « : ; ! ? », apostrophe droite, guillemets
# droits dans les exemples ; et le bruit des tableaux découpés en cellules.
ECARTEES = {
    "fr": [
        "FRENCH_WHITESPACE", "APOS_TYP", "UPPERCASE_SENTENCE_START", "WHITESPACE_RULE", "TYPOGRAPHY_QUOTES",
        "FR_PUNCT_SPACE_BEFORE", "ESPACE_APRES_POINT", "POINT_VIRGULE_PREMIUM", "DOUBLE_PUNCTUATION", "PUNCTUATION_PARAGRAPH_END",
        # Style, pas fautes : chiffres en chiffres dans un texte technique, répétitions voulues, registre, cellules sans point.
        "NOMBRES_EN_LETTRES_2", "NOMBRES_EN_LETTRES_2_IMPROVED", "OU_LEQUEL", "POINT", "DOUBLES_ESPACES",
    ],
    "en": ["UPPERCASE_SENTENCE_START", "WHITESPACE_RULE", "EN_QUOTES", "PUNCTUATION_PARAGRAPH_END", "DASH_RULE"],
}
STYLE = re.compile(r"^FR_REPEATEDWORDS_|^REP_")
ORTHOGRAPHE = {"FR_SPELLING_RULE", "MORFOLOGIK_RULE_EN_US", "HUNSPELL_RULE"}
MARQUES_EN = re.compile(r"\b(the|and|of|is|are|with|this|that|for|you|your|it|on|in|to|be|not)\b", re.I)
MARQUES_FR = re.compile(r"\b(le|la|les|des|est|sont|avec|pour|une|un|du|dans|sur|ne|pas|qui|que|et)\b", re.I)


def mots_du_projet():
    f = ICI / "mots_du_projet.txt"
    if not f.exists():
        return set()
    return {l.strip().lower() for l in f.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("#")}


def langue(texte):
    en, fr = len(MARQUES_EN.findall(texte)), len(MARQUES_FR.findall(texte))
    return "en" if en > fr else "fr"


def propre_ligne(l):
    """Du Markdown en texte : le code devient « Code » (un nom ordinaire, pour que la phrase reste une phrase), les
    liens leur texte, sans balises ni marques. Marche sur un paragraphe entier : un code peut couper une ligne."""
    l = re.sub(r"`[^`]*`", "Code", l)
    l = re.sub(r"!\[([^\]]*)\]\([^)]*\)", r"\1", l)
    l = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", l)
    l = re.sub(r"<[^>]+>", " ", l)
    l = re.sub(r"https?://\S+", "Code", l)
    l = re.sub(r"^\s{0,3}(#{1,6}|>|[-*+]|\d+\.)\s+", "", l, flags=re.M)
    l = l.replace("**", "").replace("~~", "")
    l = re.sub(r"(?<!\w)[*_](\S[^*_\n]*\S|\S)[*_](?!\w)", r"\1", l)
    l = re.sub(r"[ \t]+", " ", l)
    return re.sub(r" *\n *", "\n", l).strip()


def paragraphes_markdown(texte):
    """(numéro de la première ligne, texte) pour chaque paragraphe ou cellule de tableau, hors blocs de code."""
    sortie, courant, debut, code = [], [], 0, False
    for n, ligne in enumerate(texte.splitlines(), 1):
        if ligne.strip().startswith("```"):
            code = not code
            if courant:
                sortie.append((debut, "\n".join(courant)))
                courant = []
            continue
        if code:
            continue
        if ligne.lstrip().startswith("|"):
            if courant:
                sortie.append((debut, propre_ligne("\n".join(courant))))
                courant = []
            if not re.fullmatch(r"[\s|:\-]+", ligne):
                for cellule in re.split(r"(?<!\\)\|", ligne.strip().strip("|")):
                    sortie.append((n, propre_ligne(cellule)))
            continue
        if not ligne.strip() or re.match(r"\s{0,3}(#{1,6}\s|[-*+]\s|\d+\.\s)", ligne):
            # Une ligne vide, un titre ou un élément de liste commence un nouveau paragraphe.
            if courant:
                sortie.append((debut, propre_ligne("\n".join(courant))))
                courant = []
            if not ligne.strip():
                continue
        if not courant:
            debut = n
        courant.append(ligne)
    if courant:
        sortie.append((debut, propre_ligne("\n".join(courant))))
    return sortie


def paragraphes_html(texte):
    texte = re.sub(r"<(script|style|pre)[\s\S]*?</\1>", "", texte)
    sortie = []
    for n, ligne in enumerate(texte.splitlines(), 1):
        t = re.sub(r"<!--[\s\S]*?-->", "", ligne)
        t = re.sub(r"<[^>]+>", " ", t)
        t = re.sub(r"\{[a-z_]+\}", "", t).replace("&nbsp;", " ").replace("&amp;", "&")
        t = re.sub(r"\s+", " ", t).strip()
        if t:
            sortie.append((n, t))
    return sortie


def chaines(texte):
    """Textes entre guillemets d'un script (présentation, vidéo) : au moins trois mots."""
    sortie = []
    for n, ligne in enumerate(texte.splitlines(), 1):
        for m in re.finditer(r'"((?:[^"\\]|\\.)*)"', ligne):
            t = m.group(1).replace("\\n", " ").replace('\\"', '"')
            if len(t.split()) >= 3 and not re.search(r"[{}<>=;]|\.(png|mp4|pptx)\b", t):
                sortie.append((n, t))
    return sortie


def barres_dans_les_tableaux(texte):
    """Une barre `|` non échappée dans un code d'une ligne de tableau coupe la cellule sur GitHub : il faut `\\|`."""
    sortie, code = [], False
    for n, ligne in enumerate(texte.splitlines(), 1):
        if ligne.strip().startswith("```"):
            code = not code
        elif not code and ligne.lstrip().startswith("|"):
            for m in re.finditer(r"`([^`]*)`", ligne):
                if re.search(r"(?<!\\)\|", m[1]):
                    sortie.append((n, m[0]))
    return sortie


def serveur_local(serveur):
    """Le serveur LanguageTool doit être local (http ou https vers ce poste) : les documents ne partent nulle part."""
    u = urllib.parse.urlsplit(serveur)
    if u.scheme not in ("http", "https") or u.hostname not in ("localhost", "127.0.0.1", "::1"):
        raise SystemExit(f"serveur refusé : {serveur} (http ou https vers localhost seulement)")
    return serveur.rstrip("/")


def verifier(serveur, texte, lang):
    donnees = urllib.parse.urlencode({
        "text": texte,
        "language": "fr" if lang == "fr" else "en-US",
        "disabledRules": ",".join(ECARTEES[lang]),
    }).encode()
    # Adresse déjà vérifiée par serveur_local (http ou https vers ce poste seulement).
    with urllib.request.urlopen(urllib.request.Request(serveur + "/v2/check", donnees), timeout=120) as r:  # nosemgrep: python.lang.security.audit.dynamic-urllib-use-detected.dynamic-urllib-use-detected
        return json.load(r)["matches"]


def fichiers():
    suivis = subprocess.run(["git", "ls-files"], cwd=RACINE, capture_output=True, text=True, check=True).stdout.split()
    for f in suivis:
        if f.endswith(".md"):
            yield f, paragraphes_markdown
        elif f.startswith("site/pages/") and f.endswith(".html"):
            yield f, paragraphes_html
        elif f in ("communication/presentation/deck.js", "communication/video/montage.py"):
            yield f, chaines


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--serveur", default="http://localhost:8081")
    a.add_argument("--sortie", required=True)
    args = a.parse_args()
    args.serveur = serveur_local(args.serveur)
    connus = mots_du_projet()
    remarques = defaultdict(list)
    inconnus = Counter()
    premiere = {}
    regles = Counter()
    n_par = 0
    for f, lecteur in fichiers():
        texte = (RACINE / f).read_text(encoding="utf-8", errors="replace")
        if f.endswith(".md"):
            for n, extrait in barres_dans_les_tableaux(texte):
                remarques[f].append(f"- {n} · `TABLEAU` · « {extrait[:60]} » : barre non échappée dans un code de tableau → \\|")
        paquets = defaultdict(list)  # langue -> [(ligne, paragraphe)]
        for ligne, p in lecteur(texte):
            if len(p.split()) >= 3:
                n_par += 1
                paquets[langue(p)].append((ligne, p))
        for lang, liste in paquets.items():
            # Une requête par lot d'environ 20 000 caractères : le coût d'une requête dépend peu de sa longueur.
            lots, lot, taille = [], [], 0
            for x in liste:
                if lot and taille + len(x[1]) > 20000:
                    lots.append(lot)
                    lot, taille = [], 0
                lot.append(x)
                taille += len(x[1]) + 2
            if lot:
                lots.append(lot)
            for lot in lots:
                corps, debuts = "", []
                for ligne, p in lot:
                    debuts.append((len(corps), ligne, p))
                    corps += p + "\n\n"
                # LanguageTool compte en unités UTF-16 (Java) : un caractère hors du plan de base en vaut deux.
                vers_python = []
                for i, c in enumerate(corps):
                    vers_python.extend([i] * (2 if ord(c) > 0xFFFF else 1))
                vers_python.append(len(corps))
                for m in verifier(args.serveur, corps, lang):
                    if STYLE.match(m["rule"]["id"]):
                        continue
                    o = vers_python[m["offset"]]
                    m["length"] = vers_python[min(m["offset"] + m["length"], len(vers_python) - 1)] - o
                    d, ligne, p = max((x for x in debuts if x[0] <= o), key=lambda x: x[0])
                    o -= d
                    if o + m["length"] > len(p):
                        continue  # porte sur la jointure entre deux paragraphes
                    mot = p[o:o + m["length"]]
                    regle = m["rule"]["id"]
                    ici = ligne + p[:o].count("\n")
                    if regle in ORTHOGRAPHE:
                        if mot.lower() in connus or re.search(r"[\d_/\\.@]|[a-z][A-Z]", mot):
                            continue
                        inconnus[mot] += 1
                        premiere.setdefault(mot, f"{f}:{ici}")
                        if inconnus[mot] > 1:
                            continue
                    regles[regle] += 1
                    contexte = p[max(0, o - 40):o + m["length"] + 40].replace("\n", " ")
                    propositions = ", ".join(r["value"] for r in m.get("replacements", [])[:3])
                    remarques[f].append(f"- {ici} · `{regle}` · « {mot} » : {m['message']} → {propositions}\n  > {contexte}")
        print(f"{f} : {len(remarques[f])} remarque(s)", file=sys.stderr, flush=True)
    with open(args.sortie, "w", encoding="utf-8") as s:
        s.write(f"# Relecture LanguageTool\n\n{n_par} paragraphes relus.\n\n## Règles\n\n")
        for r, n in regles.most_common():
            s.write(f"- `{r}` : {n}\n")
        s.write("\n## Mots inconnus, du plus fréquent au plus rare\n\n")
        for mot, n in sorted(inconnus.items(), key=lambda x: (-x[1], x[0].lower())):
            s.write(f"- {mot} ({n}) — {premiere[mot]}\n")
        s.write("\n## Par fichier\n")
        for f in sorted(remarques):
            if remarques[f]:
                s.write(f"\n### {f}\n\n" + "\n".join(remarques[f]) + "\n")
    print(f"rapport : {args.sortie} ; {sum(len(v) for v in remarques.values())} remarque(s)", file=sys.stderr)


if __name__ == "__main__":
    main()
