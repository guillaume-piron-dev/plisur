#!/bin/sh
# Essai du paquet avec systemd au travail (conteneur dont systemd est le premier processus, lancé par
# banc/paquet_systemd.ps1) : minuteries activées, facteur lancé par son service durci (LoadCredential, sans réseau,
# filtre d'appels système), conservation par le sien (ticket #38), autocontrôle par le sien. Monté : /p (le .deb),
# /b (age_essai), /e (essais).
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
export DEBIAN_FRONTEND=noninteractive
T=$(mktemp -d)
chmod 0755 "$T"
P=$(ls /p/plisur_*_amd64.deb | head -n 1)
apt-get install -y -qq "$P" > "$T/apt.out" 2>&1
r=$?
[ "$r" = 0 ] && [ "$(systemctl is-enabled plisur-facteur.timer)" = enabled ] && [ "$(systemctl is-active plisur-facteur.timer)" = active ]
verif minuterie_du_facteur_active $? "installation $r ; plisur-facteur.timer $(systemctl is-enabled plisur-facteur.timer)/$(systemctl is-active plisur-facteur.timer)"
[ "$(systemctl is-enabled plisur-verifier.timer)" = disabled ]
verif autocontrole_pas_encore_active $? "plisur-verifier.timer $(systemctl is-enabled plisur-verifier.timer) avant ssh installer"
[ "$(systemctl is-enabled plisur-conservation.timer)" = enabled ] && [ "$(systemctl is-active plisur-conservation.timer)" = active ]
verif minuterie_de_conservation_active $? "plisur-conservation.timer $(systemctl is-enabled plisur-conservation.timer)/$(systemctl is-active plisur-conservation.timer)"

A=/usr/sbin/plisur-admin
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
systemctl start ssh
"$A" ssh installer > "$T/installer.out" 2>&1
r=$?
sleep 2
[ "$r" = 0 ] && grep -q 'systemctl reload ssh' "$T/installer.out" && [ "$(systemctl is-enabled plisur-verifier.timer)" = enabled ]
verif ssh_installer_active_l_autocontrole $? "$(grep -o 'autocontrôle horaire activé[^)]*)' "$T/installer.out") ; $(grep -o 'OpenSSH rechargé ([^)]*)' "$T/installer.out")"

O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
head -c 200000 /dev/urandom > "$T/plan.dwg"
printf 'put %s /envoyer/cabinet/plan.dwg\nbye\n' "$T/plan.dwg" > "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
verif depot_sftp $? "$(tail -n 1 "$T/depot.out" | cut -c1-60)"

systemctl start plisur-facteur.service
r=$?
journalctl -u plisur-facteur.service --no-pager -o cat > "$T/facteur.log" 2>&1
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/facteur.log" | head -n 1)
[ "$r" = 0 ] && [ -n "$ID" ] && /b/age_essai dechiffrer "$T/cabinet_age" "/srv/plisur/comptes/cabinet/entree/$ID.age" | cmp -s - "$T/plan.dwg"
verif facteur_par_son_service_durci $? "systemctl start $r ; $(grep '^BILAN' "$T/facteur.log" | tail -n 1 | cut -c1-80) ; $(grep -c '^AVIS' "$T/facteur.log") avis (clé lue dans /etc si systemd ne peut pas monter ses identifiants)"
systemctl show plisur-facteur.service -p ExecMainStatus -p Result > "$T/etat.out"
grep -q '^Result=success' "$T/etat.out"
verif facteur_sans_violation $? "$(tr '\n' ' ' < "$T/etat.out")"

# La conservation par son service durci (ticket #38) : un chiffré oublié depuis 40 jours chez cabinet est effacé, la
# remise du jour est gardée.
OUBLIE=$(printf '%032d' 0 | tr 0 9)
echo "chiffré oublié" > "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age"
touch -d '40 days ago' "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age"
systemctl start plisur-conservation.service
r=$?
journalctl -u plisur-conservation.service --no-pager -o cat > "$T/conservation.log" 2>&1
systemctl show plisur-conservation.service -p Result > "$T/etat_c.out"
[ "$r" = 0 ] && grep -q '^Result=success' "$T/etat_c.out" && grep -q "^EFFACE   $OUBLIE chez cabinet" "$T/conservation.log" \
    && [ ! -e "/srv/plisur/comptes/cabinet/entree/$OUBLIE.age" ] && [ -e "/srv/plisur/comptes/cabinet/entree/$ID.age" ]
verif conservation_par_son_service_durci $? "systemctl start $r ; $(grep '^BILAN' "$T/conservation.log" | tail -n 1 | cut -c1-70)"

systemctl start plisur-verifier.service
r=$?
journalctl -u plisur-verifier.service --no-pager -o cat > "$T/verifier.log" 2>&1
! grep -q '^CRITIQUE' "$T/verifier.log" && [ "$r" = 0 ]
verif autocontrole_par_son_service $? "systemctl start $r ; $(grep -c '^OK' "$T/verifier.log") contrôles OK, $(grep -c '^AVERT' "$T/verifier.log") avertissements, $(grep -c '^CRITIQUE' "$T/verifier.log") critiques"
grep -E '^(AVERT|CRITIQUE)' "$T/verifier.log" | cut -c1-150 | sed 's/^/  /'
