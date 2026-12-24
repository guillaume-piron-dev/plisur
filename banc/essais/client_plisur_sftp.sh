#!/bin/sh
# Essais de plisur-sftp en shell de connexion, côté client OpenSSH 10 (workflow « Banc »), dans un conteneur qui
# partage le réseau du banc. Chaque vérification écrit une ligne « VERIF <nom> OK|ECHEC <détail> ».
set -u
CLES=/banc/cles
install -d -m 0700 /tmp/c
install -m 0600 "$CLES/dupont" /tmp/c/dupont
O="-i /tmp/c/dupont -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=$CLES/known_hosts -o StrictHostKeyChecking=yes"
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }

echo "client: $(ssh -V 2>&1)"

# 1. Dépôt réel par le sous-système SFTP : vue du compte, puis un fichier vers « cabinet ».
printf 'ls -1 /\nls -1 /envoyer\nput /donnees/facture.txt /envoyer/cabinet/facture.txt\nbye\n' > /tmp/c/lot
# shellcheck disable=SC2086
sftp -vv -b /tmp/c/lot $O dupont@127.0.0.1 > /tmp/c/sftp.out 2> /tmp/c/sftp.log; r=$?
k=$(grep -o 'kex: algorithm: [^ ]*' /tmp/c/sftp.log | head -n 1)
verif depot_par_plisur_sftp "$r" "$k"
grep -q 'kex: algorithm: mlkem768x25519-sha256' /tmp/c/sftp.log; verif kex_mlkem "$?" "$k"
grep -q 'envoyer$' /tmp/c/sftp.out && grep -q 'accuses$' /tmp/c/sftp.out \
    && ! grep -q 'recus' /tmp/c/sftp.out && ! grep -q '/plisur$' /tmp/c/sftp.out
verif vue_deposant "$?" "racine : envoyer et accuses ; ni recus ni plisur pour un déposant"
grep -q 'cabinet$' /tmp/c/sftp.out; verif relations "$?" "/envoyer liste le destinataire autorisé"

# 2. Au-delà de la taille maximale du profil (1 Mio) : refusé, rien ne reste (vérifié côté serveur).
head -c 2097152 /dev/zero > /tmp/c/gros.bin
printf 'put /tmp/c/gros.bin /envoyer/cabinet/gros.bin\nbye\n' > /tmp/c/lot_gros
# shellcheck disable=SC2086
sftp -b /tmp/c/lot_gros $O dupont@127.0.0.1 > /tmp/c/gros.out 2>&1; r=$?
[ "$r" != 0 ]; verif taille_max_refusee "$?" "code $r"

# 3. Pas de shell, pas de commande : plisur-sftp refuse avant de lire un octet.
# shellcheck disable=SC2086
ssh -T $O dupont@127.0.0.1 > /tmp/c/shell.out 2> /tmp/c/shell.err < /dev/null; r=$?
[ "$r" != 0 ] && grep -q 'pas de shell' /tmp/c/shell.err; verif shell_refuse "$?" "code $r"
# shellcheck disable=SC2086
ssh -T $O dupont@127.0.0.1 id > /tmp/c/cmd.out 2> /tmp/c/cmd.err < /dev/null; r=$?
[ "$r" != 0 ] && grep -q 'pas de shell' /tmp/c/cmd.err && ! grep -q 'uid=' /tmp/c/cmd.out
verif commande_refusee "$?" "code $r"
