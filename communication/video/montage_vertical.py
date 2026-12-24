#!/usr/bin/env python3
"""La vidéo en vertical (1080 x 1920, 9:16) pour les Reels et les stories (kit de lancement, ticket #27).

Mêmes scènes, mêmes durées et même bande son que `montage.py` (les arrivées de fichiers tombent sur les mêmes cloches) ;
seule la mise en page change : l'illustration en haut, le texte en bas. La sortie du banc montre le nom de chaque
vérification sans son détail, pour rester lisible sur un téléphone.

    python3 montage_vertical.py <sortie> [--images 30,300,...]

puis, dans <sortie> : `ffmpeg -f concat -safe 0 -i scenes.txt -c copy muet.mp4` et
`ffmpeg -i muet.mp4 -i <son.wav ou la vidéo 16:9> -map 0:v -map 1:a -c:v copy -c:a aac -b:a 192k -shortest plisur_video_vertical.mp4`.
"""
import copy
import os
import sys

import cv2
import numpy as np
from PIL import ImageFont

ICI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, ICI)
import montage as m  # noqa: E402

m.W, m.H = 1080, 1920  # les outils de montage.py lisent W et H à chaque appel
# Lisibilité : 1080 px de large font environ 6,4 cm sur un téléphone ; à 30 cm, une capitale couvre 16 minutes d'arc
# dès 33 px (marque/lisez_moi.md, « Lisibilité ») : rien sous 36 px ici, m.bloc() le vérifie.
m.MIN_TEXTE = 36
m._VOILE.clear()
W, H = m.W, m.H
NUIT, CREME, OR, LAVANDE, ROSE, GRIS = m.NUIT, m.CREME, m.OR, m.LAVANDE, m.ROSE, m.GRIS
TITRE = ImageFont.truetype(m.POLICES + "InterDisplay-Bold.otf", 70)
SOUS = ImageFont.truetype(m.POLICES + "Inter-Medium.otf", 40)
PETIT = ImageFont.truetype(m.POLICES + "Inter-Medium.otf", 40)
TAILLE_MONO = 40
LARGE = 940  # largeur des titres
X = 50       # marge gauche des titres (le bloc a 30 px de marge interne)


def centre_x(bloc):
    return (W - bloc.shape[1]) // 2


def fond_nuit(graine, poses):
    return cv2.add(np.full((H, W, 3), NUIT[::-1], np.uint8), m.degager(m.etoiles_fond(graine), poses))


def scene_un(g):
    t1 = m.bloc([("Chaque jour, vos partenaires vous déposent des fichiers.", TITRE, CREME, 0)], LARGE)
    cloches = [20, 40, 60, 80, 100]
    departs = [(112, 2), (126, 1), (140, 3)]

    def image(t):
        k = m.lisse(t / 180)
        s = m.mel(1.05, 0.85, k)
        img, ecran = g.vue(s, m.mel((450.0, 520.0), (705.0, 700.0), k), m.mel((560.0, 760.0), (540.0, 720.0), k))
        for i, c in enumerate(cloches):
            if t >= c and i + 1 < len(m.ETOILES):
                u = m.lisse((t - c) / 18)
                a, b = ecran(m.ETOILES[i]), ecran(m.ETOILES[i + 1])
                fin = (a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u)
                calque = img.copy()
                cv2.line(calque, (int(a[0]), int(a[1])), (int(fin[0]), int(fin[1])), m.bgr(OR), 2, cv2.LINE_AA)
                img = cv2.addWeighted(calque, 0.8, img, 0.2, 0)
        img = m.halo(img, 222, 0.35)
        for i, c in enumerate(cloches):
            if t >= c - 2:
                x, y = ecran(m.ETOILES[i])
                flash = np.exp(-(t - c) / 10) if t >= c else m.lisse((t - c + 2) / 2)
                m.eclat(img, x, y, 24 * s * (1 + 0.5 * flash), OR, 0.3 + 0.55 * flash + 0.06 * np.sin(t / 7 + i * 1.7))
        for depart, e in departs:
            if t > depart:
                u = m.doux((t - depart) / 80)
                x, y = ecran(m.trajet(m.ETOILES[e], m.FERMOIR, u))
                m.poser_fichier(img, x, y, s * (0.7 + 0.5 * m.lisse((t - depart) / 10)), 0.0, m.lisse((t - depart) / 8))
        img = m.voile(img, "bas")
        m.poser(img, t1, X, 1420 - int(8 * m.lisse((t - 24) / 18)), m.apparition(t, 24, 176))
        return m.entree_sortie(img, t, m.DUREES["un"])
    return image


