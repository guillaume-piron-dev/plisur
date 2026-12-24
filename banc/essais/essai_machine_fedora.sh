#!/bin/sh
# Essai sur une vraie Fedora (SELinux en mode strict, « enforcing », politique targeted) avec systemd, dans une machine
# virtuelle jetable (banc/machine.ps1 -Famille fedora -Essai essai_machine_fedora.sh) : le .rpm installé par dnf, les
# minuteries, OpenSSH réglé par plisur-admin (service sshd), un dépôt SFTP remis par le facteur, la conservation et
# l'autocontrôle par leurs services durcis ; puis aucun refus de SELinux pour Plisur. Copiés avant : /p (le .rpm),
# /b (age_essai), /e (essais). Lancé en root.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
T=$(mktemp -d)
chmod 0755 "$T"
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), SELinux $(getenforce) ($(sestatus | sed -n 's/^Loaded policy name: *//p')), $(rpm -q openssh-server)"
debut=$(date +%s)

# 1. SELinux en mode strict ; le .rpm s'installe, minuteries du facteur et de la conservation actives.
[ "$(getenforce)" = Enforcing ]
verif selinux_strict $? "$(getenforce)"
P=$(ls /p/plisur-*.x86_64.rpm | head -n 1)
dnf install -y -q "$P" > "$T/dnf.out" 2>&1
r=$?
f=$(systemctl is-enabled plisur-facteur.timer)/$(systemctl is-active plisur-facteur.timer)
c=$(systemctl is-enabled plisur-conservation.timer)/$(systemctl is-active plisur-conservation.timer)
[ "$r" = 0 ] && [ "$f" = enabled/active ] && [ "$c" = enabled/active ] && [ "$(systemctl is-enabled plisur-verifier.timer)" = disabled ]
verif rpm_installe_minuteries_actives $? "dnf $r ; $(rpm -q plisur) ; facteur $f, conservation $c"
[ "$r" = 0 ] || tail -n 5 "$T/dnf.out"

# 2. Mise en service : comptes, OpenSSH réglé par plisur-admin et rechargé par son nom Fedora (sshd).
A=/usr/sbin/plisur-admin
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" ssh installer > "$T/installer.out" 2>&1
r=$?
sleep 2
[ "$r" = 0 ] && grep -q 'systemctl reload sshd' "$T/installer.out" && [ "$(systemctl is-enabled plisur-verifier.timer)" = enabled ]
verif ssh_installer_sous_selinux $? "code $r ; $(grep -o 'OpenSSH rechargé ([^)]*)' "$T/installer.out")"
[ "$r" = 0 ] || tail -n 5 "$T/installer.out"

# 3. Un dépôt par SFTP, remis par le facteur sous son service durci, déchiffré à l'identique.
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
head -c 200000 /dev/urandom > "$T/plan.dwg"
printf 'put %s /envoyer/cabinet/plan.dwg\nbye\n' "$T/plan.dwg" > "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
d=$?
systemctl start plisur-facteur.service
r=$?
journalctl -u plisur-facteur.service --no-pager -o cat > "$T/facteur.log" 2>&1
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/facteur.log" | head -n 1)
[ "$d" = 0 ] && [ "$r" = 0 ] && [ -n "$ID" ] && [ "$(systemctl show plisur-facteur.service -p Result --value)" = success ] \
    && /b/age_essai dechiffrer "$T/cabinet_age" "/srv/plisur/comptes/cabinet/entree/$ID.age" | cmp -s - "$T/plan.dwg"
verif depot_remis_sous_selinux $? "sftp $d ; $(grep '^BILAN' "$T/facteur.log" | tail -n 1 | cut -c1-70)"

# 4. La conservation et l'autocontrôle par leurs services durcis.
OUBLIE=$(printf '%032d' 0 | tr 0 9)
echo "chiffré oublié" > "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age"
touch -d '40 days ago' "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age"
systemctl start plisur-conservation.service
r=$?
journalctl -u plisur-conservation.service --no-pager -o cat > "$T/conservation.log" 2>&1
[ "$r" = 0 ] && [ "$(systemctl show plisur-conservation.service -p Result --value)" = success ] \
    && grep -q "^EFFACE   $OUBLIE chez cabinet" "$T/conservation.log" && [ ! -e "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age" ]
verif conservation_sous_selinux $? "$(grep '^BILAN' "$T/conservation.log" | tail -n 1 | cut -c1-70)"
systemctl start plisur-verifier.service
# Code 1 : des avertissements (ici, Fedora 44 hors des versions essayées) ; 2 : un écart critique.
r=$(systemctl show plisur-verifier.service -p ExecMainStatus --value)
journalctl -u plisur-verifier.service --no-pager -o cat > "$T/verifier.log" 2>&1
[ "$r" -le 1 ] && ! grep -q '^CRITIQUE' "$T/verifier.log"
verif autocontrole_sous_selinux $? "$(grep -c '^OK' "$T/verifier.log") OK, $(grep -c '^AVERT' "$T/verifier.log") avertissement(s), $(grep -c '^CRITIQUE' "$T/verifier.log") critique(s)"
grep -E '^(AVERT|CRITIQUE)' "$T/verifier.log" | cut -c1-150 | sed 's/^/  /'

# 5. Aucun refus de SELinux pendant l'essai (journal d'audit et journal système).
# --input-logs et < /dev/null : sans terminal, ausearch lirait son entrée et attendrait sans fin.
{ ausearch --input-logs -m AVC,USER_AVC -ts "$(date -d "@$debut" '+%m/%d/%Y')" "$(date -d "@$debut" '+%H:%M:%S')" < /dev/null 2> /dev/null
  journalctl --since "@$debut" --no-pager -o cat 2> /dev/null; } | grep 'avc: *denied' > "$T/avc.out"
n=$(wc -l < "$T/avc.out")
[ "$n" = 0 ]
verif aucun_refus_selinux $? "$n refus pendant l'essai, dont $(grep -c 'plisur' "$T/avc.out") qui nomment Plisur"
head -n 5 "$T/avc.out" | cut -c1-200 | sed 's/^/  /'

# Environnement de la machine, pour le tableau des versions essayées (cargo xtask versions, doc 19 § 7).
echo "ENV contexte=machine;$(/usr/sbin/plisur-admin environnement | tr '\n' ';')"
