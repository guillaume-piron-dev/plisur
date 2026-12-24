#!/usr/bin/env python3
"""Images du kit de lancement (ticket #27) : carrousel Instagram 4:5 (le gardien, le problème, la réponse) et carrousel
LinkedIn de 8 pages au même format, dessiné pour le téléphone. Les textes à coller sont écrits à la main, dans le
dossier de livraison.

    python3 kit.py <dossier de sortie>

Lisibilité : ces images se lisent sur un téléphone, où 1080 px font environ 6 cm. Pour qu'une capitale couvre au moins
16 minutes d'arc à 30 cm (ANSI/HFES 100), aucun texte n'a moins de 36 px (`MIN_TEXTE`) ; le texte courant fait 44 px et
plus. Les diapositives de la présentation ne sont pas reprises : réduites à la largeur d'un téléphone, leur texte
tomberait sous 10 px. Mêmes couleurs et polices que la vidéo (Inter).
"""
import os
import random
import sys

from PIL import Image, ImageDraw, ImageFont

ICI = os.path.dirname(os.path.abspath(__file__))
MEDAILLON = os.path.join(ICI, "..", "gardien", "gardien_medaillon_1024.png")
NUIT = (9, 11, 40)
CREME, OR, LAVANDE, ROSE, GRIS = "#FFF4D6", "#E3C68E", "#C7BCDD", "#E991B8", "#9C97B8"
POLICES = "/usr/share/fonts/opentype/inter/"
W, H = 1080, 1350
MARGE = 96
MIN_TEXTE = 36  # px, voir plus haut


def police(nom, taille):
    assert taille >= MIN_TEXTE, f"texte de {taille} px : illisible sur un téléphone (minimum {MIN_TEXTE})"
    return ImageFont.truetype(POLICES + nom, taille)


def fond(graine):
    """Nuit étoilée sobre, la même d'une image à l'autre pour une graine donnée."""
    im = Image.new("RGB", (W, H), NUIT)
    d = ImageDraw.Draw(im)
    r = random.Random(graine)
    for _ in range(140):
        x, y, a = r.randrange(W), r.randrange(H), r.randrange(40, 150)
        d.point((x, y), fill=(a, a, min(255, a + 30)))
    return im


def lignes(d, texte, f, largeur):
    """Coupe un texte en lignes qui tiennent dans `largeur` pixels, sans couper un mot."""
    sortie, courante = [], ""
    for mot in texte.split():
        essai = (courante + " " + mot).strip()
        if d.textlength(essai, font=f) <= largeur or not courante:
            courante = essai
        else:
            sortie.append(courante)
            courante = mot
    if courante:
        sortie.append(courante)
    return sortie


def paragraphe(d, xy, texte, f, couleur, largeur, interligne=1.22):
    x, y = xy
    for l in lignes(d, texte, f, largeur):
        d.text((x, y), l, font=f, fill=couleur)
        y += int(f.size * interligne)
    return y


