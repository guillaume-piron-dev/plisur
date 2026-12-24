#!/bin/sh
# Charge et disque plein dans l'image du banc, sans réseau, avec /srv/plisur sur un tmpfs de 96 Mio
# (posé par `cargo xtask banc`) : 50 dépôts simultanés, puis le disque plein pendant un dépôt et pendant une remise.
# Prérequis, montés en lecture seule dans /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai.
# Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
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
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
S=$C/dupont/sortie/cabinet
E=$C/cabinet/entree
libre() { df -Pk /srv/plisur | awk 'NR == 2 { print $4 }'; } # Kio
remplir() { # remplir <Kio à laisser libres> : un fichier de root qui prend le reste du tmpfs
  head -c $((($(libre) - $1) * 1024)) /dev/zero > /srv/plisur/remplissage 2> /dev/null
}
deposer() { # deposer <fichier> <nom> : code de sortie de sftp
  printf 'put %s /envoyer/cabinet/%s\nbye\n' "$1" "$2" > "$T/lot_$2"
  # shellcheck disable=SC2086
  sftp -b "$T/lot_$2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot_$2.out" 2>&1
}
compter() { find "$1" -maxdepth 1 -type f -name "$2" | wc -l; }
maillons() { "$A" journal verifier 2> /dev/null | grep -o '[0-9]* maillon(s)' | grep -o '^[0-9]*'; }

# 1. 50 dépôts simultanés de 256 Kio, freinés (50 Ko/s chacun) pour qu'ils se chevauchent tous.
head -c 262144 /dev/urandom > "$T/petit.bin"
i=0
while [ "$i" -lt 50 ]; do
  printf 'put %s /envoyer/cabinet/charge_%s.bin\nbye\n' "$T/petit.bin" "$i" > "$T/lot_c$i"
  # shellcheck disable=SC2086
  (sftp -l 400 -b "$T/lot_c$i" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1; echo $? > "$T/code_$i") &
  i=$((i + 1))
  sleep 0.1
done
pic=0; fd=0; rss=0
for _ in 1 2 3 4 5 6 7 8 9 10 11 12; do
  n=0
  for p in /proc/[0-9]*; do
    [ "$(cat "$p/comm" 2> /dev/null)" = plisur-sftp ] || continue
    n=$((n + 1))
    f=$(ls "$p/fd" 2> /dev/null | wc -l); [ "$f" -gt "$fd" ] && fd=$f
    m=$(awk '/^VmRSS/ { print $2 }' "$p/status" 2> /dev/null); [ -n "$m" ] && [ "$m" -gt "$rss" ] && rss=$m
  done
  [ "$n" -gt "$pic" ] && pic=$n
  sleep 0.5
done
wait
ok=$(cat "$T"/code_* | grep -c '^0$')
termines=$(find "$S" -maxdepth 1 -type f -regextype posix-extended -regex '.*/[0-9a-f]{32}\.age' | wc -l)
partiels=$(compter "$S" '*.partiel')
[ "$ok" = 50 ] && [ "$termines" = 50 ] && [ "$partiels" = 0 ] && [ "$pic" -ge 25 ] && [ "$fd" -le 64 ] && [ "$rss" -le 65536 ]
verif charge_50_depots_simultanes $? "$ok réussis, $termines dépôts, pic de $pic sessions, au plus $fd descripteurs et $((rss / 1024)) Mio par session"
en plisur-facteur "$F" tournee > "$T/tournee_c.out" 2>&1
r=$?; [ "$r" = 0 ] && grep -q '^BILAN    50 remis, 0 retenus, 0 en erreur' "$T/tournee_c.out" && [ "$(compter "$S" '*')" = 0 ]
verif charge_50_remis $? "$(grep '^BILAN' "$T/tournee_c.out" | cut -c1-60)"

# 2. Disque plein pendant un dépôt : refusé, rien ne reste, autocontrôle averti, service sain une fois la place rendue.
head -c 3145728 /dev/urandom > "$T/moyen.bin"
remplir 1024
deposer "$T/moyen.bin" plein.bin; r=$?
[ "$r" != 0 ] && [ "$(compter "$S" '*')" = 0 ]
verif disque_plein_depot_refuse_sans_reste $? "code $r, $(compter "$S" '*') fichier(s) dans la sortie, $(libre) Kio libres"
"$A" verifier --sans-fermer > "$T/verifier.out" 2>&1
grep -Eq '^AVERT.*disque.*Mio libres' "$T/verifier.out"
verif verifier_signale_disque_plein $? "$(grep -E '^[A-Z]+ +disque' "$T/verifier.out" | cut -c1-80)"
rm -f /srv/plisur/remplissage
deposer "$T/petit.bin" apres.bin; r=$?
[ "$r" = 0 ] && [ "$(compter "$S" '*.age')" = 2 ]
verif service_sain_apres_disque_plein $? "code $r, dépôt et manifeste écrits"

