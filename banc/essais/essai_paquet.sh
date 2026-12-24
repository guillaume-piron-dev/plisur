#!/bin/sh
# Essai d'un paquet de Plisur sur un système propre, avec accès à ses dépôts pour les dépendances : le .deb sous
# Debian et Ubuntu (apt), le .rpm sous Fedora (dnf) ; lancé par cargo xtask paquets (doc 19 § 6). Monté en lecture
# seule : /p (les paquets), /b (age_essai, pour la clé du destinataire). Chaque vérification écrit « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }
export DEBIAN_FRONTEND=noninteractive
if command -v apt-get > /dev/null 2>&1; then
    FAMILLE=deb
    P=$(ls /p/plisur_*_amd64.deb | head -n 1)
else
    FAMILLE=rpm
    P=$(ls /p/plisur-*.x86_64.rpm | head -n 1)
fi
T=$(mktemp -d)
chmod 0755 "$T"
. /etc/os-release

# 1. Installation avec ses dépendances (openssh-server…), plus systemd pour valider les unités.
if [ "$FAMILLE" = deb ]; then
    apt-get update -qq > /dev/null 2>&1
    apt-get install -y -qq "$P" systemd procps > "$T/apt.out" 2>&1
    r=$?
    v=$(dpkg-query -W -f '${Version}' openssh-server 2> /dev/null)
else
    # Sans -q : dnf n'affiche la sortie des scripts du paquet (le message d'installation) qu'en mode normal, préfixée de >>>.
    # LANG : comme sur un vrai système ; sous la locale C, dnf retire les lettres accentuées de cette sortie.
    LANG=C.UTF-8 dnf install -y "$P" systemd procps-ng openssh-clients util-linux diffutils gawk > "$T/apt.out" 2>&1
    r=$?
    v=$(rpm -q --qf '%{VERSION}' openssh-server 2> /dev/null)
fi
verif installation "$r" "$PRETTY_NAME : $(basename "$P"), openssh-server $v"

# 2. Ce que le paquet a posé.
d=$(stat -c '%a %U' /usr/sbin/plisur-admin /usr/libexec/plisur/plisur-sftp /usr/libexec/plisur/plisur-facteur | sort -u)
[ "$d" = "755 root" ]
verif binaires_a_root $? "$d"
getent group plisur-comptes > /dev/null && getent group plisur-facteur > /dev/null \
    && getent passwd plisur-facteur | grep -q ':/usr/sbin/nologin$'
verif groupes_et_utilisateur_du_facteur $? "plisur-comptes, plisur-facteur, utilisateur sans shell"
k=$(stat -c '%a %U' /etc/plisur/facteur/cle_accuses 2> /dev/null); j=$(stat -c '%a %U' /var/lib/plisur/journal 2> /dev/null)
[ "$k" = "400 plisur-facteur" ] && [ "$j" = "750 plisur-facteur" ]
verif cle_et_journal_prepares $? "clé $k, journal $j"
grep -q 'Plisur installé. Étapes suivantes' "$T/apt.out"
verif message_d_installation $? "$(grep -m1 'Plisur installé' "$T/apt.out" | cut -c1-90)"

# 3. Unités systemd : syntaxe et niveau d'exposition du facteur.
systemd-analyze verify /usr/lib/systemd/system/plisur-facteur.service /usr/lib/systemd/system/plisur-facteur.timer \
    /usr/lib/systemd/system/plisur-verifier.service /usr/lib/systemd/system/plisur-verifier.timer \
    /usr/lib/systemd/system/plisur-sshd-compat.service /usr/lib/systemd/system/plisur-conservation.service \
    /usr/lib/systemd/system/plisur-conservation.timer /usr/lib/systemd/system/plisur-journal-copie.service \
    /usr/lib/systemd/system/plisur-journal-copie.timer > "$T/verify.out" 2>&1
r=$?
verif unites_valides "$r" "$(tr '\n' ' ' < "$T/verify.out" | cut -c1-120)"
exposition() {
    systemd-analyze security --offline=true "/usr/lib/systemd/system/$1" 2>&1 \
        | sed -n 's/.*Overall exposure level for [^:]*: \([0-9.]*\).*/\1/p'
}
e=$(exposition plisur-facteur.service); e2=$(exposition plisur-conservation.service)
[ -n "$e" ] && [ -n "$e2" ] && awk -v e="$e" -v f="$e2" 'BEGIN { exit !(e <= 2.0 && f <= 2.0) }'
verif facteur_peu_expose $? "niveau d'exposition $e (tournée) et $e2 (conservation) sur 10 (2,0 au plus exigé)"

# 4. Une vraie mise en service : comptes, OpenSSH par plisur-admin ssh installer, dépôt, tournée du facteur.
A=/usr/sbin/plisur-admin
for u in dupont cabinet; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
"$A" ssh installer > "$T/installer.out" 2>&1
r=$?
sleep 1
verif ssh_installer "$r" "$(tr '\n' ' ' < "$T/installer.out" | cut -c1-150)"
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
head -c 200000 /dev/urandom > "$T/plan.dwg"
printf 'put %s /envoyer/cabinet/plan.dwg\nbye\n' "$T/plan.dwg" > "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
r=$?
verif depot_sftp "$r" "$(tail -n 1 "$T/depot.out" | cut -c1-90)"
en plisur-facteur /usr/libexec/plisur/plisur-facteur tournee > "$T/tournee.out" 2>&1
grep -q '^BILAN    1 remis' "$T/tournee.out"
verif tournee_du_facteur $? "$(tail -n 1 "$T/tournee.out" | cut -c1-90)"
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee.out")
r=1; [ -n "$ID" ] && /b/age_essai dechiffrer "$T/cabinet_age" "/srv/plisur/comptes/cabinet/entree/$ID.age" | cmp -s - "$T/plan.dwg" && r=0
verif dechiffre_identique "$r" "fichier remis à cabinet, déchiffré à l'identique"

