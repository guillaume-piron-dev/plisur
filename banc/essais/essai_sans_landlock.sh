#!/bin/sh
# Noyau sans Landlock (doc 19 § 1), simulé : le conteneur tourne avec banc/essais/seccomp_sans_landlock.json, qui
# répond ENOSYS aux appels Landlock comme un noyau antérieur à 5.13. plisur-sftp y refuserait toute session :
# plisur-admin doit le voir par un essai réel et refuser de brancher OpenSSH, en disant pourquoi. Prérequis, monté en
# lecture seule dans /b : plisur-admin. Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
A=/usr/local/sbin/plisur-admin
install -m 0755 /b/plisur-admin "$A"
T=$(mktemp -d)

# Comme `verifier`, qui appelle cette commande sur un dossier neuf à lui (mode 0700) : elle n'en crée pas les parents.
mkdir -m 0700 "$T/essai"
"$A" enfermement essayer "$T/essai" > "$T/essai.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q '^refus' "$T/essai.out"
verif essai_enfermement_refuse $? "code $r ; $(head -c 110 "$T/essai.out" | tr '\n' ' ')"

"$A" ssh installer > "$T/installer.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q 'installation refusée' "$T/installer.out" && grep -q '5.13' "$T/installer.out"
verif installation_refusee $? "code $r ; $(head -c 150 "$T/installer.out" | tr '\n' ' ')"
