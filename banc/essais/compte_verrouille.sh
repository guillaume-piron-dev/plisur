#!/bin/sh
# Vérifie qu'avec UsePAM no, un compte au mot de passe verrouillé (« ! ») est refusé même par clé.
# Lancé dans le conteneur du banc (docker exec), remet l'état initial à la fin.
set -u
usermod -p '!' essai_bob
install -d -m 0700 /tmp/v && install -m 0600 /banc/cles/essai_bob /tmp/v/k
printf 'pwd\nbye\n' > /tmp/v/lot
sftp -b /tmp/v/lot -i /tmp/v/k -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/banc/cles/known_hosts \
     -o StrictHostKeyChecking=yes essai_bob@127.0.0.1 >/tmp/v/log 2>&1; r=$?
usermod -p '*' essai_bob
rm -rf /tmp/v
if [ "$r" != 0 ]; then echo "VERIF compte_verrouille_refuse OK code $r"; else echo "VERIF compte_verrouille_refuse ECHEC connexion acceptée"; fi
