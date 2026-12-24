#!/bin/sh
# Essai de la dérogation D9 (ticket #44, doc 11) dans l'image du banc, sans réseau. Un client « classique » (échange
# de clés curve25519-sha256 seulement, comme l'OpenSSH 9.5 livré avec Windows) est refusé sur le port principal. Sur le
# port de la dérogation, il voit la bannière d'avertissement, il est refusé tant que son compte n'est pas autorisé,
# accepté ensuite, et son dépôt est marqué « transport classique » au journal, dans l'accusé et dans le manifeste. La
# fermeture vaut aussi pour cette instance ; retirer l'autorisation ou la dérogation referme l'accès. Chaque tentative
# part d'une adresse de boucle locale différente (127.0.0.x) : les pénalités par adresse d'OpenSSH ne s'en mêlent pas.
# Prérequis, montés en lecture seule dans /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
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
printf 'bonjour\n' > "$T/f.txt"
n=1
# depot <nom> <port> : dépôt de dupont par un client classique, depuis une nouvelle adresse 127.0.0.<n>.
depot() {
    n=$((n + 1))
    printf 'put %s /envoyer/cabinet/%s.txt\nbye\n' "$T/f.txt" "$1" > "$T/lot_$1"
    sftp -v -b "$T/lot_$1" -P "$2" -i "$T/dupont" -o IdentitiesOnly=yes -o BatchMode=yes -o ConnectTimeout=5 \
        -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o KexAlgorithms=curve25519-sha256 \
        -o BindAddress="127.0.0.$n" dupont@127.0.0.1 > "$T/$1.out" 2> "$T/$1.log"
}

# 1. Port principal : post-quantique obligatoire.
depot principal 22
r=$?
[ "$r" != 0 ] && grep -q 'no matching key exchange' "$T/principal.log"
verif classique_refuse_port_principal $? "$(grep -o 'no matching key exchange[^.]*' "$T/principal.log" | head -n 1 | cut -c1-90)"

# 2. La dérogation déclarée : configuration écrite et validée, groupe créé ; sans systemd, l'instance se lance à la main.
"$A" derogation activer --port 2222 > "$T/activer.out" 2>&1
r=$?
[ "$r" = 0 ] && [ -f /etc/ssh/sshd_config_plisur_compat ] && getent group plisur-compat > /dev/null \
    && grep -q '^AVERT' "$T/activer.out" && grep -q '^INFO     sans systemd' "$T/activer.out"
verif derogation_activee $? "code $r ; $(grep -c '^OK' "$T/activer.out") étape(s)"
/usr/sbin/sshd -f /etc/ssh/sshd_config_plisur_compat -E "$T/compat.log"
sleep 1

# 3. Compte non autorisé : refusé, mais la bannière s'affiche avant (c'est elle que voit celui qui n'a rien lu).
depot non_autorise 2222
r=$?
[ "$r" != 0 ] && grep -q "none of user's groups are listed in AllowGroups" "$T/compat.log"
verif compte_non_autorise_refuse $? "$(grep -o "User dupont from [0-9.]* not allowed[^)]*" "$T/compat.log" | head -n 1 | cut -c1-90)"
grep -q 'ATTENTION : connexion Plisur SANS protection post-quantique' "$T/non_autorise.log" \
    && grep -q 'WARNING: Plisur connection WITHOUT post-quantum protection' "$T/non_autorise.log"
verif banniere_affichee $? "$(grep -m1 'ATTENTION' "$T/non_autorise.log" | cut -c1-90)"

# 4. Compte autorisé : dépôt par l'échange de clés classique.
"$A" compte compat dupont oui > "$T/compat_oui.out" 2>&1
depot autorise 2222
r=$?
[ "$r" = 0 ] && grep -q 'kex: algorithm: curve25519-sha256' "$T/autorise.log" && grep -q '^AVERT' "$T/compat_oui.out"
verif compte_autorise_depose_en_classique $? "$(grep -o 'kex: algorithm: [^ ]*' "$T/autorise.log" | head -n 1)"

# 5. Le dépôt est marqué partout : journal, accusé du déposant, manifeste du destinataire.
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out")
r=1
if [ -n "$ID" ] && tail -n 1 "$J" | grep -q " remise-classique $ID " \
    && grep -qx 'transport: classique' "$C/dupont/accuses/$ID.accuse" \
    && /b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$ID.manifeste.age" | grep -qx 'transport: classique' \
    && "$A" journal verifier > /dev/null 2>&1; then
    r=0
fi
verif depot_marque_classique "$r" "journal, accusé signé et manifeste chiffré marqués ; journal intact"

# 6. verifier le dit, et contrôle l'instance de la dérogation.
"$A" verifier --sans-fermer > "$T/verifier1.out" 2>&1
grep -Eq '^AVERT +derogation +dérogation D9 active : port 2222, 1 compte' "$T/verifier1.out" \
    && grep -Eq '^OK +derogation +instance de la dérogation réglée' "$T/verifier1.out" && ! grep -q '^CRITIQUE' "$T/verifier1.out"
verif verifier_signale_derogation $? "$(grep -E '^AVERT +derogation' "$T/verifier1.out" | cut -c1-100)"

# 7. Un échec critique ferme aussi la dérogation ; la réouverture la rouvre.
chmod 0777 "$C/cabinet/entree"
"$A" verifier > "$T/fermer.out" 2>&1
sleep 1
depot pendant_fermeture 2222
r1=$?
chmod 2770 "$C/cabinet/entree"
"$A" rouvrir > "$T/rouvrir.out" 2>&1
r2=$?
sleep 1
depot apres_reouverture 2222
r3=$?
[ "$r1" != 0 ] && grep -q 'RefuseConnection' "$T/compat.log" && [ "$r2" = 0 ] && [ "$r3" = 0 ]
verif fermeture_vaut_pour_la_derogation $? "fermé : refusé ($r1) ; rouvert : déposé ($r3)"

# 8. Autorisation retirée : refusé de nouveau.
"$A" compte compat dupont non > /dev/null 2>&1
depot retire 2222
r=$?
[ "$r" != 0 ] && [ "$(grep -c "none of user's groups are listed in AllowGroups" "$T/compat.log")" -ge 2 ]
verif autorisation_retiree $? "dupont hors de plisur-compat, connexion refusée"

# 9. Dérogation retirée : l'instance s'arrête, la déclaration est gardée, verifier revient à « inactive ».
"$A" derogation desactiver > "$T/desactiver.out" 2>&1
r=$?
sleep 1
depot apres_desactivation 2222
r2=$?
"$A" verifier --sans-fermer > "$T/verifier2.out" 2>&1
[ "$r" = 0 ] && [ "$r2" != 0 ] && [ ! -e /etc/plisur/derogation.txt ] && ls /etc/plisur/derogation.levee_*.txt > /dev/null 2>&1 \
    && grep -Eq '^OK +derogation +dérogation D9 inactive' "$T/verifier2.out" && ! grep -q '^CRITIQUE' "$T/verifier2.out"
verif derogation_desactivee $? "$(grep -o 'Connection refused' "$T/apres_desactivation.log" | head -n 1) ; $(grep -E '^OK +derogation' "$T/verifier2.out" | cut -c1-70)"