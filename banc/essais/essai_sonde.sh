#!/bin/sh
# Sonde externe (EXG-27, doc 10 § 5) contre un vrai serveur Plisur, dans l'image du banc : l'audit de ce que le serveur
# annonce, l'aller-retour complet de sonde/plisur-sonde.sh, puis trois pannes que la sonde doit dire, code 2 à l'appui :
# un échange de clés classique ajouté à la main dans la configuration d'OpenSSH, le facteur arrêté, la clé d'hôte
# changée. Prérequis : /b (plisur, plisur-admin, plisur-sftp, plisur-facteur), /s (le dossier sonde/ du dépôt).
# Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
install -m 0755 /b/plisur /usr/local/bin/plisur
T=$(mktemp -d)
chmod 0755 "$T"
E="$T/sonde_envoi"
R="$T/sonde_reception"

# La sonde : deux identités nées sur elle, leurs comptes, chacune la carte de l'autre en contact vérifié.
plisur --dossier "$E" identite creer --nom "sonde envoi" > /dev/null
plisur --dossier "$R" identite creer --nom "sonde reception" > /dev/null
plisur --dossier "$E" identite cle-ssh > "$T/e_ssh.pub"
plisur --dossier "$R" identite cle-ssh > "$T/r_ssh.pub"
plisur --dossier "$R" identite carte > "$T/r.carte"
grep -E '^(age|recuperation): ' "$T/r.carte" | cut -d' ' -f2 > "$T/r_age.pub"
"$A" compte creer sonde_r --cle-ssh "$T/r_ssh.pub" --reception --destinataires "$T/r_age.pub" > /dev/null
"$A" compte creer sonde_e --cle-ssh "$T/e_ssh.pub" --plisur > /dev/null
"$A" relation ajouter sonde_e sonde_r > /dev/null
"$A" facteur preparer > /dev/null
plisur --dossier "$E" identite carte > "$T/e.carte"
plisur --dossier "$E" contact ajouter "$T/r.carte" > /dev/null
plisur --dossier "$E" contact verifier "sonde reception" \
    "$(plisur --dossier "$E" contact numero "sonde reception" | tr -cd 0-9)" > /dev/null
plisur --dossier "$R" contact ajouter "$T/e.carte" > /dev/null
plisur --dossier "$R" contact verifier "sonde envoi" \
    "$(plisur --dossier "$R" contact numero "sonde envoi" | tr -cd 0-9)" > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
recharger() { kill -HUP "$(cat /run/sshd.pid)"; sleep 1; }
EMP=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
plisur --dossier "$E" serveur choisir 127.0.0.1 22 sonde_e "$EMP" > /dev/null
plisur --dossier "$R" serveur choisir 127.0.0.1 22 sonde_r "$EMP" > /dev/null
plisur --dossier "$E" serveur cle-accuses /etc/plisur/facteur/cle_accuses.pub > /dev/null
# Le facteur, toutes les 5 s (sa minuterie passe chaque minute).
( while :; do en plisur-facteur "$F" tournee > /dev/null 2>&1; sleep 5; done ) &
FACTEUR=$!
sonde() { sh /s/plisur-sonde.sh "$E" "$R" sonde_r "$1" > "$T/sonde.out" 2>&1; }

# 1. L'audit d'un serveur réglé par plisur-admin : rien à redire.
plisur --dossier "$E" serveur audit > "$T/audit.out" 2>&1
r=$?
[ "$r" = 0 ] && ! grep -q '^ALERTE' "$T/audit.out" && grep -q 'mlkem768x25519-sha256' "$T/audit.out"
verif audit_conforme $? "code $r ; $(grep -c '^OK' "$T/audit.out") point(s) conforme(s), $(grep -c '^INFO' "$T/audit.out") info"
[ "$r" = 0 ] || cat "$T/audit.out"

# 2. L'aller-retour complet.
sonde 60
r=$?
[ "$r" = 0 ] && grep -q '^BILAN    sonde : serveur conforme, aller-retour complet' "$T/sonde.out" \
    && grep -q '^OK       accusé signé' "$T/sonde.out"
verif sonde_aller_retour $? "code $r ; $(grep -o 'en [0-9]* s$' "$T/sonde.out" | head -n 1)"
[ "$r" = 0 ] || cat "$T/sonde.out"

# 3. Un échange de clés classique ajouté à la main dans la configuration d'OpenSSH : la sonde le dit.
sed -i 's/^KexAlgorithms \(.*\)$/KexAlgorithms \1,curve25519-sha256/' /etc/ssh/sshd_config
recharger
sonde 60
r=$?
[ "$r" = 2 ] && grep -q '^ALERTE   audit : échange de clés sans post-quantique annoncé : curve25519-sha256' "$T/sonde.out"
verif alerte_echange_classique $? "code $r ; $(grep -m 1 '^ALERTE' "$T/sonde.out" | cut -c1-110)"
"$A" ssh generer > /etc/ssh/sshd_config
recharger

# 4. Le facteur arrêté : le témoin part mais n'arrive pas dans le délai.
kill "$FACTEUR"
wait "$FACTEUR" 2> /dev/null
sonde 20
r=$?
[ "$r" = 2 ] && grep -q "^ALERTE   témoin [0-9a-f]* déposé mais pas reçu en 20 s" "$T/sonde.out" && grep -q '^OK       audit' "$T/sonde.out"
verif alerte_facteur_arrete $? "code $r ; $(grep -m 1 '^ALERTE' "$T/sonde.out" | cut -c1-90)"

# 5. La clé d'hôte changée (serveur remplacé ou détourné) : la clé épinglée arrête tout, la sonde le dit.
rm -f /etc/ssh/ssh_host_ed25519_key /etc/ssh/ssh_host_ed25519_key.pub
ssh-keygen -q -t ed25519 -N '' -f /etc/ssh/ssh_host_ed25519_key
recharger
sonde 20
r=$?
[ "$r" = 2 ] && grep -q '^ALERTE   dépôt du témoin impossible' "$T/sonde.out"
verif alerte_cle_d_hote_changee $? "code $r ; $(grep -m 1 '^ALERTE' "$T/sonde.out" | cut -c1-110)"
