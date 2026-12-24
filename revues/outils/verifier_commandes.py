"""Les commandes citées dans la documentation existent-elles encore ?

Chaque commande `plisur…` des fichiers Markdown et HTML donnés (les guides par défaut) est comparée au texte d'aide
du programme (la constante AIDE de son main.rs) : ses sous-commandes doivent former une ligne d'aide, et chacune de
ses options doit y figurer. Lit les sources, sans rien compiler ni lancer.

    python -I -X utf8 -B revues/outils/verifier_commandes.py                      # les guides
    python -I -X utf8 -B revues/outils/verifier_commandes.py 'docs/*.md' 'README*.md' 'site/**/*.html'

Code de sortie : 0 sans écart, 1 sinon. Pour essayer l'outil lui-même : `revues/outils/piege_commandes.md` (une option mal
écrite, une sous-commande inventée, une commande retirée) doit donner 3 écarts, et ses trois lignes justes aucun.
"""
import glob
import os
import re
import sys

RACINE = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SOURCES = {
    "plisur": "crates/plisur_client/src/main.rs",
    "plisur-admin": "crates/plisur_admin/src/main.rs",
    "plisur-agent": "crates/plisur_client/src/agent.rs",
    "plisur-mcp": "crates/plisur_client/src/serveur_mcp.rs",
    "plisur-facteur": "crates/plisur_facteur/src/main.rs",
}
# Pages gardées pour mémoire, dont les commandes n'existent plus (aucune dans cette copie).
POUR_MEMOIRE: set[str] = set()
PROGRAMME = r"(plisur(?:-admin|-agent|-mcp|-facteur)?)"


def aide(binaire):
    texte = open(os.path.join(RACINE, SOURCES[binaire]), encoding="utf-8").read()
    m = re.search(r'const AIDE: &str = "(.*?)";', texte, re.S)
    if not m:
        sys.exit(f"pas de constante AIDE dans {SOURCES[binaire]}")
    return m.group(1).replace("\\\n", " ").replace("\\n", "\n").replace('\\"', '"')


def formes(binaire):
    """(mots fixes, options) pour chaque ligne d'usage ; « a|b » donne une forme par mot."""
    out = []
    for ligne in aide(binaire).split("\n"):
        ligne = ligne.strip()
        if ligne.startswith("usage : "):
            ligne = ligne[len("usage : "):]
        if not (ligne == binaire or ligne.startswith(binaire + " ")):
            if out and ligne.startswith(("[", "(")):  # ligne de suite : ses options vont à la forme d'avant
                out[-1][1].update(re.findall(r"--[a-z][a-z-]*", ligne))
            continue
        ligne = re.split(r"\s{3,}", ligne)[0]  # la description suit plusieurs espaces
        corps = ligne[len(binaire):].replace("[--dossier <d>]", "")
        options = set(re.findall(r"--[a-z][a-z-]*", ligne))
        mots = []
        for w in corps.split():
            if w.startswith(("<", "[", "--", "(", "|")):
                break
            mots.append(w)
        variantes = [[]]
        for w in mots:
            variantes = [v + [a] for v in variantes for a in w.split("|") if a]
        out.extend((v, options) for v in variantes)
        for autre in re.findall(r"\|\s*([a-z][a-z-]*)(?=\s*<|\s*$)", corps):  # « revoquer <nom> | retablir <nom> »
            out.append((mots[:-1] + [autre], options))
    return out


def commandes(fichier):
    for n, ligne in enumerate(open(fichier, encoding="utf-8"), 1):
        s = ligne.strip()
        if "retiré" in s or "retirée" in s:
            continue
        m = None if "`" in s else re.match(r"^(?:sudo )?" + PROGRAMME + r"(\s.*)?$", s)
        if m:
            yield n, m.group(1), (m.group(2) or "").strip()
        for m in re.finditer(r"`(?:sudo )?" + PROGRAMME + r"(?:\s([^`]*))?`", ligne):
            if re.match(r"[ ,(]*(?:devenu|aujourd'hui) ", ligne[m.end():]):
                continue  # un ancien nom, suivi du nouveau : « `x` (devenu `y`) »
            if re.match(r" ?\(à venir", ligne[m.end():]):
                continue  # une commande prévue, pas encore écrite : « `x` (à venir) »
            yield n, m.group(1), (m.group(2) or "").strip()
        for m in re.finditer(r"<code>(?:sudo )?" + PROGRAMME + r"(?:\s([^<]*))?</code>", ligne):
            yield n, m.group(1), (m.group(2) or "").strip()


def verifier(motifs):
    connues = {b: formes(b) for b in SOURCES}
    ecarts, vues = [], 0
    fichiers = sorted({f for m in motifs for f in glob.glob(os.path.join(RACINE, m), recursive=True)})
    for chemin in fichiers:
        relatif = os.path.relpath(chemin, RACINE).replace(os.sep, "/")
        if relatif in POUR_MEMOIRE:
            continue
        if relatif.endswith("piege_commandes.md") and not any(m.endswith("piege_commandes.md") for m in motifs):
            continue  # le fichier piège ne compte que s'il est demandé
        for n, binaire, reste in commandes(chemin):
            reste = re.split(r"\s#|\||>|;|&lt;|&gt;", reste)[0]
            mots = re.sub(r"--dossier \S+", "", reste).split()
            fixes = []
            for w in mots:
                if w.startswith(("<", "-", "(", "/", "SHA256", "…")) or "." in w or ":" in w or w[:1].isupper() or w.isdigit():
                    break
                fixes.append(w)
            options = [w.split("=")[0] for w in mots if w.startswith("--")]
            if not fixes and not options:
                continue
            vues += 1
            candidats = sorted((c for c in connues[binaire] if fixes[: len(c[0])] == c[0]), key=lambda c: -len(c[0]))
            if candidats:
                v = candidats[0][0]
                # plusieurs lignes d'aide pour les mêmes sous-commandes : leurs options s'ajoutent
                o = set().union(*(c[1] for c in candidats if c[0] == v))
                inconnues = [x for x in options if x not in o]
                if inconnues:
                    ecarts.append(f"{relatif}:{n}  {binaire} {' '.join(fixes)} : options absentes de l'aide {inconnues}")
            elif any(c[0][: len(fixes)] == fixes for c in connues[binaire]):
                pass  # un groupe de commandes nommé seul (« plisur-admin autorite »)
            else:
                ecarts.append(f"{relatif}:{n}  {binaire} {' '.join(fixes)} : aucune ligne d'aide")
    return fichiers, vues, ecarts


def main():
    motifs = sys.argv[1:] or ["docs/guides/*.md"]
    fichiers, vues, ecarts = verifier(motifs)
    for e in ecarts:
        print("ÉCART", e)
    print(f"{len(fichiers)} fichiers, {vues} commandes, {len(ecarts)} écart(s)")
    return 1 if ecarts else 0


if __name__ == "__main__":
    sys.exit(main())