def medaillon(im, taille, centre):
    m = Image.open(MEDAILLON).convert("RGBA").resize((taille, taille), Image.LANCZOS)
    im.paste(m, (centre[0] - taille // 2, centre[1] - taille // 2), m)


def pied(d, texte="Logiciel libre (AGPL) · Guillaume Piron"):
    f = police("Inter-Medium.otf", 36)
    d.text((W // 2, H - 70), texte, font=f, fill=GRIS, anchor="mm")


def carte_gardien():
    im = fond(1)
    medaillon(im, 820, (W // 2, 520))
    d = ImageDraw.Draw(im)
    d.text((W // 2, 1010), "Plisur", font=police("InterDisplay-Bold.otf", 120), fill=CREME, anchor="mm")
    d.text((W // 2, 1110), "Le serveur SFTP qui ne garde rien en clair", font=police("Inter-Medium.otf", 42), fill=LAVANDE, anchor="mm")
    pied(d)
    return im


def carte_probleme():
    im = fond(2)
    d = ImageDraw.Draw(im)
    y = paragraphe(d, (MARGE, 150), "Depuis 2023, quatre logiciels de transfert très répandus ont été piratés.",
                   police("InterDisplay-Bold.otf", 72), CREME, W - 2 * MARGE)
    y += 60
    f_an, f_nom = police("InterDisplay-Bold.otf", 44), police("Inter-Medium.otf", 44)
    colonne = 50 + int(d.textlength("2024-2025", font=f_an)) + 36  # le nom commence après l'année la plus longue
    for an, nom in [("2023", "MOVEit Transfer"), ("2023", "GoAnywhere MFT"), ("2024", "Cleo Harmony, VLTrader, LexiCom"),
                    ("2024-2025", "CrushFTP")]:
        d.ellipse((MARGE, y + 14, MARGE + 22, y + 36), fill=ROSE)
        d.text((MARGE + 50, y), an, font=f_an, fill=OR)
        y = paragraphe(d, (MARGE + colonne, y), nom, f_nom, CREME, W - 2 * MARGE - colonne) + 34
    y += 50
    paragraphe(d, (MARGE, y), "Sur le serveur, les fichiers étaient en clair : ils ont été lus et volés.",
               police("InterDisplay-Bold.otf", 56), ROSE, W - 2 * MARGE)
    pied(d)
    return im


def carte_reponse():
    im = fond(3)
    d = ImageDraw.Draw(im)
    y = paragraphe(d, (MARGE, 150), "Avec Plisur, chaque fichier est chiffré dès son arrivée, pour son destinataire, et lui seul.",
                   police("InterDisplay-Bold.otf", 62), CREME, W - 2 * MARGE)
    y += 40
    y = paragraphe(d, (MARGE, y), "Piraté, le serveur ne livre aucun fichier déjà déposé : il n'a pas la clé.",
                   police("Inter-Medium.otf", 46), LAVANDE, W - 2 * MARGE)
    medaillon(im, 420, (W // 2, max(y + 260, 900)))
    d.text((W // 2, H - 150), "Post-quantique · Libre · Vérifiable", font=police("Inter-Medium.otf", 40),
           fill=OR, anchor="mm")
    pied(d, "Code et banc de test : lien en bio")
    return im


# ------------------------------------------------------------------ LinkedIn : 8 pages, 1080 x 1350
TITRE_LI, CORPS_LI, PETIT_LI = ("InterDisplay-Bold.otf", 76), ("Inter-Medium.otf", 46), ("Inter-Medium.otf", 40)


def page_li(n, titre, graine):
    """Fond, numéro de page en haut à droite, titre ; rend (image, dessin, y sous le titre)."""
    im = fond(10 + graine)
    d = ImageDraw.Draw(im)
    d.text((W - MARGE, 92), f"{n}/8", font=police(*PETIT_LI), fill=GRIS, anchor="ra")
    y = paragraphe(d, (MARGE, 170), titre, police(*TITRE_LI), CREME, W - 2 * MARGE, 1.15)
    return im, d, y + 56


def points(d, y, items, couleur_titre=OR, ecart=40):
    """Liste : puce, intitulé en gras, une phrase en dessous."""
    f_t, f_c = police("InterDisplay-Bold.otf", 48), police(*CORPS_LI)
    for titre, phrase in items:
        d.ellipse((MARGE, y + 16, MARGE + 22, y + 38), fill=ROSE)
        y = paragraphe(d, (MARGE + 50, y), titre, f_t, couleur_titre, W - 2 * MARGE - 50, 1.15)
        y = paragraphe(d, (MARGE + 50, y + 6), phrase, f_c, LAVANDE, W - 2 * MARGE - 50) + ecart
    return y - ecart  # le bas de la dernière phrase


def sous_le_pied(y):
    """Le texte de la page s'arrête au-dessus du pied (posé à H - 70), avec de l'air."""
    assert y <= H - 150, f"le texte descend jusqu'à {y} px : il toucherait le pied"
    return y


def li_couverture():
    im = fond(11)
    medaillon(im, 720, (W // 2, 470))
    d = ImageDraw.Draw(im)
    d.text((W // 2, 930), "Plisur", font=police("InterDisplay-Bold.otf", 130), fill=CREME, anchor="mm")
    f = police("Inter-Medium.otf", 50)
    for k, ligne in enumerate(lignes(d, "Le serveur SFTP qui ne garde rien en clair", f, W - 2 * MARGE - 80)):
        d.text((W // 2, 1040 + k * 62), ligne, font=f, fill=LAVANDE, anchor="mm")
    pied(d, "1/8 · logiciel libre (AGPL)")
    return im


def li_porte():
    im, d, y = page_li(2, "Vos fichiers entrent chaque jour par la même porte", 2)
    y = paragraphe(d, (MARGE, y), "Factures, relevés de livraison, commandes, plans : vos partenaires vous les déposent "
                   "par SFTP, souvent avec des scripts.", police(*CORPS_LI), LAVANDE, W - 2 * MARGE) + 60
    y = paragraphe(d, (MARGE, y), "Ce serveur est ouvert sur Internet jour et nuit.", police("InterDisplay-Bold.otf", 56),
                   CREME, W - 2 * MARGE) + 40
    paragraphe(d, (MARGE, y), "Et il garde vos fichiers, souvent lisibles par quiconque y entre.",
               police("InterDisplay-Bold.otf", 56), ROSE, W - 2 * MARGE)
    pied(d)
    return im


def li_pirates():
    im = carte_probleme()
    d = ImageDraw.Draw(im)
    d.rectangle((W - 240, 60, W, 130), fill=NUIT)
    d.text((W - MARGE, 92), "3/8", font=police(*PETIT_LI), fill=GRIS, anchor="ra")
    return im


def li_reponse():
    im, d, y = page_li(4, "Seul le destinataire peut lire", 4)
    y = points(d, y, [("Le partenaire dépose", "Avec son client SFTP habituel, à jour. Connexion post-quantique."),
                      ("Le serveur chiffre", "Pendant que le fichier arrive, pour son destinataire. Aucune clé gardée."),
                      ("Le destinataire ouvre", "Sur son poste, avec une clé qui ne quitte jamais ce poste.")], ecart=28)
    sous_le_pied(paragraphe(d, (MARGE, y + 40), "Piraté, le serveur ne livre aucun fichier déjà déposé.", police("InterDisplay-Bold.otf", 52),
                            ROSE, W - 2 * MARGE))
    pied(d)
    return im


def li_partenaires():
    im, d, y = page_li(5, "Rien ne change pour vos partenaires", 5)
    sous_le_pied(points(d, y, [("Leurs outils habituels", "WinSCP, OpenSSH, lftp, rclone, scripts : tout client SFTP à jour."),
                  ("Une clé SSH chacun", "Pas de mot de passe à voler ; une clé révoquée l'est tout de suite."),
                  ("Un dossier par destinataire", "Le partenaire ne voit rien d'autre sur le serveur."),
                  ("Une fiche d'une page", "Tout ce qu'il faut pour le premier dépôt.")], ecart=30))
    pied(d)
    return im


def li_securite():
    im, d, y = page_li(6, "Ce qui protège vos fichiers", 6)
    sous_le_pied(points(d, y, [("OpenSSH, et rien d'autre", "Pas de portail web : la seule porte ouverte est OpenSSH."),
                  ("Aucun clair sur le disque", "Le fichier est chiffré pendant qu'il arrive ; un test le vérifie."),
                  ("Aucune clé sur le serveur", "Ni l'administrateur ni un pirate ne peut ouvrir les fichiers."),
                  ("Accusés signés", "Chaque remise produit un accusé daté, signé deux fois.")], ecart=30))
    pied(d)
    return im


def li_preuve():
    im, d, y = page_li(7, "Ne nous croyez pas : vérifiez", 7)
    y = paragraphe(d, (MARGE, y), "Le banc de test dépose un vrai fichier avec un vrai client SSH, puis cherche son contenu "
                   "sur tout le disque du serveur. Il ne le trouve pas.", police(*CORPS_LI), LAVANDE, W - 2 * MARGE) + 70
    d.text((W // 2, y + 70), "211 sur 211", font=police("InterDisplay-Bold.otf", 120), fill=OR, anchor="mm")
    d.text((W // 2, y + 170), "vérifications réussies au banc", font=police(*CORPS_LI), fill=CREME, anchor="mm")
    sous_le_pied(paragraphe(d, (MARGE, y + 280), "Chacun peut le relancer chez soi, sous Linux, Windows ou macOS.",
                            police(*CORPS_LI), LAVANDE, W - 2 * MARGE))
    pied(d)
    return im


def li_libre():
    im, d, y = page_li(8, "Libre, et à vous", 8)
    y = paragraphe(d, (MARGE, y), "Code ouvert (AGPL), rien à payer, installé chez vous.", police(*CORPS_LI), LAVANDE,
                   W - 2 * MARGE) + 50
    y = paragraphe(d, (MARGE, y), "Plisur n'a encore été audité par personne d'extérieur. Il lui faut des regards neufs : "
                   "relire, essayer, casser, dire ce qui manque.", police("InterDisplay-Bold.otf", 52), CREME,
                   W - 2 * MARGE) + 60
    medaillon(im, 300, (W // 2, max(y + 170, 1010)))
    pied(d, "Code et banc de test : lien dans le post")
    return im


CARTES_LINKEDIN = [li_couverture, li_porte, li_pirates, li_reponse, li_partenaires, li_securite, li_preuve, li_libre]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    sortie = sys.argv[1]
    os.makedirs(os.path.join(sortie, "instagram"), exist_ok=True)
    for n, (nom, carte) in enumerate([("gardien", carte_gardien), ("probleme", carte_probleme), ("reponse", carte_reponse)], 1):
        chemin = os.path.join(sortie, "instagram", f"carrousel_{n}_{nom}_1080x1350.png")
        carte().save(chemin)
        print(chemin)
    os.makedirs(os.path.join(sortie, "linkedin"), exist_ok=True)
    pages = [carte() for carte in CARTES_LINKEDIN]
    chemin = os.path.join(sortie, "linkedin", "carrousel_plisur_8_pages.pdf")
    pages[0].save(chemin, save_all=True, append_images=pages[1:], resolution=144)
    print(chemin)
    for n, p in enumerate(pages, 1):  # aperçus, pour relire page à page
        p.save(os.path.join(sortie, "linkedin", f"page_{n}.png"))

if __name__ == "__main__":
    main()
