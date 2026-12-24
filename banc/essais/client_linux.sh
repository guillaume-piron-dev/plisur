#!/bin/sh
# Essais côté client Linux (OpenSSH 10.0 de Debian), lancés par banc.ps1 dans un conteneur qui partage le
# réseau du banc. Chaque vérification écrit une ligne « VERIF <nom> OK|ECHEC <détail> ».
set -u
CLES=/banc/cles
install -d -m 0700 /tmp/c
for u in essai_alice essai_bob essai_refus essai_nologin; do install -m 0600 "$CLES/$u" "/tmp/c/$u"; done
printf 'pwd\ncd depot\nput /etc/hostname essai.txt\nls -l\nbye\n' > /tmp/c/lot_alice
printf 'pwd\nbye\n' > /tmp/c/lot_court

verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
sftp_essai() { # $1 compte, $2 lot, $3.. options en plus ; journal dans /tmp/c/$1.log
    u=$1; lot=$2; shift 2
    sftp -vv -b "/tmp/c/$lot" -i "/tmp/c/$u" -o IdentitiesOnly=yes -o BatchMode=yes \
         -o UserKnownHostsFile=$CLES/known_hosts -o StrictHostKeyChecking=yes "$@" "$u@127.0.0.1" \
         > "/tmp/c/$u.log" 2>&1
}

echo "client: $(ssh -V 2>&1)"

# 1. Dépôt par internal-sftp enfermé, échange de clés ML-KEM.
sftp_essai essai_alice lot_alice; r=$?
k=$(grep -o 'kex: algorithm: [^ ]*' /tmp/c/essai_alice.log | head -n 1)
verif connexion_alice "$r" "$k"
grep -q 'kex: algorithm: mlkem768x25519-sha256' /tmp/c/essai_alice.log; verif kex_mlkem "$?" "$k"
grep -q 'kex-strict-s-v00@openssh.com' /tmp/c/essai_alice.log; verif kex_strict_terrapin "$?" "serveur annonce kex-strict"
grep -q 'essai.txt' /tmp/c/essai_alice.log; verif depot_fichier "$?" "fichier visible après put"
grep -q 'Remote working directory: /$' /tmp/c/essai_alice.log; verif chroot_racine "$?" "le compte voit / = sa racine chroot"

# 2. Serveur SFTP externe par ForceCommand (chemin que prendra plisur-sftp), shell /bin/sh.
sftp_essai essai_bob lot_court; verif sftp_externe_shell_sh "$?" "ForceCommand sftp-server, shell /bin/sh"

# 3. Les refus, en dernier (les échecs déclenchent PerSourcePenalties).
sftp_essai essai_nologin lot_court; r=$?
[ "$r" != 0 ] && grep -q 'Exit status 1' /tmp/c/essai_nologin.log
verif externe_refuse_avec_nologin "$?" "session ouverte, commande jamais lancée (code $r)"
sleep 2
sftp_essai essai_refus lot_court; r=$?
[ "$r" != 0 ]; verif refuseconnection_dans_match "$?" "code $r"
sleep 2
sftp_essai essai_alice lot_court -o KexAlgorithms=curve25519-sha256,diffie-hellman-group14-sha256; r=$?
[ "$r" != 0 ] && grep -q 'no matching key exchange method' /tmp/c/essai_alice.log
verif kex_classique_refuse "$?" "client sans post-quantique refusé"
sleep 2
sftp_essai essai_alice lot_court -o Ciphers=aes128-ctr -o KexAlgorithms=mlkem768x25519-sha256; r=$?
[ "$r" != 0 ] && grep -q 'no matching cipher' /tmp/c/essai_alice.log
verif chiffrement_faible_refuse "$?" "aes128-ctr refusé"

cp /tmp/c/*.log /banc/resultats/ 2>/dev/null || true
