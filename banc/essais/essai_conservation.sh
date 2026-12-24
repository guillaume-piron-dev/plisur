#!/bin/sh
# Durées de conservation (ticket #38) dans l'image du banc, sans réseau, avec de vrais utilisateurs. Un journal de
# trois remises vieilles de 400 jours, écrit à la main avec sa chaîne d'empreintes (une vraie tournée l'accepte et
# écrit à sa suite), un fichier oublié depuis 40 jours chez cabinet, un dépôt retenu depuis 40 jours (relation
# retirée) : `plisur-facteur conservation`, sous l'UID du facteur, efface les oubliés, retire les vieux maillons et
# leurs accusés en s'arrêtant au premier dont le fichier attend encore, écrit l'ancre ; le journal se vérifie ensuite,
# la chaîne continue, une ancre retouchée est vue. Prérequis, montés en lecture seule dans /b : plisur-admin,
# plisur-sftp, plisur-facteur et l'exemple age_essai. Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
non() { if [ "$1" = 0 ]; then echo 1; else echo 0; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
J=/var/lib/plisur/journal/journal.txt
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
T=$(mktemp -d)
chmod 0755 "$T"
for u in dupont cabinet martin; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
/b/age_essai cle "$T/martin_age" "$T/martin_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer martin --cle-ssh "$T/martin.pub" --reception --destinataires "$T/martin_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" relation ajouter dupont martin > /dev/null
"$A" facteur preparer > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
deposer() {
  printf 'put %s /envoyer/%s/%s\nbye\n' "$1" "$2" "$3" > "$T/lot_$3"
  # shellcheck disable=SC2086
  sftp -b "$T/lot_$3" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot_$3.out" 2>&1
}
id_de() { printf '%032d' 0 | tr 0 "$1"; }
ID1=$(id_de 1); ID2=$(id_de 2); ID3=$(id_de 3); OUBLIE=$(id_de 9)

# 1. Un journal de trois remises vieilles de 400 jours, écrit à la main : la chaîne du doc 04, calculée ici avec
#    sha256sum. Chaque remise a son accusé chez dupont ; le fichier de la deuxième attend encore chez cabinet.
VIEUX=$(($(date +%s) - 400 * 86400))
A64=$(printf '%064d' 0 | tr 0 a); B64=$(printf '%064d' 0 | tr 0 b)
p=$(printf '%064d' 0)
: > "$J"
for n in 1 2 3; do
  debut="$n $VIEUX remise $(id_de $n) dupont cabinet 100 $A64 $B64 $p"
  p=$(printf 'plisur-journal-v1\000%s' "$debut" | sha256sum | cut -c1-64)
  echo "$debut $p" >> "$J"
  echo "accusé de la remise $n" > "$C/dupont/accuses/$(id_de $n).accuse"
done
chown plisur-facteur:plisur-facteur "$J"; chmod 0640 "$J"
echo "chiffré qui attend" > "$C/cabinet/entree/$ID2.age"

# 2. Une vraie remise à cabinet, écrite à la suite (maillon 4) ; un dépôt pour martin, retenu après le retrait de la
#    relation.
head -c 100000 /dev/urandom > "$T/plan.bin"
deposer "$T/plan.bin" cabinet plan.bin
deposer "$T/plan.bin" martin plan_martin.bin
"$A" relation retirer dupont martin > /dev/null
en plisur-facteur "$F" tournee > "$T/tournee1.out" 2>&1; r=$?
ID4=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee1.out")
RETENU=$(sed -n 's/^RETENU   \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee1.out")
[ "$r" = 0 ] && [ -n "$ID4" ] && [ -n "$RETENU" ] && [ "$(wc -l < "$J")" = 4 ] && grep -q "^4 [0-9]* remise $ID4 " "$J"
verif chaine_ecrite_a_la_main_reprise $? "$(grep '^BILAN' "$T/tournee1.out" | cut -c1-70)"

# 3. Des fichiers oubliés depuis 40 jours : un chiffré remis à cabinet, le dépôt retenu pour martin.
echo "chiffré oublié" > "$C/cabinet/entree/$OUBLIE.age"
echo "manifeste oublié" > "$C/cabinet/entree/$OUBLIE.manifeste.age"
touch -d '40 days ago' "$C/cabinet/entree/$OUBLIE.age" "$C/cabinet/entree/$OUBLIE.manifeste.age" \
  "$C/dupont/sortie/martin/$RETENU".*

# 4. Jamais en root ; sous l'UID du facteur, avec les réglages par défaut (30 et 365 jours).
"$F" conservation > "$T/root.out" 2>&1
verif conservation_refuse_root "$(non $?)" "$(head -c 90 "$T/root.out")"
en plisur-facteur "$F" conservation > "$T/conservation1.out" 2>&1; r=$?
reste_retenu=$(ls "$C/dupont/sortie/martin" | wc -l)
[ "$r" = 0 ] && grep -q "^EFFACE   $OUBLIE chez cabinet" "$T/conservation1.out" \
  && grep -q "^EFFACE   $RETENU dupont → martin" "$T/conservation1.out" \
  && [ ! -e "$C/cabinet/entree/$OUBLIE.age" ] && [ ! -e "$C/cabinet/entree/$OUBLIE.manifeste.age" ] \
  && [ "$reste_retenu" = 0 ] && [ -e "$C/cabinet/entree/$ID4.age" ] && [ -e "$C/cabinet/entree/$ID4.manifeste.age" ]
verif fichiers_oublies_effaces $? "$(grep -c '^EFFACE' "$T/conservation1.out") effacé(s), remise du jour gardée ; $(grep '^REGLAGES' "$T/conservation1.out" | cut -c10-90)"
droits=$(stat -c '%a %U' "$J")
grep -q '^RETIRE   maillons 1 à 1 du journal' "$T/conservation1.out" && grep -q '^GARDE    maillon 2 ' "$T/conservation1.out" \
  && head -n 1 "$J" | grep -q '^ancre 1 [0-9a-f]\{64\}$' && [ ! -e "$C/dupont/accuses/$ID1.accuse" ] \
  && [ -e "$C/dupont/accuses/$ID2.accuse" ] && [ -e "$C/dupont/accuses/$ID3.accuse" ] && [ "$droits" = '640 plisur-facteur' ]
verif maillon_encore_utile_garde $? "$(grep '^GARDE' "$T/conservation1.out" | cut -c10-80) ; journal $droits"

# 5. cabinet a retiré son fichier : la passe suivante retire les maillons 2 et 3 et leurs accusés, garde le 4.
rm -f "$C/cabinet/entree/$ID2.age"
en plisur-facteur "$F" conservation > "$T/conservation2.out" 2>&1; r=$?
[ "$r" = 0 ] && grep -q '^RETIRE   maillons 2 à 3 du journal (plus de 365 jour(s)) et 2 accusé(s)' "$T/conservation2.out" \
  && head -n 1 "$J" | grep -q '^ancre 3 ' && [ "$(wc -l < "$J")" = 2 ] \
  && [ ! -e "$C/dupont/accuses/$ID2.accuse" ] && [ ! -e "$C/dupont/accuses/$ID3.accuse" ] && [ -e "$C/dupont/accuses/$ID4.accuse" ]
verif maillons_et_accuses_retires $? "$(grep '^BILAN' "$T/conservation2.out" | cut -c10-110)"

# 6. Le journal se vérifie, l'accusé gardé aussi ; la chaîne continue au numéro 5.
"$A" journal verifier > "$T/journal1.out" 2>&1; r=$?
cp "$C/dupont/accuses/$ID4.accuse" "$T/accuse4.txt" && chmod 0644 "$T/accuse4.txt"
en dupont "$A" accuse verifier "$T/accuse4.txt" > "$T/accuse4.out" 2>&1; a=$?
[ "$r" = 0 ] && [ "$a" = 0 ] && grep -q '1 maillon(s)' "$T/journal1.out" && grep -q 'maillons 1 à 3 retirés' "$T/journal1.out" \
  && grep -q '1 accusé(s) concordant(s) ; 0 faute(s)' "$T/journal1.out"
verif journal_verifie_apres_conservation $? "$(grep '^BILAN' "$T/journal1.out" | cut -c10-60)… ; accusé : $(grep -o 'maillon [0-9]*' "$T/accuse4.out" | head -n 1)"
head -c 50000 /dev/urandom > "$T/suite.bin"
deposer "$T/suite.bin" cabinet suite.bin
en plisur-facteur "$F" tournee > "$T/tournee2.out" 2>&1; r=$?
"$A" journal verifier > "$T/journal2.out" 2>&1; v=$?
[ "$r" = 0 ] && [ "$v" = 0 ] && grep -q '^5 [0-9]* remise ' "$J" && grep -q '2 maillon(s)' "$T/journal2.out" \
  && grep -q '2 accusé(s) concordant(s)' "$T/journal2.out"
verif chaine_continue_apres_ancre $? "$(grep '^BILAN' "$T/tournee2.out" | cut -c10-100)"

# 7. Une ancre retouchée est vue, et le facteur n'écrit plus à sa suite.
cp "$J" "$T/journal_bon"
e=$(head -n 1 "$J" | cut -d' ' -f3)
case $e in 0*) f=1 ;; *) f=0 ;; esac
sed "1s/$e/$f$(echo "$e" | cut -c2-)/" "$T/journal_bon" > "$J"
"$A" journal verifier > "$T/journal3.out" 2>&1; v=$?
deposer "$T/suite.bin" cabinet suite2.bin
en plisur-facteur "$F" tournee > "$T/tournee3.out" 2>&1; r=$?
[ "$v" = 2 ] && [ "$r" != 0 ] && grep -q 'altéré, ligne 2' "$T/journal3.out" && ! grep -q '^REMIS' "$T/tournee3.out"
verif ancre_retouchee_vue $? "$(grep -m1 '^CRITIQUE' "$T/journal3.out" | cut -c10-90)"
cat "$T/journal_bon" > "$J"

