#!/bin/sh
# Sauvegarde et restauration (ticket #31) dans l'image du banc, sans réseau : un serveur Plisur qui a remis un dépôt
# (accusé et journal) et en garde un en attente est sauvegardé, effacé jusqu'à l'état d'un serveur neuf (comptes
# supprimés, nouvelles clés d'hôte, numéros d'utilisateurs décalés), puis restauré ; le dépôt en attente est remis et
# déchiffré, l'accusé d'avant se vérifie, les clients reconnaissent la clé d'hôte. La copie distante du journal, en
# avance sur la sauvegarde, reçoit la marque de restauration et se compare en deux époques une fois la restauration
# confirmée (#59). Prérequis, montés en lecture seule
# dans /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai. Chaque vérification écrit
# « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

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
ssh-keygen -A > /dev/null
demarrer_sshd() {
  "$A" ssh generer > /etc/ssh/sshd_config
  mkdir -p /run/sshd
  /usr/sbin/sshd -E "$T/sshd.log"
  sleep 1
}
arreter_sshd() {
  for p in /proc/[0-9]*; do [ "$(cat "$p/comm" 2> /dev/null)" = sshd ] && kill "${p#/proc/}" 2> /dev/null; done
  sleep 1
}
demarrer_sshd
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=$T/known_hosts -o StrictHostKeyChecking=accept-new -o LogLevel=ERROR"
deposer() {
  printf 'put %s /envoyer/cabinet/%s\nbye\n' "$1" "$2" > "$T/lot_$2"
  # shellcheck disable=SC2086
  sftp -b "$T/lot_$2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot_$2.out" 2>&1
}
maillons() { "$A" journal verifier 2> /dev/null | grep -o '[0-9]* maillon(s)' | grep -o '^[0-9]*'; }

# Avant : un dépôt remis (accusé, journal), un second en attente.
head -c 200000 /dev/urandom > "$T/premier.bin"
MARQUE="PLISUR-CLAIR-SAUVEGARDE-$(head -c 8 /dev/urandom | od -An -tx1 | tr -d ' \n')"
{ echo "$MARQUE"; head -c 300000 /dev/urandom; } > "$T/second.bin"
deposer "$T/premier.bin" premier.bin
en plisur-facteur "$F" tournee > "$T/tournee1.out" 2>&1
ID1=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee1.out")
cp "$C/dupont/accuses/$ID1.accuse" "$T/accuse1.txt" && chmod 0644 "$T/accuse1.txt"
deposer "$T/second.bin" second.bin
empreinte_avant=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
uid_avant=$(id -u dupont)
m_avant=$(maillons)

# Sauvegarde.
"$A" sauvegarde /root/sauvegarde > "$T/sauvegarde.out" 2>&1; r=$?
modes=$(stat -c '%a' /root/sauvegarde /root/sauvegarde/donnees.tar /root/sauvegarde/secrets.tar | tr '\n' ' ')
[ "$r" = 0 ] && [ "$modes" = '700 600 600 ' ]
verif sauvegarde_creee $? "code $r ; droits $modes"
tar -tf /root/sauvegarde/donnees.tar > "$T/donnees.liste"
tar -tf /root/sauvegarde/secrets.tar > "$T/secrets.liste"
! grep -qx 'etc/plisur/facteur/cle_accuses' "$T/donnees.liste" && ! grep -q 'ssh_host' "$T/donnees.liste" \
  && grep -qx 'etc/plisur/facteur/cle_accuses' "$T/secrets.liste" && grep -q 'ssh_host_ed25519_key$' "$T/secrets.liste" \
  && ! grep -a -q -F "$MARQUE" /root/sauvegarde/donnees.tar /root/sauvegarde/secrets.tar
verif sauvegarde_secrets_a_part $? "$(wc -l < "$T/donnees.liste") membres de données, $(wc -l < "$T/secrets.liste") secrets à part"

# La copie distante du journal va plus loin que la sauvegarde (#59) : le second dépôt est remis après la sauvegarde,
# et la copie a reçu ce maillon, qui sera perdu avec la restauration.
en plisur-facteur "$F" tournee > "$T/tournee_apres_sauvegarde.out" 2>&1
"$A" journal exporter > "$T/copie.jsonl" 2> /dev/null

# Un serveur neuf : plus de comptes ni de données, d'autres clés d'hôte, des numéros d'utilisateurs décalés.
arreter_sshd
userdel dupont; userdel cabinet
# Deux utilisateurs ordinaires de plus : les comptes recréés ne retrouvent pas leurs numéros.
useradd --no-create-home intrus1
useradd --no-create-home intrus2
rm -rf /etc/plisur /srv/plisur /var/lib/plisur/journal /etc/ssh/ssh_host_*
ssh-keygen -A > /dev/null
# Comme le postinst du paquet (et le premier démarrage du conteneur) : une clé des accusés neuve, jamais utilisée.
"$A" facteur preparer > /dev/null 2>&1
cle_installee=$(cat /etc/plisur/facteur/cle_accuses.pub)
"$A" restaurer /root/sauvegarde > "$T/restaurer.out" 2>&1; r=$?
empreinte_apres=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
proprio=$(stat -c '%U %G %a' "$C/dupont/sortie" "$C/cabinet/entree" | tr '\n' ';')
cle=$(stat -c '%U %a' /etc/plisur/facteur/cle_accuses)
[ "$r" = 0 ] && [ "$empreinte_apres" = "$empreinte_avant" ] && [ "$(maillons)" = "$m_avant" ] && [ "$(id -u dupont)" != "$uid_avant" ] \
  && [ "$proprio" = 'dupont plisur-facteur 2770;cabinet plisur-facteur 2770;' ] && [ "$cle" = 'plisur-facteur 400' ] \
  && [ "$(cat /etc/plisur/facteur/cle_accuses.pub)" != "$cle_installee" ] && grep -q 'jamais utilisée' "$T/restaurer.out"