# 4 bis. Intégrité des binaires (EXG-26) : l'autocontrôle compare chaque binaire au manifeste du paquet ; un octet
# changé dans le facteur est vu (critique), puis le binaire d'origine est remis.
"$A" verifier --sans-fermer > "$T/integre.out" 2>&1
F=/usr/libexec/plisur/plisur-facteur
cp -p "$F" "$T/facteur.orig"
o=$(od -An -tu1 -j4096 -N1 "$F" | tr -d ' ')
printf "\\$(printf '%03o' $(( (o + 1) % 256 )))" | dd of="$F" bs=1 seek=4096 conv=notrunc 2> /dev/null
"$A" verifier --sans-fermer > "$T/modifie.out" 2>&1
cp -p "$T/facteur.orig" "$F"
grep -Eq '^OK +integrite +3 binaires conformes' "$T/integre.out" \
    && grep -Eq "^CRITIQUE +integrite +$F modifié" "$T/modifie.out" && ! cmp -s "$F" /dev/null
verif integrite_des_binaires $? "$(grep -m1 -E '^[A-Z]+ +integrite' "$T/integre.out" | cut -c10-80) ; un octet changé : $(grep -m1 -E '^CRITIQUE +integrite' "$T/modifie.out" | cut -c23-90)"

# Environnement de l'essai, pour le tableau des versions essayées (cargo xtask versions, doc 19 § 7).
echo "ENV contexte=paquet;$("$A" environnement | tr '\n' ';')"

# 4 bis. Mise à jour d'OpenSSH (doc 19 § 7) : le déclencheur du paquet relance l'autocontrôle aussitôt.
if [ "$FAMILLE" = deb ]; then
    apt-get install --reinstall -y -qq openssh-server > "$T/maj_ssh.out" 2>&1
else
    LANG=C.UTF-8 dnf reinstall -y openssh-server > "$T/maj_ssh.out" 2>&1
fi
grep -q 'OpenSSH a changé, autocontrôle relancé' "$T/maj_ssh.out" && [ ! -e /etc/plisur/fermeture.txt ]
verif declencheur_mise_a_jour_openssh $? "$(grep -m1 'OpenSSH a changé' "$T/maj_ssh.out" | cut -c1-90)"

# 4 ter. Système trop ancien (doc 19 § 7) : refus clair, rien de changé (noyau plus ancien simulé par PLISUR_NOYAU).
if [ "$FAMILLE" = deb ]; then
    PLISUR_NOYAU=5.10.0 dpkg -i "$P" > "$T/ancien.out" 2>&1
else
    PLISUR_NOYAU=5.10.0 rpm -U --replacepkgs "$P" > "$T/ancien.out" 2>&1
fi
r=$?
[ "$r" != 0 ] && grep -q 'il faut 5.13 au moins' "$T/ancien.out" && [ -x /usr/sbin/plisur-admin ]
verif refus_systeme_trop_ancien $? "$(grep -m1 'refuse' "$T/ancien.out" | cut -c1-90)"

# 5. Réinstallation : rien n'est recréé, la clé des accusés ne change pas.
h1=$(sha256sum /etc/plisur/facteur/cle_accuses | cut -d' ' -f1)
if [ "$FAMILLE" = deb ]; then
    dpkg -i "$P" > "$T/reinst.out" 2>&1
else
    rpm -U --replacepkgs "$P" > "$T/reinst.out" 2>&1
fi
r=$?
h2=$(sha256sum /etc/plisur/facteur/cle_accuses | cut -d' ' -f1)
[ "$r" = 0 ] && [ "$h1" = "$h2" ] && id dupont > /dev/null 2>&1 && grep -q 'rien à migrer' "$T/reinst.out"
verif reinstallation_sans_effet "$?" "même clé des accusés, comptes intacts, $(grep -o 'rien à migrer[^:]*' "$T/reinst.out")"

# 6. Retrait puis purge : les programmes partent, aucune donnée n'est effacée.
if [ "$FAMILLE" = deb ]; then
    apt-get remove -y -qq plisur > "$T/remove.out" 2>&1
else
    rpm -e plisur > "$T/remove.out" 2>&1
fi
[ ! -e /usr/sbin/plisur-admin ] && [ -e "/srv/plisur/comptes/cabinet/entree/$ID.age" ] && [ -e /etc/plisur/facteur/cle_accuses ]
verif retrait_sans_perte $? "programmes retirés, fichiers et clés gardés"
# Sous rpm, pas de purge : le message du retrait dit ce qui reste.
if [ "$FAMILLE" = deb ]; then
    dpkg --purge plisur > "$T/purge.out" 2>&1
    NOM=purge_sans_perte
else
    cp "$T/remove.out" "$T/purge.out"
    NOM=message_de_retrait
fi
[ -e "/srv/plisur/comptes/cabinet/entree/$ID.age" ] && [ -e /etc/plisur/facteur/cle_accuses ] && [ -s /var/lib/plisur/journal/journal.txt ] \
    && id plisur-facteur > /dev/null 2>&1 && grep -q 'Plisur retiré' "$T/purge.out"
verif "$NOM" $? "$(grep -m1 'Gardés' "$T/purge.out" | cut -c1-110)"
