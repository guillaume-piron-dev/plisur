#!/bin/sh
# Guide de l'administrateur, § 4 et § 12, sur une vraie Fedora (SELinux en mode strict) : OpenSSH sur un autre port que
# 22, puis la dérogation D9 sur le sien, chaque port déclaré d'abord à SELinux par `semanage port`, comme le dit le
# guide. Machine virtuelle jetable : banc/machine.ps1 -Famille fedora -Essai essai_machine_fedora_port.sh. Copiés
# avant : /p (le .rpm), /b (age_essai), /e (essais). Lancé en root. À la fin, OpenSSH revient sur le port 22 :
# machine.ps1 s'y reconnecte (constat C14).
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
T=$(mktemp -d)
chmod 0755 "$T"
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), SELinux $(getenforce), $(rpm -q openssh-server)"
debut=$(date +%s)
ecoute() { ss -ltnH "sport = :$1" | grep -q LISTEN; }

# 1. Le paquet, et semanage (policycoreutils-python-utils), absent de l'image Cloud.
P=$(ls /p/plisur-*.x86_64.rpm | head -n 1)
dnf install -y -q "$P" policycoreutils-python-utils > "$T/dnf.out" 2>&1
r=$?
[ "$r" = 0 ] && [ "$(getenforce)" = Enforcing ] && command -v semanage > /dev/null
verif rpm_et_semanage $? "dnf $r ; $(rpm -q plisur) ; $(rpm -q policycoreutils-python-utils) ; SELinux $(getenforce)"
[ "$r" = 0 ] || tail -n 5 "$T/dnf.out"
A=/usr/sbin/plisur-admin
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null

# 2. § 4 : le port déclaré, puis OpenSSH branché dessus.
semanage port -a -t ssh_port_t -p tcp 2222
s=$?
"$A" ssh installer --groupe-admin wheel --port 2222 > "$T/installer.out" 2>&1
r=$?
sleep 3
ecoute 2222 && ! ecoute 22
verif openssh_sur_le_port_2222 $? "semanage $s ; ssh installer $r ; écoute : $(ss -ltnH | awk '{print $4}' | tr '\n' ' ')"
[ "$r" = 0 ] || tail -n 5 "$T/installer.out"
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
head -c 100000 /dev/urandom > "$T/plan.dwg"
printf 'put %s /envoyer/cabinet/plan.dwg\nbye\n' "$T/plan.dwg" > "$T/lot"
# shellcheck disable=SC2086
sftp -P 2222 -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
d=$?
systemctl start plisur-facteur.service
journalctl -u plisur-facteur.service --no-pager -o cat > "$T/facteur.log" 2>&1
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/facteur.log" | head -n 1)
[ "$d" = 0 ] && [ -n "$ID" ] && /b/age_essai dechiffrer "$T/cabinet_age" "/srv/plisur/comptes/cabinet/entree/$ID.age" | cmp -s - "$T/plan.dwg"
verif depot_par_le_port_2222 $? "sftp $d ; remis : ${ID:-aucun}"

# 3. § 12 : la dérogation D9 sur un second port, déclaré de même ; un client sans post-quantique dépose.
semanage port -a -t ssh_port_t -p tcp 2223
s=$?
"$A" derogation activer --port 2223 > "$T/derogation.out" 2>&1
r=$?
"$A" compte compat dupont oui > /dev/null 2>&1
sleep 3
ecoute 2223
verif derogation_sur_le_port_2223 $? "semanage $s ; derogation activer $r ; écoute : $(ss -ltnH | awk '{print $4}' | tr '\n' ' ')"
[ "$r" = 0 ] || tail -n 5 "$T/derogation.out"
printf 'put %s /envoyer/cabinet/plan_classique.dwg\nbye\n' "$T/plan.dwg" > "$T/lot2"
# shellcheck disable=SC2086
sftp -P 2223 -o KexAlgorithms=curve25519-sha256 -b "$T/lot2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot2.out" 2>&1
d=$?
verif depot_classique_par_la_derogation "$d" "sftp $d (échange curve25519-sha256 seul)"
[ "$d" = 0 ] || tail -n 3 "$T/depot2.out"

# 4. Retour au port 22, dérogation levée. `ssh installer` garde le port déjà choisi : --port 22 le remet (essai du
# 24/12 : sans lui, OpenSSH restait sur 2222).
"$A" derogation desactiver > /dev/null 2>&1
"$A" ssh installer --groupe-admin wheel --port 22 > "$T/installer22.out" 2>&1
r=$?
sleep 3
ecoute 22 && ! ecoute 2222 && ! ecoute 2223
verif retour_au_port_22 $? "ssh installer $r ; écoute : $(ss -ltnH | awk '{print $4}' | tr '\n' ' ')"

# 5. Aucun refus de SELinux pendant l'essai.
{ ausearch --input-logs -m AVC,USER_AVC -ts "$(date -d "@$debut" '+%m/%d/%Y')" "$(date -d "@$debut" '+%H:%M:%S')" < /dev/null 2> /dev/null
  journalctl --since "@$debut" --no-pager -o cat 2> /dev/null; } | grep 'avc: *denied' > "$T/avc.out"
n=$(wc -l < "$T/avc.out")
[ "$n" = 0 ]
verif aucun_refus_selinux $? "$n refus pendant l'essai"
head -n 5 "$T/avc.out" | cut -c1-200 | sed 's/^/  /'