def scene_deux():
    t1 = m.bloc([("Depuis 2023, quatre logiciels de transfert très répandus ont été piratés.", TITRE, CREME, 0)], LARGE)
    t2 = m.bloc([("Sur le serveur, les fichiers étaient en clair.", TITRE, ROSE, 0)], LARGE)
    fond = fond_nuit(3, [(t1, X, 170), (t2, X, 1360)])
    # Noms courts, comme dans la vidéo 16:9 : en 40 px, un nom long ne tient pas dans la carte.
    fichiers = ["facture-12.pdf", "livraisons.csv", "plans-v4.dwg", "paie-nov.xlsx", "commande-193.xml"]
    from PIL import Image, ImageDraw
    mono, mono_b = ImageFont.truetype(m.MONO, TAILLE_MONO), ImageFont.truetype(m.MONO_B, TAILLE_MONO)
    f_entete = ImageFont.truetype(m.POLICES + "Inter-Medium.otf", 40)
    pas = 92
    cw, ch = 900, 110 + 92 * 5 + 10
    cx, cy = (W - cw) // 2, 640
    d0 = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    for nom in fichiers:
        assert 40 + d0.textlength(nom, font=mono) + 40 + d0.textlength("en clair", font=mono_b) + 40 <= cw, nom

    def carte(t):
        lu = [(t - 70 - 12 * k) for k in range(len(fichiers))]
        im = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((0, 0, cw - 1, ch - 1), 26, fill="#151A44", outline="#2F376F", width=3)
        d.text((40, 30), "serveur de transfert", font=f_entete, fill=GRIS)
        for k, nom in enumerate(fichiers):
            y = 110 + k * pas
            if lu[k] > 0:
                a = m.lisse(lu[k] / 8)
                d.rounded_rectangle((20, y - 14, cw - 20, y + 60), 12, fill=(208, 108, 138, int(70 * a)))
            d.text((40, y), nom, font=mono, fill=CREME)
            etat = "LU" if lu[k] > 0 else "en clair"
            d.text((cw - 40, y), etat, font=mono_b, fill=ROSE if lu[k] > 0 else GRIS, anchor="ra")
        return np.array(im)

    def image(t):
        img = fond.copy()
        m.poser(img, carte(t), cx, cy + int(10 * (1 - m.lisse((t - 6) / 20))), m.lisse((t - 6) / 20))
        if 66 <= t <= 150:
            y = int(cy + 100 + (t - 66) / 72 * pas * len(fichiers))
            if y < cy + ch - 20:
                cv2.line(img, (cx + 14, y), (cx + cw - 14, y), m.bgr(ROSE), 3, cv2.LINE_AA)
        m.poser(img, t1, X, 170, m.apparition(t, 14, 200))
        m.poser(img, t2, X, 1360, m.apparition(t, 118, 200))
        return m.entree_sortie(m.halo(img, 230, 0.5), t, m.DUREES["deux"])
    return image


