#!/bin/sh
# Plisur avec l'OpenSSH 9.9 d'AlmaLinux 10 (même version que RHEL 9 et 10) : la question de la doc 19 § 6, « D1 peut-il
# descendre à 9.9 ? ». Résultat du 22/12 : tout fonctionne (RefuseConnection et mlkem768x25519 existent depuis la 9.9),
# mais l'authentification n'y tourne pas dans un binaire à part (sshd-auth, OpenSSH 10.0) : D1 reste à 10.0. Programmes
# copiés à la main (le paquet exige OpenSSH 10). Monté en lecture seule : /b (programmes et age_essai). À la demande :
#   docker run --rm -v plisur_xtask_bin:/b:ro -v <banc/essais>:/e:ro almalinux:10 sh /e/essai_openssh_9_9.sh
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
T=$(mktemp -d)
chmod 0755 "$T"
dnf install -y -q openssh-server openssh-clients shadow-utils util-linux procps-ng diffutils > "$T/dnf.out" 2>&1
echo "INFO $(sshd -V 2>&1 | head -n 1) ; glibc $(ldd --version | head -n 1 | sed 's/.* //')"
[ -e /usr/libexec/openssh/sshd-auth ] && s=oui || s=non
echo "INFO authentification dans un binaire à part (sshd-auth, OpenSSH 10.0) : $s"
install -D -m 0755 /b/plisur-admin /usr/sbin/plisur-admin
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur /usr/libexec/plisur/plisur-facteur
groupadd --system plisur-comptes && groupadd --system plisur-facteur
useradd --system --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin --gid plisur-facteur plisur-facteur
install -d -m 0755 /etc/plisur /srv/plisur /srv/plisur/comptes /var/lib/plisur
A=/usr/sbin/plisur-admin
"$A" facteur preparer > /dev/null
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
ssh-keygen -A > /dev/null
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1

# 1. Configuration ordinaire : acceptée par sshd -t ?
"$A" ssh installer > "$T/installer.out" 2>&1
verif configuration_ordinaire_acceptee $? "$(tr '\n' ' ' < "$T/installer.out" | cut -c1-160)"
sleep 1

# 2. Dépôt : en post-quantique ?
printf 'plan\n' > "$T/plan.txt"
printf 'put %s /envoyer/cabinet/plan.txt\nbye\n' "$T/plan.txt" > "$T/lot"
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no"
# shellcheck disable=SC2086
sftp -v -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2> "$T/depot.log"
verif depot_post_quantique $? "$(grep -o 'kex: algorithm: [^ ]*' "$T/depot.log" | head -n 1)"

# 3. Fermeture après un échec critique (boîte ouverte à tous) : OpenSSH 9.9 ne connaît pas RefuseConnection.
chmod 0777 /srv/plisur/comptes/cabinet/entree
"$A" verifier > "$T/verifier.out" 2>&1
echo "INFO verifier : code $? ; $(grep -m1 -i 'refusec\|fermeture\|ferm' "$T/verifier.out" | cut -c1-200)"
sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/apres.out" 2>&1
r=$?
grep -q 'RefuseConnection' /etc/ssh/sshd_config && f=oui || f=non
echo "INFO après verifier : dépôt code $r ; RefuseConnection dans sshd_config : $f"
[ "$r" != 0 ] && [ "$f" = oui ] && grep -q 'RefuseConnection' "$T/sshd.log"
verif service_ferme_apres_critique $? "$(grep -m1 'RefuseConnection' "$T/sshd.log" | sed 's/^.*sshd[^:]*: //' | cut -c1-110)"
