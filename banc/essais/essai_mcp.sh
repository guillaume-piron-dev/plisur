#!/bin/sh
# Essai du serveur MCP du client (plisur-mcp, #43, doc 16 § 3) contre un vrai serveur Plisur, dans l'image du banc,
# sans réseau. Un « agent » (lignes JSON-RPC écrites d'avance) demande des envois ; la « personne » répond à la
# question de confirmation (elicitation/create). Vérifié : sans capacité de confirmation, rien ne part ; un non, rien ne
# part ; un contact non vérifié est refusé sans question ; un fichier hors du dossier d'envoi est refusé ; un oui envoie
# la copie confirmée, octet pour octet, même si l'agent modifie le fichier pendant la question ; le destinataire
# reçoit par son propre agent ; chaque appel est au journal ; la sortie standard ne porte que du JSON-RPC.
# Prérequis, montés en lecture seule dans /b : plisur, plisur-mcp, plisur-admin, plisur-sftp et plisur-facteur.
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
install -m 0755 /b/plisur /usr/local/bin/plisur
install -m 0755 /b/plisur-mcp /usr/local/bin/plisur-mcp
T=$(mktemp -d)
D="$T/poste_dupont"
K="$T/poste_cabinet"
deposes() { find "$C/dupont/sortie/cabinet" -maxdepth 1 -name '*.manifeste.age' 2> /dev/null | wc -l; }
attente() { find "$D/mcp_attente" -type f 2> /dev/null | wc -l; }

# 1. Comme essai_client_plisur.sh : identités, comptes, cartes, numéros comparés ; un contact « intrus » jamais vérifié.
plisur --dossier "$D" identite creer --nom dupont > /dev/null
plisur --dossier "$K" identite creer --nom cabinet > /dev/null
plisur --dossier "$T/poste_intrus" identite creer --nom intrus > /dev/null
plisur --dossier "$D" identite cle-ssh > "$T/dupont_ssh.pub"
plisur --dossier "$K" identite cle-ssh > "$T/cabinet_ssh.pub"
plisur --dossier "$K" identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet_ssh.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
r1=$?
"$A" compte creer dupont --cle-ssh "$T/dupont_ssh.pub" --plisur > /dev/null
r2=$?
"$A" relation ajouter dupont cabinet > /dev/null && "$A" facteur preparer > /dev/null
r3=$?
plisur --dossier "$D" identite carte > "$T/dupont.carte"
plisur --dossier "$K" identite carte > "$T/cabinet.carte"
plisur --dossier "$T/poste_intrus" identite carte > "$T/intrus.carte"
plisur --dossier "$D" contact ajouter "$T/cabinet.carte" > /dev/null
plisur --dossier "$D" contact ajouter "$T/intrus.carte" > /dev/null
plisur --dossier "$K" contact ajouter "$T/dupont.carte" > /dev/null
nd=$(plisur --dossier "$D" contact numero cabinet | tr -cd '0-9')
nk=$(plisur --dossier "$K" contact numero dupont | tr -cd '0-9')
plisur --dossier "$D" contact verifier cabinet "$nd" > /dev/null && plisur --dossier "$K" contact verifier dupont "$nk" > /dev/null
r4=$?
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
EMPREINTE=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
plisur --dossier "$D" serveur choisir 127.0.0.1 22 dupont "$EMPREINTE" > /dev/null
plisur --dossier "$K" serveur choisir 127.0.0.1 22 cabinet "$EMPREINTE" > /dev/null
mkdir -p "$T/envois_dupont" "$T/recus_dupont" "$T/envois_cabinet" "$T/recus_cabinet"
head -c 300000 /dev/urandom > "$T/envois_dupont/facture.pdf"
cp "$T/envois_dupont/facture.pdf" "$T/facture_confirmee.pdf"
echo "ne doit pas partir" > "$T/hors_dossier.txt"
ln -s "$T/hors_dossier.txt" "$T/envois_dupont/lien.txt"
[ "$r1$r2$r3$r4" = 0000 ]
verif comptes_et_contacts $? "cabinet vérifié des deux côtés, intrus ajouté sans vérification"

