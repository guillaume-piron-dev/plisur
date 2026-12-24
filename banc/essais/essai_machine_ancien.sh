#!/bin/sh
# Essai sur une vraie Debian 11 (noyau 5.10, sans Landlock ; OpenSSH 8.4), dans une machine virtuelle jetable
# (banc/machine.ps1 -Essai essai_machine_ancien.sh) : Plisur refuse de s'installer, clairement, et ne laisse rien
# (constat C10, essayé jusqu'ici dans un conteneur, noyau simulé). Copié avant : /p (le .deb). Lancé en root.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
export DEBIAN_FRONTEND=noninteractive
T=$(mktemp -d)
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), modules de sécurité : $(cat /sys/kernel/security/lsm 2> /dev/null), $(dpkg-query -W -f '${Package} ${Version}' openssh-server 2> /dev/null)"
P=$(ls /p/plisur_*_amd64.deb | head -n 1)

# 1. apt refuse : OpenSSH 10 est exigé (D1), Debian 11 n'a que la 8.4.
apt-get install -y -q "$P" > "$T/apt.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q 'openssh-server (>= 1:10.0)' "$T/apt.out"
verif apt_refuse_openssh_trop_ancien $? "code $r ; $(grep -m1 'Depends: openssh-server' "$T/apt.out" | sed 's/^ *//' | cut -c1-100)"

# 2. dpkg -i, dépendances passées outre : le script d'avant installation refuse le noyau sans Landlock.
dpkg -i "$P" > "$T/dpkg.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q "Plisur refuse de s'installer : noyau Linux $(uname -r), il faut 5.13 au moins" "$T/dpkg.out"
verif preinst_refuse_noyau_sans_landlock $? "code $r ; $(grep -m1 'refuse' "$T/dpkg.out" | cut -c1-100)"

# 3. Rien n'est resté : ni paquet, ni programme, ni utilisateur, ni dossier.
st=$(dpkg-query -W -f '${Status}' plisur 2> /dev/null)
r=0
case "$st" in *" installed" | *half* | *unpacked*) r=1 ;; esac
[ "$r" = 0 ] && [ ! -e /usr/sbin/plisur-admin ] && [ ! -e /usr/libexec/plisur ] && ! getent passwd plisur-facteur > /dev/null \
    && [ ! -e /etc/plisur ]
verif rien_installe $? "statut dpkg « ${st:-aucun} »"
