#!/bin/sh
# Un très gros fichier (ticket #30) : 10 Gio par défaut, la taille maximale d'un dépôt par défaut, déposé par SFTP,
# chiffré au fil de l'eau par plisur-sftp, remis par le facteur, puis déchiffré par le destinataire et comparé par
# empreinte. Lancé seulement en local (`cargo xtask gros`) : trop lourd pour l'intégration continue. Disque : environ
# deux fois la taille au plus fort (le clair est effacé dès qu'il est déposé). $1 : taille en Mio (défaut 10240).
# Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }
MIO=${1:-10240}
A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
T=$(mktemp -d)
chmod 0755 "$T"
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" facteur preparer > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"

# Le clair : aléatoire, son empreinte prise au passage, effacé dès qu'il est déposé.
debut=$(date +%s)
head -c "$((MIO * 1048576))" /dev/urandom | tee "$T/gros.bin" | sha256sum | cut -d' ' -f1 > "$T/gros.sha256"
printf 'put %s /envoyer/cabinet/gros.bin\nbye\n' "$T/gros.bin" > "$T/lot"
t0=$(date +%s)
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1; r=$?
t1=$(date +%s)
rm -f "$T/gros.bin"
d=$((t1 - t0)); [ "$d" -gt 0 ] || d=1
verif gros_depot "$r" "$MIO Mio déposés en $d s ($((MIO / d)) Mio/s), chiffrés au fil de l'eau"
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1; r=$?
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out")
t2=$(date +%s)
s=$(/b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$ID.age" | sha256sum | cut -d' ' -f1)
t3=$(date +%s)
[ "$r" = 0 ] && [ -n "$ID" ] && [ "$s" = "$(cat "$T/gros.sha256")" ]
verif gros_remis_et_dechiffre $? "remis en $((t2 - t1)) s, déchiffré en $((t3 - t2)) s, empreinte identique ; $((t3 - debut)) s en tout"