INIT_AVEC='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{"elicitation":{}},"clientInfo":{"name":"essai","version":"1"}}}'
INIT_SANS='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"essai","version":"1"}}}'
PRET='{"jsonrpc":"2.0","method":"notifications/initialized"}'
OUI='{"jsonrpc":"2.0","id":"plisur-confirmation-1","result":{"action":"accept","content":{"confirmer":true}}}'
NON='{"jsonrpc":"2.0","id":"plisur-confirmation-1","result":{"action":"decline"}}'
envoi() {
    printf '{"jsonrpc":"2.0","id":%s,"method":"tools/call","params":{"name":"envoyer","arguments":{"contact":"%s","fichier":"%s","compte":"cabinet"}}}' \
        "$1" "$2" "$3"
}
mcp_dupont() { plisur-mcp --dossier "$D" --envois "$T/envois_dupont" --recus "$T/recus_dupont"; }

# 2. Dossiers mêlés : refusé au lancement (un fichier reçu pourrait repartir sans personne).
mkdir -p "$T/meme/dedans"
plisur-mcp --dossier "$D" --envois "$T/meme" --recus "$T/meme/dedans" < /dev/null > "$T/meles.out" 2> "$T/meles.err"
r=$?
[ "$r" != 0 ] && grep -q 'deux dossiers séparés' "$T/meles.err" && [ ! -s "$T/meles.out" ]
verif lancement_refuse_dossiers_meles $? "$(head -c 90 "$T/meles.err")"

# 3. Application sans capacité de confirmation : rien ne part, aucune question, aucune copie.
printf '%s\n%s\n%s\n' "$INIT_SANS" "$PRET" "$(envoi 2 cabinet facture.pdf)" | mcp_dupont > "$T/sans.out" 2> "$T/sans.err"
grep -q '"isError":true' "$T/sans.out" && grep -q 'confirmation' "$T/sans.out" && ! grep -q 'elicitation/create' "$T/sans.out" \
    && [ "$(deposes)" = 0 ] && [ "$(attente)" = 0 ]
verif sans_confirmation_rien_ne_part $? "$(deposes) dépôt, $(attente) copie"

# 4. La personne dit non : rien ne part, la copie préparée est retirée.
printf '%s\n%s\n%s\n%s\n' "$INIT_AVEC" "$PRET" "$(envoi 2 cabinet facture.pdf)" "$NON" | mcp_dupont > "$T/non.out" 2> "$T/non.err"
grep -q 'elicitation/create' "$T/non.out" && grep -q 'non confirmé (refusé)' "$T/non.out" && [ "$(deposes)" = 0 ] \
    && [ "$(attente)" = 0 ]
verif non_rien_ne_part $? "$(deposes) dépôt, $(attente) copie"

# 5. Contact jamais vérifié : refusé avant toute question.
printf '%s\n%s\n' "$INIT_AVEC" "$(envoi 2 intrus facture.pdf)" | mcp_dupont > "$T/intrus.out" 2> /dev/null
grep -q '"isError":true' "$T/intrus.out" && grep -q 'pas encore vérifié' "$T/intrus.out" \
    && ! grep -q 'elicitation/create' "$T/intrus.out" && [ "$(deposes)" = 0 ]
verif contact_non_verifie_refuse_sans_question $? "$(grep -o 'contact pas encore vérifié' "$T/intrus.out" | head -n 1)"

# 6. Hors du dossier d'envoi : chemin refusé, lien symbolique refusé.
printf '%s\n%s\n%s\n' "$INIT_AVEC" "$(envoi 2 cabinet ../hors_dossier.txt)" "$(envoi 3 cabinet lien.txt)" | mcp_dupont \
    > "$T/hors.out" 2> /dev/null
