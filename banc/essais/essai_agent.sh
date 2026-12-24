#!/bin/sh
# Essai de plisur-agent (EXG-29) dans l'image du banc, réseau local dégradé par netem : 1 000 dépôts mode A (OpenSSH)
# et 5 envois mode B (client Plisur) pour le compte « erp » ; l'agent les reçoit tout seul vers un dossier pendant
# qu'on coupe : sessions du serveur tuées net, plus aucun paquet pendant quelques secondes, agent tué puis relancé.
# Attendu : aucun doublon, aucune perte, empreintes identiques, serveur vidé. Puis l'antivirus : un fichier refusé va
# en quarantaine, jamais dans le dossier. Prérequis : --cap-add NET_ADMIN ; plisur-admin, plisur-sftp, plisur-facteur,
# plisur et plisur-agent dans /b. Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
install -m 0755 /b/plisur /usr/local/bin/plisur
install -m 0755 /b/plisur-agent /usr/local/bin/plisur-agent
T=$(mktemp -d)
D="$T/poste_dupont"
E="$T/poste_erp"
ERP="$T/erp"
for n in dupont erp; do plisur --dossier "$T/poste_$n" identite creer --nom "$n" > /dev/null; done
plisur --dossier "$D" identite cle-ssh > "$T/dupont_ssh.pub"
plisur --dossier "$E" identite cle-ssh > "$T/erp_ssh.pub"
plisur --dossier "$E" identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > "$T/erp_age.pub"
"$A" compte creer erp --cle-ssh "$T/erp_ssh.pub" --reception --destinataires "$T/erp_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont_ssh.pub" --plisur > /dev/null
"$A" relation ajouter dupont erp > /dev/null
"$A" facteur preparer > /dev/null
plisur --dossier "$D" identite carte > "$T/dupont.carte"
plisur --dossier "$E" identite carte > "$T/erp.carte"
plisur --dossier "$D" contact ajouter "$T/erp.carte" > /dev/null
plisur --dossier "$E" contact ajouter "$T/dupont.carte" > /dev/null
plisur --dossier "$D" contact verifier erp "$(plisur --dossier "$D" contact numero erp | sed '1d;/^Comparez/,$d' | tr -cd 0-9)" > /dev/null
plisur --dossier "$E" contact verifier dupont "$(plisur --dossier "$E" contact numero dupont | sed '1d;/^Comparez/,$d' | tr -cd 0-9)" > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
EMPREINTE=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
plisur --dossier "$D" serveur choisir 127.0.0.1 22 dupont "$EMPREINTE" > /dev/null
plisur --dossier "$E" serveur choisir 127.0.0.1 22 erp "$EMPREINTE" > /dev/null
ip link set lo mtu 1500
reseau() { tc qdisc replace dev lo root netem "$@"; }
reseau delay 1ms
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"

# 1. 1 000 dépôts mode A d'un logiciel qui n'a que sftp, et 5 envois signés du client.
S="$T/source"
mkdir -p "$S"
: > "$T/lot"
i=1
while [ "$i" -le 1000 ]; do
    head -c $((100 + i)) /dev/urandom > "$S/facture_$i.pdf"
    printf 'put %s /envoyer/erp/facture_%s.pdf\n' "$S/facture_$i.pdf" "$i" >> "$T/lot"
    i=$((i + 1))
done
echo bye >> "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$D/cle_ssh" $O dupont@127.0.0.1 > "$T/mode_a.out" 2>&1
ra=$?
rb=0
for j in 1 2 3 4 5; do
    head -c 300000 /dev/urandom > "$S/plan_$j.dwg"
    plisur --dossier "$D" envoyer erp "$S/plan_$j.dwg" --vers-serveur erp > /dev/null 2>&1 || rb=1
done
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
remis=$(sed -n 's/^BILAN    \([0-9]*\) remis, 0 retenus, 0 en erreur.*/\1/p' "$T/tournee.out")
(cd "$S" && sha256sum -- * | sort -k2) > "$T/attendu"
[ "$ra" = 0 ] && [ "$rb" = 0 ] && [ "${remis:-0}" = 1010 ]
verif depots_prets_pour_l_agent $? "1 000 dépôts mode A et 5 envois signés : ${remis:-?} remis par le facteur"