verif restauration_sur_serveur_neuf $? "code $r ; uid de dupont $uid_avant → $(id -u dupont) ; $proprio clé $cle ; clé d'hôte identique ; clé de l'installation remplacée"

# Après : le dépôt en attente est remis et déchiffré, l'accusé d'avant se vérifie, le client reconnaît le serveur.
demarrer_sshd
en plisur-facteur "$F" tournee > "$T/tournee2.out" 2>&1
ID2=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee2.out")
printf 'get /recus/%s.age %s/recu.age\nbye\n' "$ID2" "$T" > "$T/lot_recus"
# shellcheck disable=SC2086
sftp -b "$T/lot_recus" -i "$T/cabinet" $O cabinet@127.0.0.1 > "$T/recus.out" 2>&1; s=$?
r=1; [ -n "$ID2" ] && [ "$s" = 0 ] && /b/age_essai dechiffrer "$T/cabinet_age" "$T/recu.age" | cmp -s - "$T/second.bin" && r=0
verif depot_en_attente_remis_apres_restauration $r "$(grep '^BILAN' "$T/tournee2.out" | cut -c1-60) ; known_hosts inchangé (code sftp $s)"
en dupont "$A" accuse verifier "$T/accuse1.txt" > "$T/accuse1.out" 2>&1
verif accuse_d_avant_verifie_apres_restauration $? "$(grep -o 'maillon [0-9]*' "$T/accuse1.out")"

# Copie distante après la restauration (#59) : l'envoi au syslog porte la marque de restauration, puis les maillons.
# Un petit récepteur syslog (perl, toujours présent sous Debian) tient lieu de relais.
perl -MIO::Socket -e 'unlink "/dev/log"; my $s = IO::Socket::UNIX->new(Type => SOCK_DGRAM, Local => "/dev/log")
  or die "$!"; chmod 0666, "/dev/log"; $| = 1; while (defined $s->recv(my $m, 65536)) { print "$m\n" }' \
  > "$T/syslog.txt" 2> "$T/syslog.err" &
RECEPTEUR=$!
sleep 1
"$A" journal exporter --syslog > "$T/envoi_restauration.out" 2>&1; r=$?
sleep 1
kill "$RECEPTEUR" 2> /dev/null
sed 's/^<30>//' "$T/syslog.txt" >> "$T/copie.jsonl"
"$A" journal verifier --copie "$T/copie.jsonl" > "$T/copie_v1.out" 2>&1; v1=$?
heure=$(sed -n 's/.*--restauration \([0-9][0-9]*\).*/\1/p' "$T/copie_v1.out" | head -n 1)
[ "$r" = 0 ] && grep -q 'marque de restauration envoyée' "$T/envoi_restauration.out" \
  && [ ! -e /var/lib/plisur/journal_restauration ] && [ -e /var/lib/plisur/journal_restauration.envoyee ] \
  && [ "$v1" = 2 ] && [ -n "$heure" ]
verif copie_apres_restauration_en_faute_sans_confirmation $? "envoi : code $r ; verifier : code $v1 ; $(grep -m1 'restauration déclarée' "$T/copie_v1.out" | cut -c1-80)"
"$A" journal verifier --copie "$T/copie.jsonl" --restauration "${heure:-0}" > "$T/copie_v2.out" 2>&1; v2=$?
[ "$v2" = 0 ] && grep -q 'confirmée' "$T/copie_v2.out" && grep -q 'perdue(s) avec la restauration : maillons 2 à 2' "$T/copie_v2.out"
verif copie_coupee_en_deux_epoques_apres_confirmation $? "code $v2 ; $(grep -m1 '^AVERT' "$T/copie_v2.out" | cut -c1-90)"

# Une seconde restauration est refusée ; une archive retouchée n'est jamais extraite.
"$A" restaurer /root/sauvegarde > "$T/restaurer2.out" 2>&1; r=$?
[ "$r" != 0 ] && grep -q 'pas neuf' "$T/restaurer2.out"
verif restauration_refusee_si_serveur_pas_neuf $? "$(cut -c1-90 "$T/restaurer2.out" | head -n 1)"
cp -a /root/sauvegarde /root/retouchee
printf 'x' | dd of=/root/retouchee/donnees.tar bs=1 seek=700 conv=notrunc 2> /dev/null
"$A" restaurer /root/retouchee > "$T/restaurer3.out" 2>&1; r=$?
[ "$r" != 0 ] && grep -q 'empreinte' "$T/restaurer3.out"
verif archive_retouchee_refusee $? "$(cut -c1-90 "$T/restaurer3.out" | head -n 1)"