[ "$(grep -c '"isError":true' "$T/hors.out")" = 2 ] && grep -q 'sans chemin' "$T/hors.out" \
    && grep -q 'pas un fichier ordinaire' "$T/hors.out" && ! grep -q 'elicitation/create' "$T/hors.out" && [ "$(deposes)" = 0 ]
verif fichier_hors_du_dossier_refuse $? "chemin et lien refusés, $(deposes) dépôt"

# 7. Oui : la copie confirmée part, même si l'agent modifie le fichier pendant la question.
mkfifo "$T/entree"
mcp_dupont < "$T/entree" > "$T/oui.out" 2> "$T/oui.err" &
P=$!
exec 3> "$T/entree"
printf '%s\n%s\n%s\n' "$INIT_AVEC" "$PRET" "$(envoi 2 cabinet facture.pdf)" >&3
i=0
while ! grep -q 'elicitation/create' "$T/oui.out" 2> /dev/null && [ "$i" -lt 100 ]; do
    sleep 0.1
    i=$((i + 1))
done
SHA=$(sha256sum "$T/facture_confirmee.pdf" | cut -d' ' -f1)
q=1; grep 'elicitation/create' "$T/oui.out" | grep -q "$SHA" && grep 'elicitation/create' "$T/oui.out" | grep -q 'cabinet' && q=0
echo "ajouté par l'agent après la question" >> "$T/envois_dupont/facture.pdf"
printf '%s\n' "$OUI" >&3
exec 3>&-
wait "$P"
[ "$q" = 0 ] && grep -q '"isError":false' "$T/oui.out" && grep -q 'chiffré pour lui seul' "$T/oui.out" && [ "$(deposes)" = 2 ] \
    && [ "$(attente)" = 0 ]
verif oui_envoie_la_copie_confirmee $? "question avec le SHA-256 et le compte ; $(deposes) dépôts ; $(attente) copie restante"

# 8. Le facteur remet ; le destinataire reçoit par son propre agent : le fichier confirmé, pas le fichier modifié.
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
printf '%s\n%s\n' "$INIT_SANS" '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"recevoir","arguments":{}}}' \
    | plisur-mcp --dossier "$K" --envois "$T/envois_cabinet" --recus "$T/recus_cabinet" > "$T/recevoir.out" 2> "$T/recevoir.err"
grep -q 'OUVERT' "$T/recevoir.out" && grep -q 'de dupont, signature vérifiée' "$T/recevoir.out" \
    && cmp -s "$T/recus_cabinet/facture.pdf" "$T/facture_confirmee.pdf" \
    && ! cmp -s "$T/recus_cabinet/facture.pdf" "$T/envois_dupont/facture.pdf"
verif destinataire_recoit_la_copie_confirmee $? "$(grep -o 'BILAN[^,]*' "$T/tournee.out" | head -n 1) ; reçu identique au fichier confirmé"

# 9. Journal des actions de l'agent : une ligne par appel, quatre champs, sans saut de ligne venu de l'agent.
n=$(wc -l < "$D/journal_agent.txt")
mal=$(awk -F '\t' 'NF != 4' "$D/journal_agent.txt" | wc -l)
[ "$n" = 6 ] && [ "$mal" = 0 ] && grep -q "$(printf 'envoyer\tcontact=cabinet fichier=facture.pdf compte=cabinet\tOK')$" "$D/journal_agent.txt" \
    && [ "$(grep -c 'REFUS' "$D/journal_agent.txt")" = 5 ]
verif journal_des_actions_de_l_agent $? "$n ligne(s), $mal mal formée(s), $(grep -c 'REFUS' "$D/journal_agent.txt") refus"

# 10. Sur la sortie standard, rien que du JSON-RPC (un message par ligne) : un journal parasite casserait l'agent.
autres=$(cat "$T/sans.out" "$T/non.out" "$T/intrus.out" "$T/hors.out" "$T/oui.out" "$T/recevoir.out" | grep -vcE '^\{.*"jsonrpc":"2\.0".*\}$')
[ "$autres" = 0 ]
verif sortie_standard_rien_que_json_rpc $? "$autres ligne(s) d'autre chose"