def scene_trois(g):
    t1 = m.bloc([("Avec Plisur, chaque fichier est chiffré dès son arrivée.", TITRE, CREME, 0)], LARGE)
    t2 = m.bloc([("Pour son destinataire,", TITRE, CREME, 0), ("et lui seul.", TITRE, OR, 0)], LARGE)
    t3 = m.bloc([("Piraté, le serveur ne livre aucun fichier déjà déposé.", TITRE, CREME, 14), ("Il n'a pas la clé.", SOUS, OR, 0)], LARGE)
    fichiers = [(69, 154, 2), (199, 259, 1), (239, 299, 3)]  # mêmes images que montage.py : mêmes cloches

    def image(t):
        k = m.lisse(t / 360)
        s = m.mel(0.78, 0.98, k)
        img, ecran = g.vue(s, m.mel((705.0, 775.0), (704.0, 620.0), k), m.mel((540.0, 700.0), (540.0, 700.0), k))
        img = m.halo(img, 222, 0.35)
        fx, fy = ecran(m.FERMOIR)
        arrivees = [a for _, a, _ in fichiers if t >= a]
        if arrivees:
            m.eclat(img, fx, fy, 60 * s, OR, 0.35 * m.lisse((t - arrivees[0]) / 20) + 0.05 * np.sin(t / 9))
        for depart, arrivee, e in fichiers:
            if depart < t < arrivee:
                u = m.doux((t - depart) / (arrivee - depart))
                for j in range(1, 5):
                    uj = m.doux((t - depart - 3 * j) / (arrivee - depart))
                    if uj > 0:
                        x, y = ecran(m.trajet(m.ETOILES[e], m.FERMOIR, uj))
                        m.eclat(img, x, y, 14 * s, OR, 0.22 * (5 - j) / 4)
                x, y = ecran(m.trajet(m.ETOILES[e], m.FERMOIR, u))
                reste = arrivee - t
                m.poser_fichier(img, x, y, s * (0.7 + 0.55 * m.lisse((t - depart) / 10)) * m.lisse(reste / 12) ** 0.6,
                                m.lisse((22 - reste) / 14), m.lisse((t - depart) / 8))
            if 0 <= t - arrivee < 40:
                d = t - arrivee
                m.eclat(img, fx, fy, 110 * s, OR, 1.3 * np.exp(-d / 9))
                m.anneau(img, fx, fy, (12 + 150 * m.lisse(d / 30)) * s, OR, 0.8 * (1 - m.lisse(d / 34)))
        img = m.voile(img, "bas")
        for bl, d, f in ((t1, 36, 150), (t2, 160, 248), (t3, 258, 356)):
            m.poser(img, bl, X, 1400 - int(8 * m.lisse((t - d) / 18)), m.apparition(t, d, f))
        return m.entree_sortie(img, t, m.DUREES["trois"])
    return image


def lignes_courtes(lignes):
    """La vraie sortie du banc, réduite au nom de chaque vérification (le détail ne tient pas en largeur de téléphone)."""
    sortie = []
    for tag, texte in lignes:
        if tag == "OK":
            texte = texte.partition(" · ")[0]
        elif texte.startswith("client:"):
            texte = texte.split(",")[0].split(" Debian")[0]  # « client: OpenSSH_10.0p2 »
        elif "réussies" in texte:  # « banc : 211 vérifications réussies, 211 attendues », sans le mot répété
            texte = texte.replace(" vérifications réussies", " réussies")
        sortie.append((tag, texte))
    return sortie


