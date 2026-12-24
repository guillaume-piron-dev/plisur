#!/usr/bin/env python3
"""Chaque chiffre annoncé, comparé à sa mesure.

    python revues/outils/chiffres.py [--journal <sortie de cargo test ou d'une chaîne de vérification>] ...

Les mesures viennent du code lui-même : ce que le banc attend (`xtask/src/main.rs`, `banc/machine.ps1`), les
vérifications de chaque essai, les clients du doc 17, les tests d'un fichier ; les nombres de tests du dépôt viennent
des journaux donnés (`TOTAL_TESTS_LINUX n`, `TOTAL_TESTS_WINDOWS n`, ou les lignes `test result:` de cargo).

Les annonces sont listées plus bas, une par une, avec le texte qui les entoure : une annonce introuvable veut dire que
le texte a changé, et le script le dit. Puis il cherche, dans ce qui décrit l'état présent (pas les journaux datés),
tout « N tests » ou « N vérifications » qu'il ne connaît pas, pour qu'aucun chiffre n'échappe à la comparaison.
Code de sortie : 0 si tout concorde, 1 sinon. Bibliothèque standard seulement.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

RACINE = Path(__file__).resolve().parents[2]


def lire(chemin):
    return (RACINE / chemin).read_text(encoding="utf-8")


def mesures(journaux):
    m = {}
    x = lire("xtask/src/main.rs")
    m["banc"] = int(re.search(r"const TOTAL_ATTENDU: usize = (\d+);", x)[1])
    for nom, n in re.findall(r'\("(essai_\w+\.sh)", (\d+), (?:true|false)\)', x):
        m[nom] = int(n)
    for nom, n in re.findall(r'compter\(&\w+, "([^"]+)", (\d+)\)', x):
        m[nom] = int(n)
    m["paquets"] = int(re.search(r"paquets : \{total\} vérifications réussies, (\d+) attendues", x)[1])
    m["paquets par système"] = int(re.search(r"compter\(&texte, nom, (\d+)\)", x)[1])
    m["machine"] = int(re.search(r"\[int\]\$Attendues = (\d+)", lire("banc/machine.ps1"))[1])
    m["systemd"] = len(re.findall(r"^\s*verif ", lire("banc/essais/essai_paquet_systemd.sh"), re.M))
    tableau = re.search(r"((?:^\|.*\n)+)", lire("docs/17_compatibilite_clients.md"), re.M)[1].splitlines()
    # Les clients vraiment essayés : une ligne « non mesuré » (FileZilla) n'en est pas un (relecture du 23/12, F13).
    m["clients"] = sum(1 for ligne in tableau[2:] if "non mesuré" not in ligne.lower())
    for f in ("crates/plisur_client/src/mcp.rs", "crates/plisur_client/src/classement.rs"):
        m[f"tests de {Path(f).name}"] = lire(f).count("#[test]")
    for j in journaux:
        t = Path(j).read_text(encoding="utf-8", errors="replace").replace("\x00", "")
        # Les chaînes de vérification écrivent TOTAL_TESTS (Linux, sous WSL) et TOTAL_TESTS_WINDOWS.
        for systeme, motif in (("linux", r"TOTAL_TESTS(?:_LINUX)? (\d+)"), ("windows", r"TOTAL_TESTS_WINDOWS (\d+)")):
            r = re.search(motif, t)
            if r:
                m[f"tests {systeme}"] = int(r[1])
    # Cohérence du banc : la somme de ses essais doit faire le total attendu.
    tableau_banc = re.findall(r'\("(essai_\w+\.sh)", (\d+), (?:true|false)\)', x)
    somme = m["banc SFTP"] + sum(int(n) for _, n in tableau_banc) + m["essai_sans_landlock.sh"]
    return m, somme


# (fichier, motif avec un groupe pour le nombre, mesure). Chaque motif doit se trouver au moins une fois.
ANNONCES = [
    ("README.md", r"\| (\d+) vérifications sur un vrai OpenSSH 10", "essai_plisur_admin.sh"),
    ("README.md", r"\| (\d+) vérifications avec de vrais UID", "essai_plisur_facteur.sh"),
    ("README.md", r"\| (\d+) vérifications sur Debian 13, Ubuntu 26\.04 et Fedora 43", "paquets"),
    ("README.md", r"(\d+) sous systemd", "systemd"),
    ("README.md", r"(\d+) sur une vraie machine Debian 13", "machine"),
    ("README.md", r"\*\*En chiffres :\*\* (\d+) tests", "tests linux"),
    ("README.md", r"· (\d+) vérifications de bout en bout", "banc"),
    ("README.md", r"\| (\d+) clients SFTP essayés", "clients"),
    ("CONTRIBUTING.md", r"puis le banc : (\d+) vérifications", "banc"),
    ("CONTRIBUTING.md", r"sous Linux, (\d+) tests", "tests linux"),
    ("CONTRIBUTING.md", r"sous Windows 11, (\d+) tests", "tests windows"),
    ("CONTRIBUTING.md", r"les (\d+) dans le conteneur", "tests linux"),
    ("CONTRIBUTING.md", r"the bench \((\d+) checks", "banc"),
    ("CONTRIBUTING.md", r"Linux, (\d+) tests;", "tests linux"),
    ("CONTRIBUTING.md", r"Windows 11,\s+(\d+) tests", "tests windows"),
    ("site/pages/index.html", r"banc : (\d+) vérifications réussies", "banc"),
    ("site/pages/index.html", r"réussies, (\d+) attendues", "banc"),
    ("communication/lisez_moi.md", r"le banc \((\d+) vérifications\)", "banc"),
    ("communication/presentation/deck.js", r"\"(\d+) vérifications au banc\"", "banc"),
    ("docs/19_partout_et_avec_tout_le_monde.md", r"essayé sur les deux le 22/12 ; (\d+) vérifications chacun le 24/12", "paquets par système"),
    ("communication/presentation/deck.js", r"\[\"(\d+)\", \"vérifications au banc aujourd", "banc"),
    ("docs/guides/guide_administrateur.md", r"\[paquets : (\d+) vérifications sur \d+, sur trois systèmes", "paquets"),
    ("docs/guides/guide_administrateur.md", r"; (\d+) sur \d+ sur une vraie machine Debian 13\]", "machine"),
    ("docs/guides/guide_administrateur.md", r"\[banc : sauvegarde, (\d+) vérifications sur \d+\]", "essai_sauvegarde.sh"),
    ("docs/guides/guide_administrateur.md", r"\[banc d'administration, (\d+) vérifications sur \d+", "essai_plisur_admin.sh"),
    ("docs/guides/guide_administrateur.md", r"\[banc : dérogation, (\d+) vérifications sur \d+\]", "essai_derogation.sh"),
    ("docs/guides/guide_administrateur.md", r"\[banc : client,\s+(\d+) vérifications sur \d+\]", "essai_client_plisur.sh"),
    ("docs/guides/guide_administrateur.md", r"\[banc : autorité, (\d+) vérifications sur \d+\]", "essai_autorite.sh"),
    ("docs/06_exigences_de_securite.md", r"banc `essai_autorite` \((\d+) vérifications\)", "essai_autorite.sh"),
    ("CONTRIBUTING.md", r"bench (\d+)/\d+;", "banc"),
    ("publication/lisez_moi.md", r"`cargo xtask conteneur` \((\d+)/\d+", "conteneur"),
    ("docs/18_parcours_de_bout_en_bout.md", r"\| (\d+) sur \d+ sur Debian 13, Ubuntu 26\.04", "paquets"),
    ("docs/18_parcours_de_bout_en_bout.md", r"propres ; (\d+) sur \d+ sur une vraie", "machine"),
    ("docs/18_parcours_de_bout_en_bout.md", r"; (\d+) sur \d+ sous systemd", "systemd"),
    ("docs/18_parcours_de_bout_en_bout.md", r"`restaurer` \(#31\) \| banc, (\d+) sur \d+", "essai_sauvegarde.sh"),
    ("docs/18_parcours_de_bout_en_bout.md", r"banc d'administration, (\d+) sur \d+", "essai_plisur_admin.sh"),
    ("docs/19_partout_et_avec_tout_le_monde.md", r"\*\*fait\*\* : essayé le 22/12 ; (\d+) vérifications le 24/12 \|", "paquets par système"),
    ("paquet/lisez_moi.md", r"\((\d+) vérifications chacun", "paquets par système"),
    ("paquet/lisez_moi.md", r"chacun, (\d+) en tout\)", "paquets"),
    ("conteneur/lisez_moi.md", r"\((\d+) vérifications\)", "conteneur"),
    ("docs/06_exigences_de_securite.md", r"banc `essai_conservation` \((\d+) vérifications\)", "essai_conservation.sh"),
    ("docs/16_outils_et_ia.md", r"\(23/12, #42\) : (\d+) tests", "tests de classement.rs"),
    ("docs/16_outils_et_ia.md", r"\(23/12, #43\) : (\d+) tests du protocole", "tests de mcp.rs"),
    ("docs/17_compatibilite_clients.md", r"essai_derogation\.sh`, (\d+) vérifications", "essai_derogation.sh"),
    ("docs/18_parcours_de_bout_en_bout.md", r"\*\*Tests unitaires et d'intégration\*\* : (\d+) aujourd'hui", "tests linux"),
    ("docs/18_parcours_de_bout_en_bout.md", r"`cargo xtask banc` : (\d+) vérifications", "banc"),
    ("docs/18_parcours_de_bout_en_bout.md", r"`cargo xtask conteneur` : (\d+)", "conteneur"),
    ("docs/18_parcours_de_bout_en_bout.md", r"`cargo xtask paquets` : (\d+)", "paquets"),
    ("docs/19_partout_et_avec_tout_le_monde.md", r"propres \((\d+) vérifications : installation", "paquets"),
]

# Ce qui raconte un moment passé, daté : ses chiffres sont ceux de ce moment-là.
HISTORIQUES = re.compile(r"^(revues/|docs/(decisions|08_|11_)|CHANGELOG)")
# Mentions vues une à une et laissées telles quelles : (fichier, extrait, raison).
ACCEPTEES = [
    ("CONTRIBUTING.md", "les 4 vérifications de `migrer`", "essai daté du 22/12, avant l'ajout de ces 4 vérifications"),
    ("communication/presentation/deck.js", "Sortie réelle du banc de test : 176", "capture datée : intégration continue du 23/12"),
    ("docs/19_partout_et_avec_tout_le_monde.md", "rien n'est critique. 8 tests", "compté à la main le 23/12 : 7 dans horloge.rs, 1 dans facteur.rs"),
    ("CONTRIBUTING.md", "bench 84/84 inside the container", "essai daté du 22/12 (version anglaise de la ligne ci-dessus)"),
    ("conteneur/lisez_moi.md", "essai_machine_conteneur.sh`, 14/14", "vraie machine Fedora 44, journal du 23/12 à 0 h 02 : 14 réussies, 14 attendues"),
    ("docs/guides/guide_administrateur.md", "SELinux strict : 14/14", "même essai que la ligne ci-dessus"),
]

# « N tests », « N vérifications », ou un résultat « N/N » (les deux nombres égaux, pas une date).
SANS_CHIFFRE = re.compile(r"\b(\d+) (tests?|vérifications?|checks)\b|\b(\d+)/(\3)\b(?!/)")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--journal", action="append", default=[], help="journal contenant TOTAL_TESTS_LINUX / TOTAL_TESTS_WINDOWS")
    args = a.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    m, somme = mesures(args.journal)
    ecarts = 0
    print("Mesures :")
    for k in sorted(m):
        print(f"  {k} = {m[k]}")
    if somme != m["banc"]:
        ecarts += 1
        print(f"ÉCART banc : la somme des essais fait {somme}, le total attendu {m['banc']}")
    print("\nAnnonces :")
    couvertes = set()
    for f, motif, cle in ANNONCES:
        texte = lire(f)
        trouvees = list(re.finditer(motif, texte))
        if not trouvees:
            ecarts += 1
            print(f"INTROUVABLE {f} : « {motif} » (le texte a changé : mettre la liste à jour)")
            continue
        for t in trouvees:
            ligne = texte[:t.start(1)].count("\n") + 1  # la ligne du nombre, pas celle du début du motif
            couvertes.add((f, ligne, int(t[1])))
            if cle not in m:
                print(f"NON MESURÉ  {f}:{ligne} : {t[1]} ({cle} : donner le journal)")
            elif int(t[1]) == m[cle]:
                print(f"ok          {f}:{ligne} : {t[1]} ({cle})")
            else:
                ecarts += 1
                print(f"ÉCART       {f}:{ligne} : annoncé {t[1]}, mesuré {m[cle]} ({cle})")
    print("\nChiffres de l'état présent qui ne sont pas dans la liste (à classer ou à dater) :")
    suivis = subprocess.run(["git", "ls-files"], cwd=RACINE, capture_output=True, text=True, check=True).stdout.split()
    publics = [f for f in suivis if (f.endswith(".md") or f.startswith("site/pages/") or f.endswith("deck.js"))
               and not HISTORIQUES.match(f)]
    for f in publics:
        for n, ligne in enumerate(lire(f).splitlines(), 1):
            for t in SANS_CHIFFRE.finditer(ligne):
                acceptee = any(f == a and e in ligne for a, e, _ in ACCEPTEES)
                nombre = int(t[1] or t[3])
                if (f, n, nombre) not in couvertes and nombre >= 2 and not acceptee:
                    print(f"  {f}:{n} : …{ligne[max(0, t.start() - 50):t.end() + 30]}…")
    print(f"\n{ecarts} écart(s)")
    sys.exit(1 if ecarts else 0)


if __name__ == "__main__":
    main()
