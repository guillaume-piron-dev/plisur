#!/bin/sh
# Essai de l'image du serveur (cargo xtask conteneur), dans un conteneur client sur le même réseau : dépôt SFTP de
# dupont vers cabinet sur le serveur « plisur » (alias réseau).
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
# $1 : nom de la vérification ; sans lui, le client du banc (OpenSSH 10). Un autre système installe son client OpenSSH.
NOM=${1:-depot_sftp_vers_le_conteneur}
if ! command -v sftp > /dev/null 2>&1; then
    apt-get update -qq > /dev/null 2>&1 && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq openssh-client > /dev/null 2>&1
fi
printf 'Facture du conteneur\n' > /tmp/facture.txt
printf 'put /tmp/facture.txt /envoyer/cabinet/%s.txt\nbye\n' "$NOM" > /tmp/lot
sftp -vv -b /tmp/lot -i /k/dupont -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null \
    -o StrictHostKeyChecking=no dupont@plisur > /tmp/sftp.out 2> /tmp/sftp.log
verif "$NOM" $? "$(ssh -V 2>&1 | cut -d, -f1) ; $(grep -o 'kex: algorithm: [^ ]*' /tmp/sftp.log | head -n 1)"
