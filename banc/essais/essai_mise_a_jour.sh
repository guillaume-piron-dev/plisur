#!/bin/sh
# Passage à la version suivante sur une vraie Debian 13 avec systemd, dans une
# machine virtuelle jetable (banc/machine.ps1 -Essai essai_mise_a_jour.sh -Ancien <.deb>). La version d'avant les
# durées de conservation (commit 994d367, paquet 0.1.0~avant1) est installée et mise en service, un dépôt attend ; le
# paquet actuel s'installe par-dessus. Puis le retrait, qui garde les données, et la réinstallation, qui les reprend.
# Copiés avant : /pa (l'ancien .deb), /p (l'actuel), /b (age_essai), /e (essais). Lancé en root.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
export DEBIAN_FRONTEND=noninteractive
T=$(mktemp -d)
chmod 0755 "$T"
A=/usr/sbin/plisur-admin
C=/srv/plisur/comptes
ANCIEN=$(ls /pa/plisur_*_amd64.deb | head -n 1)
NOUVEAU=$(ls /p/plisur_*_amd64.deb | head -n 1)
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), $(systemctl --version | head -n 1) ; $(basename "$ANCIEN") puis $(basename "$NOUVEAU")"

# 0. L'ancienne version en service : comptes, OpenSSH, un dépôt remis (maillon 1, accusé), un second en attente.
apt-get install -y -qq "$ANCIEN" > "$T/apt_ancien.out" 2>&1
r=$?
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
systemctl start ssh
"$A" ssh installer > "$T/installer.out" 2>&1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
deposer() {
  printf 'put %s /envoyer/cabinet/%s\nbye\n' "$1" "$2" > "$T/lot_$2"
  # shellcheck disable=SC2086
  sftp -b "$T/lot_$2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot_$2.out" 2>&1
}
head -c 100000 /dev/urandom > "$T/premier.bin"
head -c 120000 /dev/urandom > "$T/second.bin"
deposer "$T/premier.bin" premier.bin
systemctl stop plisur-facteur.timer
systemctl start plisur-facteur.service
deposer "$T/second.bin" second.bin
avant=$(dpkg-query -W -f '${Version}' plisur 2> /dev/null)
attente=$(find "$C/dupont/sortie/cabinet" -maxdepth 1 -name '*.age' ! -name '*.manifeste.age' | wc -l)
"$A" journal verifier > "$T/journal0.out" 2>&1
[ "$r" = 0 ] && [ "$avant" = '0.1.0~avant1' ] && [ "$attente" = 1 ] && grep -q '1 maillon(s)' "$T/journal0.out" \
    && [ ! -e /usr/lib/systemd/system/plisur-conservation.timer ]
verif ancienne_version_en_service $? "$avant ; 1 remis, $attente en attente ; pas de minuterie de conservation"

# 1. Le paquet actuel par-dessus : la minuterie de conservation arrive et s'active ; les autres restent actives.
apt-get install -y -qq "$NOUVEAU" > "$T/apt_nouveau.out" 2>&1
r=$?
apres=$(dpkg-query -W -f '${Version}' plisur 2> /dev/null)
c=$(systemctl is-enabled plisur-conservation.timer)/$(systemctl is-active plisur-conservation.timer)
f=$(systemctl is-active plisur-facteur.timer)
v=$(systemctl is-enabled plisur-verifier.timer)
[ "$r" = 0 ] && [ "$apres" = "$(dpkg-deb -f "$NOUVEAU" Version)" ] && [ "$c" = enabled/active ] && [ "$f" = active ] && [ "$v" = enabled ]
verif mise_a_jour_du_paquet $? "$avant → $apres ; conservation $c, facteur $f, autocontrôle $v"
[ "$r" = 0 ] || tail -n 5 "$T/apt_nouveau.out"

# 2. Les données d'avant : le dépôt en attente remis et déchiffré, journal et accusés vérifiés.
systemctl start plisur-facteur.service
r=$?
ID2=$(journalctl -u plisur-facteur.service --no-pager -o cat | sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' | tail -n 1)
"$A" journal verifier > "$T/journal1.out" 2>&1
j=$?
[ "$r" = 0 ] && [ "$j" = 0 ] && [ -n "$ID2" ] && grep -q '2 maillon(s)' "$T/journal1.out" \
    && grep -q '2 accusé(s) concordant(s)' "$T/journal1.out" \
    && /b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$ID2.age" | cmp -s - "$T/second.bin"
verif depot_d_avant_remis_apres_mise_a_jour $? "$(grep '^BILAN' "$T/journal1.out" | cut -c10-90)"

# 3. La conservation sur les données d'avant, par son service durci.
systemctl start plisur-conservation.service
r=$?
journalctl -u plisur-conservation.service --no-pager -o cat > "$T/conservation.log" 2>&1
[ "$r" = 0 ] && [ "$(systemctl show plisur-conservation.service -p Result --value)" = success ] \
    && grep -q '^BILAN    0 fichier(s) effacé(s), 0 maillon(s)' "$T/conservation.log"
verif conservation_sur_les_donnees_d_avant $? "$(grep '^BILAN' "$T/conservation.log" | tail -n 1 | cut -c1-80)"

# 4. Retrait : minuteries arrêtées, programmes partis, données gardées.
apt-get remove -y -qq plisur > "$T/remove.out" 2>&1
r=$?
[ "$r" = 0 ] && ! systemctl is-active --quiet plisur-facteur.timer && ! systemctl is-active --quiet plisur-conservation.timer \
    && [ ! -e /usr/sbin/plisur-admin ] && [ -s /var/lib/plisur/journal/journal.txt ] && [ -e "$C/cabinet/entree/$ID2.age" ] \
    && [ -e /etc/plisur/facteur/cle_accuses ] && [ -e "$C/dupont/accuses/$ID2.accuse" ]
verif retrait_garde_les_donnees $? "code $r ; journal, dépôts, accusés et clé gardés"

# 5. Réinstallation : tout est repris.
apt-get install -y -qq "$NOUVEAU" > "$T/reinstall.out" 2>&1
r=$?
"$A" journal verifier > "$T/journal2.out" 2>&1
j=$?
[ "$r" = 0 ] && [ "$j" = 0 ] && grep -q '2 maillon(s)' "$T/journal2.out" && grep -q '2 accusé(s) concordant(s)' "$T/journal2.out" \
    && [ "$(systemctl is-active plisur-facteur.timer)" = active ] && [ "$(systemctl is-active plisur-conservation.timer)" = active ]
verif reinstallation_reprend_tout $? "code $r ; $(grep '^BILAN' "$T/journal2.out" | cut -c10-80)"
