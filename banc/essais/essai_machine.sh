#!/bin/sh
# Essai sur une vraie machine Debian 13 avec systemd (constat C9), dans une machine virtuelle jetable (banc/machine.ps1) :
# d'abord le paquet sous systemd (essai_paquet_systemd.sh, le même que dans le conteneur), puis ce qu'un conteneur ne
# pouvait pas montrer : la clé du facteur montée par LoadCredential (aucune ligne AVIS), l'espace réseau privé appliqué,
# et l'instance de la dérogation D9 démarrée puis arrêtée par systemd. Copiés avant : /p (le .deb), /b (age_essai),
# /e (essais). Lancé en root.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
T=$(mktemp -d)
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), $(systemctl --version | head -n 1), virtualisation $(systemd-detect-virt)"
sh /e/essai_paquet_systemd.sh

# 1. La clé du facteur passe par LoadCredential : aucune ligne AVIS (le repli sur /etc/plisur ne sert pas ici).
journalctl -u plisur-facteur.service --no-pager -o cat > "$T/facteur.log" 2>&1
avis=$(grep -c '^AVIS' "$T/facteur.log")
grep -q '^BILAN' "$T/facteur.log" && [ "$avis" = 0 ]
verif identifiants_montes_par_systemd $? "$avis ligne(s) AVIS ; $(grep '^BILAN' "$T/facteur.log" | tail -n 1 | cut -c1-60)"

# 2. L'espace réseau privé : systemd l'applique ici (le facteur n'y voit que lo), et ne s'en plaint pas pour le facteur.
n=$(systemd-run --quiet --wait --pipe -p PrivateNetwork=yes /usr/sbin/ip -o link 2> /dev/null | wc -l)
plainte=$(journalctl --no-pager -o cat -u plisur-facteur.service | grep -ci 'privatenetwork\|network namespace')
[ "$n" = 1 ] && [ "$plainte" = 0 ]
verif reseau_prive_applique $? "$n interface(s) visible(s) dans un espace réseau privé ; $plainte plainte de systemd pour le facteur"

# 3. Dérogation D9 sous systemd : l'unité livrée désactivée démarre, écoute sur son port, puis s'arrête.
A=/usr/sbin/plisur-admin
e1=$(systemctl is-enabled plisur-sshd-compat.service 2> /dev/null)
"$A" derogation activer --port 2222 > "$T/d9.out" 2>&1
r=$?
sleep 2
"$A" verifier --sans-fermer > "$T/verifier_d9.out" 2>&1
[ "$e1" = disabled ] && [ "$r" = 0 ] && [ "$(systemctl is-active plisur-sshd-compat.service)" = active ] \
    && ss -ltn | grep -q ':2222 ' && grep -Eq '^OK +derogation +instance de la dérogation réglée' "$T/verifier_d9.out" \
    && ! grep -q '^CRITIQUE' "$T/verifier_d9.out"
verif derogation_par_systemd $? "livrée $e1 ; activée : $(systemctl is-active plisur-sshd-compat.service), port 2222 $(ss -ltn | grep -c ':2222 ') écoute(s)"
"$A" derogation desactiver > "$T/d9_fin.out" 2>&1
r=$?
sleep 1
[ "$r" = 0 ] && [ "$(systemctl is-active plisur-sshd-compat.service)" != active ] && ! ss -ltn | grep -q ':2222 ' \
    && [ "$(systemctl is-enabled plisur-sshd-compat.service 2> /dev/null)" = disabled ]
verif derogation_arretee_par_systemd $? "$(systemctl is-active plisur-sshd-compat.service), $(systemctl is-enabled plisur-sshd-compat.service 2> /dev/null)"

# Environnement de la machine, pour le tableau des versions essayées (cargo xtask versions, doc 19 § 7).
echo "ENV contexte=machine;$(/usr/sbin/plisur-admin environnement | tr '\n' ';')"