# 3. Disque plein pendant une remise : rien de perdu ni d'inscrit, la remise se fait une fois la place rendue.
en plisur-facteur "$F" tournee > /dev/null 2>&1
deposer "$T/moyen.bin" remise.bin
avant=$(maillons)
remplir 512
en plisur-facteur "$F" tournee > "$T/tournee_p.out" 2>&1; r=$?
apres=$(maillons)
[ "$r" != 0 ] && [ "$(compter "$S" '*.manifeste.age')" -ge 1 ] && [ "$(compter "$E" '*.partiel')" = 0 ] && [ "$avant" = "$apres" ] \
  && [ "$(find "$E" -maxdepth 1 -type f -regextype posix-extended -regex '.*/[0-9a-f]{32}\.age' -size +2M | wc -l)" = 0 ]
verif disque_plein_remise_rien_perdu $? "code $r, journal $avant → $apres maillon(s), $(grep -c '^ERREUR' "$T/tournee_p.out") erreur(s)"
rm -f /srv/plisur/remplissage
en plisur-facteur "$F" tournee > "$T/tournee_r.out" 2>&1; r=$?
[ "$r" = 0 ] && [ "$(compter "$S" '*')" = 0 ] && [ "$(maillons)" -gt "$apres" ]
verif remise_reprise_apres_disque_plein $? "$(grep '^BILAN' "$T/tournee_r.out" | cut -c1-60)"

# 4. Plafond d'un compte (EXG-16) : atteint, le compte est refusé et l'administrateur averti (sftp d'OpenSSH n'affiche
# que « Failure », pas le message du serveur) ; un autre dépose encore ; relevé, il repart.
ssh-keygen -q -t ed25519 -N '' -f "$T/martin"
"$A" compte creer martin --cle-ssh "$T/martin.pub" > /dev/null
"$A" relation ajouter martin cabinet > /dev/null
"$A" compte quota dupont 300000 > /dev/null
deposer "$T/petit.bin" sous_plafond.bin; r1=$?
deposer "$T/petit.bin" au_dela.bin; r2=$?
"$A" verifier --sans-fermer > "$T/verifier_q.out" 2>&1
[ "$r1" = 0 ] && [ "$r2" != 0 ] && [ "$(compter "$S" '*')" = 2 ] && grep -Eq '^AVERT.*plafond.*dupont' "$T/verifier_q.out"
verif plafond_du_compte_refuse $? "sous le plafond : $r1, au-delà : $r2 ; $(grep -E '^AVERT.*plafond' "$T/verifier_q.out" | cut -c1-90)"
printf 'put %s /envoyer/cabinet/martin.bin\nbye\n' "$T/petit.bin" > "$T/lot_martin"
# shellcheck disable=SC2086
sftp -b "$T/lot_martin" -i "$T/martin" $O martin@127.0.0.1 > "$T/martin.out" 2>&1
r=$?; [ "$r" = 0 ] && [ "$(compter "$C/martin/sortie/cabinet" '*')" = 2 ]
verif plafond_un_autre_compte_depose $? "martin : code $r"
"$A" compte quota dupont 53687091200 > /dev/null
occupe=$(find "$E" -type f -printf '%s\n' | awk '{ s += $1 } END { print s + 0 }')
"$A" compte quota cabinet $((occupe + 300000)) > /dev/null
en plisur-facteur "$F" tournee > "$T/tournee_q.out" 2>&1
retenus=$(grep -c '^RETENU.*pleine' "$T/tournee_q.out")
"$A" compte quota cabinet 53687091200 > /dev/null
en plisur-facteur "$F" tournee > "$T/tournee_q2.out" 2>&1; r=$?
[ "$retenus" = 1 ] && [ "$r" = 0 ] && [ "$(compter "$S" '*')" = 0 ] && [ "$(compter "$C/martin/sortie/cabinet" '*')" = 0 ]
verif plafond_de_reception_le_depot_attend $? "$retenus dépôt retenu, puis $(grep '^BILAN' "$T/tournee_q2.out" | cut -c1-40)"
