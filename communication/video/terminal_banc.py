# Image de terminal à partir de la vraie sortie du banc : poste de développement, 24/12/2026, commit 311d23b (chaîne 124,
# 211 vérifications). La précédente venait de la CI GitHub du 23/12/2026 (commit 9758141, 176 vérifications) ; depuis,
# le dépôt est privé et ses workflows ne tournent plus avant la publication.
from PIL import Image, ImageDraw, ImageFont
MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
MONO_B = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
LIGNES = [
    ("$", "cargo xtask banc"),
    ("", "client: OpenSSH_10.0p2 Debian-7+deb13u4, OpenSSL 3.5.10 1 Dec 2026"),
    ("OK", "kex_mlkem · kex: algorithm: mlkem768x25519-sha256"),
    ("OK", "shell_refuse · code 1"),
    ("OK", "enveloppe_post_quantique · stanza mlkem768x25519"),
    ("OK", "aucune_enveloppe_classique · pas de stanza X25519 seule"),
    ("OK", "clair_jamais_sur_disque · 0 occurrence(s) dans tout le système de fichiers"),
    ("OK", "dechiffrement_identique · le destinataire retrouve le fichier octet pour octet"),
    ("...", "extrait : 6 des 211 vérifications"),
    ("", "banc : 211 vérifications réussies, 211 attendues"),
]
def terminal(lignes=LIGNES, largeur=2200, taille=30, n=None, curseur=False,
             entete="banc de test · Debian 13 · OpenSSH 10.0p2 · 24/12/2026", taille_entete=None):
    f, fb = ImageFont.truetype(MONO, taille), ImageFont.truetype(MONO_B, taille)
    te = taille_entete or int(taille * 0.72)
    he = max(96, int(te * 1.9))  # hauteur de l'en-tête
    pas = int(taille * 1.62)
    haut = he + pas * len(lignes) + 40
    im = Image.new("RGB", (largeur, haut), "#140E27")
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, largeur - 1, haut - 1), 28, outline="#43297A", width=3)
    for i, c in enumerate(("#D06C8A", "#F2C46D", "#78C2B1")):
        d.ellipse((34 + i * 40, he * 0.44 - 12, 58 + i * 40, he * 0.44 + 12), fill=c)
    fe = ImageFont.truetype(MONO, te)
    assert fe.getlength(entete) <= largeur - 2 * 150, entete
    d.text((largeur // 2, int(he * 0.44)), entete, font=fe, fill="#8F86A3", anchor="mm")
    y = he
    for k, (tag, texte) in enumerate(lignes[: n if n is not None else len(lignes)]):
        x = 40
        if tag == "$":
            d.text((x, y), "$ ", font=fb, fill="#E991B8"); x += f.getlength("$ ")
            d.text((x, y), texte, font=f, fill="#FFF4D6")
        elif tag == "OK":
            nom, _, reste = texte.partition(" · ")
            d.text((x, y), "VERIF ", font=f, fill="#8F86A3"); x += f.getlength("VERIF ")
            d.text((x, y), nom, font=fb, fill="#FFF4D6"); x += fb.getlength(nom + " ")
            d.text((x, y), "OK", font=fb, fill="#78C2B1"); x += fb.getlength("OK ")
            d.text((x, y), reste, font=f, fill="#B9B0CC")
        elif tag == "...":
            d.text((x, y), "...  " + texte, font=f, fill="#8F86A3")
        else:
            col = "#F2C46D" if "réussies" in texte else "#B9B0CC"
            d.text((x, y), texte, font=fb if "réussies" in texte else f, fill=col)
        fin = d.textbbox((0, y), "", font=f)[2]
        fin = max(d.textbbox((40, y), "VERIF " + texte.replace(" · ", " OK ", 1), font=fb)[2], fin) if tag == "OK" else \
            d.textbbox((40, y), ("$ " if tag == "$" else "...  " if tag == "..." else "") + texte, font=fb)[2]
        assert fin <= largeur - 24, f"ligne trop longue pour le terminal : {texte}"
        y += pas
    return im
if __name__ == "__main__":
    # Image de la diapositive 10 : 2200 px posés sur 11,9 pouces ; en 36 px le texte fait 14 points et l'en-tête, en 31 px,
    # 12 points : rien sous 12 points dans la présentation (marque/lisez_moi.md, « Lisibilité »).
    terminal(taille=36, taille_entete=31).save("terminal_banc.png")
    print(Image.open("terminal_banc.png").size)