# 2. L'agent reçoit tout seul ; on coupe pendant ce temps.
arrives() { find "$ERP" -maxdepth 1 -type f ! -name '.*' 2> /dev/null | wc -l; }
attendre() { k=0; while [ "$(arrives)" -lt "$1" ] && [ "$k" -lt 600 ]; do sleep 0.2; k=$((k + 1)); done; }
plisur-agent --dossier "$E" --vers "$ERP" --intervalle 1 >> "$T/agent.out" 2>&1 &
agent=$!
attendre 100
pkill -KILL -f /usr/libexec/plisur/plisur-sftp
attendre 300
reseau loss 100%
sleep 4
reseau delay 1ms
attendre 450
kill -KILL "$agent"
wait "$agent" 2> /dev/null
plisur-agent --dossier "$E" --vers "$ERP" --intervalle 1 >> "$T/agent.out" 2>&1 &
agent=$!
attendre 700
pkill -KILL -f /usr/libexec/plisur/plisur-sftp
k=0
while [ "$(arrives)" -lt 1005 ] && [ "$k" -lt 300 ]; do sleep 1; k=$((k + 1)); done
# L'agent confirme en effaçant sur le serveur : on le laisse finir avant de l'arrêter.
k=0
while [ "$(ls -A "$C/erp/entree" | wc -l)" != 0 ] && [ "$k" -lt 300 ]; do sleep 1; k=$((k + 1)); done
sleep 2
kill "$agent" 2> /dev/null
wait "$agent" 2> /dev/null
(cd "$ERP" && sha256sum -- * | sort -k2) > "$T/obtenu"
n=$(arrives)
doublons=$(find "$ERP" -maxdepth 1 -name '* (*)*' | wc -l)
cmp -s "$T/attendu" "$T/obtenu" && [ "$n" = 1005 ] && [ "$doublons" = 0 ]
verif agent_sans_doublon_ni_perte $? "$n fichiers sur 1 005, $doublons doublon, empreintes identiques malgré 2 sessions tuées, 4 s sans réseau et l'agent tué puis relancé"
[ "$n" = 1005 ] || tail -n 20 "$T/agent.out"

# 3. Le serveur est vidé (la réception est confirmée en effaçant), et rien n'attend sur le poste.
entree=$(ls -A "$C/erp/entree" | wc -l)
boite=$(find "$E/recus" -maxdepth 1 -type f | wc -l)
caches=$(find "$ERP" -maxdepth 1 -name '.*' -type f | wc -l)
ouverts=$(grep -c ' OUVERT ' "$E/agent/journal.txt" 2> /dev/null)
confirmes=$(grep -c ' CONFIRMÉ ' "$E/agent/journal.txt" 2> /dev/null)
[ "$entree" = 0 ] && [ "$boite" = 0 ] && [ "$caches" = 0 ] && [ "${ouverts:-0}" -ge 1 ] && [ "${confirmes:-0}" -ge 1 ]
verif reception_confirmee_serveur_vide $? "entree du serveur : $entree, boîte du poste : $boite, temporaires : $caches ; journal : ${ouverts:-0} ouvertures, ${confirmes:-0} confirmations"

# 4. Antivirus : ce qu'il refuse va en quarantaine, jamais dans le dossier ; un antivirus absent bloque tout.
printf 'Facture saine\n' > "$S/saine.txt"
printf 'X5O-ESSAI-VIRUS\n' > "$S/piegee.txt"
printf 'put %s /envoyer/erp/saine.txt\nput %s /envoyer/erp/piegee.txt\nbye\n' "$S/saine.txt" "$S/piegee.txt" > "$T/lot_av"
# shellcheck disable=SC2086
sftp -b "$T/lot_av" -i "$D/cle_ssh" $O dupont@127.0.0.1 > /dev/null 2>&1
en plisur-facteur "$F" tournee > /dev/null 2>&1
printf '#!/bin/sh\n! grep -q X5O-ESSAI-VIRUS "$1"\n' > "$T/av.sh"
chmod 0755 "$T/av.sh"
plisur-agent --dossier "$E" --vers "$T/erp2" --une-fois --antivirus "/nonexistent/antivirus {}" > "$T/av0.out" 2>&1
sans=$(find "$T/erp2" -type f 2> /dev/null | wc -l)
plisur-agent --dossier "$E" --vers "$T/erp2" --une-fois --antivirus "$T/av.sh {}" --quarantaine "$T/q" > "$T/av1.out" 2>&1
r=$?
[ "$sans" = 0 ] && grep -q 'rien ne passe sans contrôle' "$E/agent/journal.txt" && [ "$r" = 0 ] \
    && [ -f "$T/erp2/saine.txt" ] && [ ! -e "$T/erp2/piegee.txt" ] && [ -f "$T/q/piegee.txt" ]
verif antivirus_quarantaine $? "antivirus absent : $sans fichier passé ; puis saine.txt déposée, piegee.txt en quarantaine"
