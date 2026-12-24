#!/bin/sh
# Essai réseau dans l'image du banc : ligne dégradée (retard, gigue, pertes, doublons, désordre), paquets abîmés, coupure
# franche, perte de signal (plus aucun paquet ne passe), puis reprise ; téléchargement repris après une coupure ; le
# client Plisur qui perd le signal en plein envoi, puis reprend.
# Le réseau est dégradé sur l'interface locale avec netem (MTU ramenée à 1500 comme sur une vraie ligne).
# Prérequis : conteneur lancé avec --cap-add NET_ADMIN ; plisur-admin, plisur-sftp, plisur-facteur, plisur et age_essai
# dans /b.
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
O="$O -o ConnectTimeout=30 -o ServerAliveInterval=10 -o ServerAliveCountMax=3"
ip link set lo mtu 1500
reseau() { tc qdisc replace dev lo root netem "$@"; }

reseau delay 1ms > "$T/tc.out" 2>&1
verif netem_disponible $? "$(tr '\n' ' ' < "$T/tc.out")$(sshd -T 2> /dev/null | grep -E '^clientalive' | tr '\n' ' ')"

deposer() { # $1 fichier, $2 nom distant ; code de sftp
    printf 'put %s /envoyer/cabinet/%s\nbye\n' "$1" "$2" > "$T/lot_$2"
    # shellcheck disable=SC2086
    sftp -b "$T/lot_$2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/sftp_$2.out" 2>&1
}
# Remet ce qui attend, puis vérifie que chaque fichier remis se déchiffre en $1 ; rend le nombre de remis.
remettre_et_comparer() {
    en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
    n=0
    for id in $(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out"); do
        /b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$id.age" | cmp -s - "$1" || return 99
        n=$((n + 1))
    done
    echo "$n"
}
partiels() { find $C/dupont/sortie -name '*.partiel' | wc -l; }
sessions() { pgrep -u dupont -f plisur-sftp | wc -l; }

# 1. Ligne dégradée : TCP répare, SSH vérifie chaque paquet, le dépôt arrive intact.
head -c 4000000 /dev/urandom > "$T/gros.bin"
reseau delay 40ms 15ms distribution normal loss 3% duplicate 1% reorder 15% 50%
debut=$(date +%s); deposer "$T/gros.bin" ligne_degradee.bin; r=$?; duree=$(($(date +%s) - debut))
reseau delay 1ms
n=$(remettre_et_comparer "$T/gros.bin")
[ "$r" = 0 ] && [ "$n" = 1 ]
verif ligne_degradee_depot_intact $? "4 Mo, 40 ms ± 15, 3 % de pertes, doublons, désordre : $duree s, remis et identique"

# 2. Paquets abîmés : jamais un fichier faux sur le disque (somme TCP, puis MAC de SSH).
reseau delay 2ms corrupt 0.05%
ok=0; ko=0
for i in 1 2 3 4 5 6; do
    if deposer "$T/gros.bin" "abime_$i.bin"; then ok=$((ok + 1)); else ko=$((ko + 1)); fi
done
reseau delay 1ms
n=$(remettre_et_comparer "$T/gros.bin"); rc=$?
mac=$(grep -ci 'corrupted mac\|message authentication code incorrect\|Bad packet length' "$T/sshd.log")
[ "$rc" = 0 ] && [ "$n" = "$ok" ] && [ "$(partiels)" = 0 ]
verif paquets_abimes_jamais_acceptes $? "6 envois de 4 Mo avec 0,05 % d'octets abîmés : $ok arrivés identiques, $ko refusés, $mac rejet(s) MAC dans le journal de sshd, 0 partiel"

# 3. Coupure franche (le client meurt en plein envoi) : rien ne reste, rien n'est remis.
head -c 8000000 /dev/urandom > "$T/tres_gros.bin"
reseau delay 2ms rate 4mbit
deposer "$T/tres_gros.bin" coupure.bin & p=$!
sleep 5; pendant=$(partiels); pkill -9 -x ssh; wait $p; r=$?
sleep 3
reseau delay 1ms
n=$(remettre_et_comparer "$T/tres_gros.bin")
[ "$pendant" = 1 ] && [ "$r" != 0 ] && [ "$(partiels)" = 0 ] && [ "$(sessions)" = 0 ] && [ "$n" = 0 ]
verif coupure_franche_rien_ne_reste $? "envoi en cours ($pendant partiel), client tué : partiel effacé, session close, rien remis"

# 4. Perte de signal : plus aucun paquet ne passe, le client abandonne ; le serveur doit s'en rendre compte seul.
reseau delay 2ms rate 4mbit
deposer "$T/tres_gros.bin" signal.bin & p=$!
sleep 5; pendant=$(partiels)
reseau loss 100%
sleep 2; pkill -9 -x ssh; wait $p
t=0
while [ "$(partiels)" != 0 ] || [ "$(sessions)" != 0 ]; do
    [ "$t" -ge 150 ] && break
    sleep 5; t=$((t + 5))
done
reste=$(partiels)
reseau delay 1ms
[ "$pendant" = 1 ] && [ "$reste" = 0 ] && [ "$(sessions)" = 0 ]
verif perte_de_signal_nettoyee $? "partiel effacé et session close $t s après la perte (moins de 90 s attendu)"

# 5. Reprise après les coupures : le même envoi passe.
deposer "$T/tres_gros.bin" reprise.bin; r=$?
n=$(remettre_et_comparer "$T/tres_gros.bin")
[ "$r" = 0 ] && [ "$n" = 1 ]
verif depot_apres_coupures $? "8 Mo renvoyés, remis et identiques"

# 6. Téléchargement coupé puis repris (reget) : le destinataire ne recommence pas tout.
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out" | head -n 1)
reseau delay 2ms rate 4mbit
printf 'get /recus/%s.age %s/recu.age\nbye\n' "$ID" "$T" > "$T/lot_get"
# shellcheck disable=SC2086
sftp -b "$T/lot_get" -i "$T/cabinet" $O cabinet@127.0.0.1 > /dev/null 2>&1 & p=$!
sleep 5; pkill -9 -x ssh; wait $p
partiel=$(stat -c %s "$T/recu.age" 2> /dev/null || echo 0)
reseau delay 1ms
printf 'reget /recus/%s.age %s/recu.age\nbye\n' "$ID" "$T" > "$T/lot_reget"
# shellcheck disable=SC2086
sftp -b "$T/lot_reget" -i "$T/cabinet" $O cabinet@127.0.0.1 > "$T/reget.out" 2>&1; r=$?
total=$(stat -c %s "$T/recu.age" 2> /dev/null || echo 0)
[ "$r" = 0 ] && [ "$partiel" -gt 0 ] && [ "$partiel" -lt "$total" ] \
    && /b/age_essai dechiffrer "$T/cabinet_age" "$T/recu.age" | cmp -s - "$T/tres_gros.bin"
verif telechargement_repris $? "coupé à $partiel octets sur $total, repris sans tout recommencer, identique"

# 7. Reprise d'un envoi (reput) : le serveur n'écrit qu'à la suite ; jamais un fichier recollé ni un partiel laissé.
printf 'reput %s /envoyer/cabinet/reput.bin\nbye\n' "$T/gros.bin" > "$T/lot_reput"
# shellcheck disable=SC2086
sftp -b "$T/lot_reput" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/reput.out" 2>&1; r=$?
n=$(remettre_et_comparer "$T/gros.bin"); rc=$?
[ "$rc" = 0 ] && [ "$(partiels)" = 0 ]
verif reprise_envoi_sans_recollage $? "sftp $r, $n remis (identique s'il y en a), 0 partiel : $(tail -n 1 "$T/reput.out" | cut -c1-80)"

# 8. Le client Plisur (mode B, russh) : perte de signal en plein envoi, abandon dans les délais, puis reprise sur une
#    ligne dégradée sans renvoyer ce qui est parti ; le fichier arrive identique (ticket #28).
install -m 0755 /b/plisur /usr/local/bin/plisur
P="$T/postes"
for n in martin bureau; do plisur --dossier "$P/$n" identite creer --nom "$n" > /dev/null; done
plisur --dossier "$P/martin" identite cle-ssh > "$T/martin_ssh.pub"
plisur --dossier "$P/bureau" identite cle-ssh > "$T/bureau_ssh.pub"
plisur --dossier "$P/bureau" identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > "$T/bureau_age.pub"
"$A" compte creer bureau --cle-ssh "$T/bureau_ssh.pub" --reception --destinataires "$T/bureau_age.pub" > /dev/null
"$A" compte creer martin --cle-ssh "$T/martin_ssh.pub" --plisur > /dev/null
"$A" relation ajouter martin bureau > /dev/null
plisur --dossier "$P/martin" identite carte > "$T/martin.carte"
plisur --dossier "$P/bureau" identite carte > "$T/bureau.carte"
plisur --dossier "$P/martin" contact ajouter "$T/bureau.carte" > /dev/null
plisur --dossier "$P/bureau" contact ajouter "$T/martin.carte" > /dev/null
plisur --dossier "$P/martin" contact verifier bureau "$(plisur --dossier "$P/martin" contact numero bureau | tr -cd 0-9)" > /dev/null
plisur --dossier "$P/bureau" contact verifier martin "$(plisur --dossier "$P/bureau" contact numero martin | tr -cd 0-9)" > /dev/null
E=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
plisur --dossier "$P/martin" serveur choisir 127.0.0.1 22 martin "$E" > /dev/null
plisur --dossier "$P/bureau" serveur choisir 127.0.0.1 22 bureau "$E" > /dev/null
head -c 17000000 /dev/urandom > "$T/client.bin"
remis_b() { find "$C/martin/sortie/bureau" -maxdepth 1 -name '*.manifeste.age' | wc -l; }
reseau delay 2ms rate 20mbit
plisur --dossier "$P/martin" envoyer bureau "$T/client.bin" --vers-serveur bureau > "$T/client1.out" 2>&1 & p=$!
i=0
while [ "$(remis_b)" -lt 1 ] && [ "$i" -lt 300 ]; do sleep 0.2; i=$((i + 1)); done
reseau loss 100%
debut=$(date +%s); wait $p; r1=$?; abandon=$(($(date +%s) - debut))
reseau delay 20ms 5ms distribution normal loss 1% duplicate 1% reorder 5% 50%
ID=$(plisur --dossier "$P/martin" envois | cut -d' ' -f1)
plisur --dossier "$P/martin" reprendre "$ID" --vers-serveur bureau > "$T/client2.out" 2>&1; r2=$?
reseau delay 1ms
deja=$(sed -n 's/.*cette fois, \([0-9]*\) déjà parti(s), sur 3 ; manifeste signé.*/\1/p' "$T/client2.out")
en plisur-facteur "$F" tournee > /dev/null 2>&1
plisur --dossier "$P/bureau" recevoir --vers "$T/arrivee" > "$T/client3.out" 2>&1; r3=$?
[ "$r1" != 0 ] && [ "$abandon" -le 90 ] && [ "$r2" = 0 ] && [ -n "$deja" ] && [ "$deja" -ge 1 ] && [ "$r3" = 0 ] \
    && cmp -s "$T/client.bin" "$T/arrivee/client.bin"
r=$?
verif client_perte_de_signal_puis_reprise $r "abandon $abandon s après la perte, reprise sur ligne dégradée (20 ms ± 5, 1 % de pertes) : ${deja:-?} morceau(x) sur 3 déjà partis, fichier identique"
if [ "$r" != 0 ]; then
    for f in client1 client2 client3; do sed "s/^/  $f : /" "$T/$f.out"; done
    tail -n 15 "$T/sshd.log" | sed 's/^/  sshd : /'
fi