def scene_quatre():
    from terminal_banc import LIGNES, terminal
    lignes = lignes_courtes(LIGNES)
    titre = m.bloc([("Ne nous croyez pas : vérifiez.", TITRE, CREME, 0)], LARGE)
    legende = m.bloc([("Sortie réelle du banc de test (extrait), 24/12/2026", PETIT, LAVANDE, 0)],
                     LARGE, ombre=False)
    yt = 660
    entete = "banc de test · 24/12/2026"
    essai = terminal(lignes, largeur=1000, taille=TAILLE_MONO, entete=entete, taille_entete=m.MIN_TEXTE)
    yl = yt + essai.size[1] + 24  # sous le terminal
    fond = fond_nuit(11, [(titre, X, 520), (legende, X, yl)])
    commande = lignes[0][1]
    cache = {}

    def image(t):
        img = fond.copy()
        m.poser(img, titre, X, 520, m.apparition(t, 4, 400))
        tape = int(np.clip((t - 16) / 22, 0, 1) * len(commande))
        n = 1 + max(0, (t - 46) // 14 + 1) if t >= 46 else 1
        n = min(n, len(lignes))
        cle = (tape, n)
        if cle not in cache:
            vues = [("$", commande[:tape])] + list(lignes[1:n if t >= 46 else 1])
            cache[cle] = np.array(terminal(vues, largeur=1000, taille=TAILLE_MONO, entete=entete,
                                           taille_entete=m.MIN_TEXTE).convert("RGBA"))
        m.poser(img, cache[cle], 40, yt, m.lisse((t - 4) / 12))
        m.poser(img, legende, X, yl, m.apparition(t, 30, 400))
        return m.entree_sortie(m.halo(img, 225, 0.6), t, m.DUREES["quatre"])
    return image


def scene_cinq(g):
    mot = m.bloc([("Plisur", ImageFont.truetype(m.POLICES + "InterDisplay-Bold.otf", 150), CREME, 0)], 900, ombre=False)
    f_accroche = ImageFont.truetype(m.POLICES + "Inter-Medium.otf", 46)
    accroche = m.bloc([("Le serveur SFTP", f_accroche, OR, 0)], 900, ombre=False)
    accroche2 = m.bloc([("qui ne garde rien en clair.", f_accroche, OR, 0)], 900, ombre=False)
    preuves = m.bloc([("Post-quantique, libre et vérifiable", PETIT, LAVANDE, 0)], 1000, ombre=False)
    signe = m.bloc([("Guillaume Piron", PETIT, GRIS, 0)], 900, ombre=False)
    poses = [(mot, centre_x(mot), 1110), (accroche, centre_x(accroche), 1320), (accroche2, centre_x(accroche2), 1376),
             (preuves, centre_x(preuves), 1520), (signe, centre_x(signe), 1700)]
    g = copy.copy(g)
    g.etoiles = m.degager(g.etoiles, poses)

    def image(t):
        k = m.lisse((t - 48) / 50)
        s = m.mel(0.9, 0.62, k)
        img, ecran = g.vue(s, m.mel((704.0, 640.0), (705.0, 775.0), k), m.mel((540.0, 760.0), (540.0, 640.0), k))
        img = m.halo(img, 222, 0.35)
        fx, fy = ecran(m.FERMOIR)
        m.eclat(img, fx, fy, 60 * s, OR, 0.35 + 0.05 * np.sin(t / 9))
        for (bl, x, y), d in zip(poses, (96, 112, 112, 128, 140)):
            m.poser(img, bl, x, y, m.lisse((t - d) / 16))
        return m.entree_sortie(img, t, m.DUREES["cinq"], f=12)
    return image


def main():
    sortie = sys.argv[1]
    os.makedirs(sortie, exist_ok=True)
    g = m.Gardien(m.ILLUSTRATION)
    scenes = {"un": scene_un(g), "deux": scene_deux(), "trois": scene_trois(g), "quatre": scene_quatre(), "cinq": scene_cinq(g)}
    if "--images" in sys.argv:
        for n in (int(x) for x in sys.argv[sys.argv.index("--images") + 1].split(",")):
            debut = 0
            for nom in m.ORDRE:
                if n < debut + m.DUREES[nom]:
                    cv2.imwrite(os.path.join(sortie, f"image_{n:04d}.png"), scenes[nom](n - debut))
                    break
                debut += m.DUREES[nom]
        return
    with open(os.path.join(sortie, "scenes.txt"), "w") as f:
        for nom in m.ORDRE:
            chemin = os.path.join(os.path.abspath(sortie), f"scene_{nom}.mp4")
            m.ecrire(scenes[nom], m.DUREES[nom], chemin)
            f.write(f"file '{chemin}'\n")
            print("scène", nom, "écrite", flush=True)


if __name__ == "__main__":
    main()
