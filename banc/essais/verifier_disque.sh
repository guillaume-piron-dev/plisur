#!/bin/sh
# Après client_plisur_sftp.sh (workflow « Banc ») : seul le chiffré est sur le disque du serveur. Lancé sur la
# machine de CI, pas dans le serveur : le conteneur n'a pas la capacité de lire le dossier 0700 d'un compte, ce qui
# est voulu. On examine donc une copie complète de son système de fichiers (`docker export`).
# $1 : archive de `docker export`, $2 : copie du dossier de sortie, $3 : marque contenue dans le clair déposé,
# $4 : UID du compte dupont dans le serveur.
set -u
FS=$1
DEPOT=$2
MARQUE=$3
UID_DUPONT=$4
D=srv/plisur/comptes/dupont/sortie/cabinet
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }

tar -tvf "$FS" > /tmp/liste_fs.txt
n_age=$(grep -c "$D/[^/]*\.age$" /tmp/liste_fs.txt)
n_man=$(grep -c "$D/[^/]*\.manifeste\.age$" /tmp/liste_fs.txt)
n_tout=$(grep -c "$D/." /tmp/liste_fs.txt)
n_chiffre=$((n_age - n_man))
[ "$n_chiffre" = 1 ] && [ "$n_man" = 1 ] && [ "$n_tout" = 2 ]
verif un_depot_et_son_manifeste "$?" "$n_chiffre chiffré, $n_man manifeste, $n_tout entrées (le gros dépôt n'a rien laissé)"
f=$(find "$DEPOT" -name '*.age' ! -name '*.manifeste.age' | head -n 1)
[ -n "$f" ] && head -n 1 "$f" | grep -q '^age-encryption.org/v1$'; verif entete_age "$?" "$(basename "${f:-aucun}")"
[ -n "$f" ] && grep -a -q -- '^-> mlkem768x25519 ' "$f"; verif enveloppe_post_quantique "$?" "stanza mlkem768x25519"
[ -n "$f" ] && ! grep -a -q -- '^-> X25519 ' "$f"; verif aucune_enveloppe_classique "$?" "pas de stanza X25519 seule"
! grep -i -q 'facture' /tmp/liste_fs.txt; verif nom_d_origine_absent "$?" "aucun nom de fichier ne contient « facture »"
ligne=$(grep " $D/\$" /tmp/liste_fs.txt | head -n 1)
echo "$ligne" | grep -Eq "^drwx------ (dupont|$UID_DUPONT)/"; verif droits_dossier "$?" "$(echo "$ligne" | cut -c1-40)"
n=$(grep -a -c -F "$MARQUE" "$FS"); [ "$n" = 0 ]; verif clair_jamais_sur_disque "$?" "$n occurrence(s) dans tout le système de fichiers"
rm -f /tmp/liste_fs.txt
