#!/bin/sh
# Lancé dans le serveur de serveur_compat.sh : déchiffre chaque dépôt de dupont pour cabinet (contenu et manifeste)
# et écrit « DEPOT <nom d'origine> <sha256 du contenu déchiffré> <sha256 annoncé par le manifeste> ».
set -u
S=/srv/plisur/comptes/dupont/sortie/cabinet
for m in "$S"/*.manifeste.age; do
    [ -e "$m" ] || continue
    f="${m%.manifeste.age}.age"
    t=$(age_essai dechiffrer /root/essai/cabinet_age "$m")
    nom=$(echo "$t" | sed -n 's/^nom: //p'); sm=$(echo "$t" | sed -n 's/^sha256: //p')
    sc=$(age_essai dechiffrer /root/essai/cabinet_age "$f" | sha256sum | cut -d' ' -f1)
    echo "DEPOT $nom $sc $sm"
done