# 8. Réglages illisibles : rien n'est effacé ; 0 : jamais. plisur-admin verifier montre les réglages.
echo "vieux" > "$C/cabinet/entree/$OUBLIE.age"; touch -d '400 days ago' "$C/cabinet/entree/$OUBLIE.age"
printf 'fichiers = trente\n' > /etc/plisur/conservation.txt
en plisur-facteur "$F" conservation > "$T/conservation3.out" 2>&1; r=$?
[ "$r" != 0 ] && [ -e "$C/cabinet/entree/$OUBLIE.age" ] && grep -q 'rien effacé' "$T/conservation3.out"
verif reglages_illisibles_rien_efface $? "$(cut -c1-100 "$T/conservation3.out" | head -n 1)"
printf '# jamais rien effacé\nfichiers = 0\ntraces = 0\n' > /etc/plisur/conservation.txt
en plisur-facteur "$F" conservation > "$T/conservation4.out" 2>&1; r=$?
"$A" verifier > "$T/verifier.out" 2>&1
[ "$r" = 0 ] && [ -e "$C/cabinet/entree/$OUBLIE.age" ] && grep -q '^BILAN    0 fichier(s) effacé(s), 0 maillon(s)' "$T/conservation4.out" \
  && grep -Eq '^INFO +conservation +fichiers jamais retirés : jamais effacés ; journal et accusés : jamais effacés \(conservation.txt\)' "$T/verifier.out"
verif zero_jamais_et_reglages_montres $? "$(grep -E '^[A-Z]+ +conservation' "$T/verifier.out" | head -n 1 | cut -c1-100)"
