#!/bin/sh
# Essai de plisur-admin (lot 1.7) dans l'image du banc, en root, sans réseau : vrais useradd, configuration d'OpenSSH
# générée puis vérifiée par sshd 10 (-t et -T), dépôt SFTP réel par un compte créé avec plisur-admin, déchiffré avec la
# clé du destinataire, puis l'autocontrôle (verifier) et la fermeture par RefuseConnection. Prérequis, montés en
# lecture seule dans /b : plisur-admin, plisur-sftp et l'exemple age_essai. Chaque vérification écrit
# « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
non() { if [ "$1" = 0 ]; then echo 1; else echo 0; fi; } # code de retour inversé : « devait échouer »

A=/usr/local/sbin/plisur-admin
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
T=$(mktemp -d)
ssh-keygen -q -t ed25519 -N '' -C 'poste de dupont' -f "$T/dupont"
ssh-keygen -q -t ed25519 -N '' -f "$T/cabinet"
ssh-keygen -q -t rsa -b 3072 -N '' -f "$T/rsa"
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"

# 1. Création des comptes.
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --plisur --destinataires "$T/cabinet_age.pub"
verif creer_receveur $? "compte qui reçoit, clé age1pq vérifiée"
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" --taille-max 1048576
verif creer_deposant $? "compte déposant"
getent passwd dupont | grep -q ':/nonexistent:/usr/libexec/plisur/plisur-sftp$'
verif shell_plisur_sftp $? "$(getent passwd dupont | cut -d: -f6-7)"
[ "$(getent shadow dupont | cut -d: -f2)" = '*' ]
verif mot_de_passe_etoile $? "constat C5 : « * », pas « ! »"
[ "$(stat -c '%a %U %G' /srv/plisur/comptes/dupont)" = '710 dupont plisur-facteur' ] \
    && [ "$(stat -c '%a %U %G' /srv/plisur/comptes/dupont/sortie)" = '2770 dupont plisur-facteur' ]
verif espace_et_boites $? "$(stat -c '%a %U %G' /srv/plisur/comptes/dupont) ; sortie $(stat -c '%a' /srv/plisur/comptes/dupont/sortie)"
[ "$(stat -c '%a %U %G' /etc/plisur/cles/dupont)" = '644 root root' ]
verif cle_ssh_root $? "$(stat -c '%a %U %G' /etc/plisur/cles/dupont)"
[ -f /etc/plisur/cles/dupont ] && ! grep -q 'poste de dupont' /etc/plisur/cles/dupont
verif commentaire_non_recopie $? "$(cut -d' ' -f3 /etc/plisur/cles/dupont 2> /dev/null)"

# 2. Refus.
avant=$(sha256sum /etc/plisur/comptes/dupont.txt 2> /dev/null)
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" --taille-max 5 2> /dev/null
r=$?; [ -n "$avant" ] && [ "$r" != 0 ] && [ "$(sha256sum /etc/plisur/comptes/dupont.txt)" = "$avant" ]
verif refus_doublon $? "un compte existant n'est jamais écrasé"
"$A" compte creer martin --cle-ssh "$T/rsa.pub" 2> /dev/null
r=$?; id martin > /dev/null 2>&1; i=$?; [ "$r" != 0 ] && [ "$i" != 0 ]
verif refus_rsa $? "clé RSA refusée, aucun utilisateur créé"
setpriv --reuid=65534 --regid=65534 --clear-groups "$A" relation ajouter dupont cabinet 2> /dev/null
verif refus_hors_root "$(non $?)" "écriture refusée à un utilisateur ordinaire"

# 3. Relations « qui peut écrire à qui ».
"$A" relation ajouter dupont cabinet
verif relation_ajoutee $? "dupont -> cabinet"
"$A" relation ajouter cabinet dupont 2> /dev/null
verif refus_vers_deposant "$(non $?)" "dupont ne reçoit pas"
"$A" relation lister dupont | grep -qx 'dupont -> cabinet'
verif relation_listee $? "$("$A" relation lister dupont | tr '\n' ' ')"

# 4. Configuration d'OpenSSH générée, vérifiée par sshd lui-même.
"$A" ssh generer > /etc/ssh/sshd_config
verif ssh_generer $? "$(wc -l < /etc/ssh/sshd_config) lignes"
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
sshd -t
verif sshd_t $? "$(sshd -V 2>&1 | head -n 1)"
E=$(sshd -T -C user=dupont,host=poste,addr=127.0.0.1)
echo "$E" | grep -qx 'forcecommand /usr/libexec/plisur/plisur-sftp' \
    && echo "$E" | grep -qx 'authorizedkeysfile /etc/plisur/cles/%u' \
    && echo "$E" | grep -qx 'kexalgorithms mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com' \
    && echo "$E" | grep -qx 'passwordauthentication no' && echo "$E" | grep -qx 'permittty no'
verif sshd_T_compte $? "ForceCommand, AuthorizedKeysFile, échanges post-quantiques, ni mot de passe ni TTY"
echo martin > /etc/plisur/revoques.txt
"$A" ssh generer > "$T/revoque.conf" && sshd -t -f "$T/revoque.conf" \
    && sshd -T -f "$T/revoque.conf" -C user=martin,host=poste,addr=127.0.0.1 | grep -qix 'refuseconnection yes'
verif revoque_refuseconnection $? "revoques.txt -> Match User + RefuseConnection (D10)"
rm -f /etc/plisur/revoques.txt

# 5. Dépôt réel par le compte que plisur-admin vient de créer, puis déchiffrement par le destinataire.
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
printf 'Facture 2026-12 du cabinet\n' > "$T/facture.txt"
printf 'ls -1 /envoyer\nput %s /envoyer/cabinet/facture.txt\nbye\n' "$T/facture.txt" > "$T/lot"
O="-i $T/dupont -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no"
# shellcheck disable=SC2086
sftp -vv -b "$T/lot" $O dupont@127.0.0.1 > "$T/sftp.out" 2> "$T/sftp.log"
r=$?
verif depot_sftp "$r" "$(grep -o 'kex: algorithm: [^ ]*' "$T/sftp.log" | head -n 1)"
CHIFFRE=$(find /srv/plisur/comptes/dupont/sortie/cabinet -name '*.age' ! -name '*.manifeste.age' 2> /dev/null | head -n 1)
r=1; [ -n "$CHIFFRE" ] && /b/age_essai dechiffrer "$T/cabinet_age" "$CHIFFRE" | cmp -s - "$T/facture.txt" && r=0
verif dechiffrement_identique "$r" "le destinataire retrouve le fichier octet pour octet"
ssh $O -o LogLevel=ERROR dupont@127.0.0.1 id > "$T/shell.out" 2>&1
verif pas_de_commande "$(non $?)" "$(head -c 80 "$T/shell.out" | tr '\n' ' ')"

# 6. Autocontrôle (doc 10 § 4) : conforme, puis un mot de passe réactivé ferme le service (RefuseConnection), qui ne
#    rouvre qu'une fois la cause corrigée ; une dérive de la configuration est vue, puis réinstallée.
printf 'put %s /envoyer/cabinet/facture2.txt\nbye\n' "$T/facture.txt" > "$T/lot2"
"$A" verifier > "$T/verif1.out"; r=$?
[ "$r" -le 1 ] && ! grep -q '^CRITIQUE' "$T/verif1.out"
verif verifier_conforme $? "code $r ; $(grep -c '^OK' "$T/verif1.out") OK, $(grep -c '^AVERT' "$T/verif1.out") avertissement(s)"
grep -Eq '^OK +temoin +dépôt témoin : seul du chiffré' "$T/verif1.out" && [ -z "$(find /srv/plisur -maxdepth 1 -name '.temoin-*')" ]
verif temoin_sans_clair $? "$(grep -E '^[A-Z]+ +temoin' "$T/verif1.out" | cut -c1-110)"
sed 's/^/  (bulletin) /' "$T/verif1.out"
# Messagerie locale d'essai : chaque courriel est ajouté à /var/mail/plisur_essai.
printf '#!/bin/sh\ncat >> /var/mail/plisur_essai\necho -- >> /var/mail/plisur_essai\n' > /usr/sbin/sendmail
chmod 0755 /usr/sbin/sendmail
usermod -p '$6$banc$UnMotDePasseDEssai' dupont
"$A" verifier --alerter > "$T/verif2.out"; r=$?
[ "$r" = 2 ] && grep -q 'dupont : mot de passe réactivé' "$T/verif2.out"
verif verifier_mdp_reactive $? "code $r"
[ "$(grep -c '^--$' /var/mail/plisur_essai 2> /dev/null)" = 1 ] && grep -q '^To: root$' /var/mail/plisur_essai \
    && grep -q 'dupont : mot de passe réactivé' /var/mail/plisur_essai && grep -q 'plisur-admin rouvrir' /var/mail/plisur_essai \
    && grep -q '^ALERTE' "$T/verif2.out"
verif alerte_courriel_a_root $? "$(grep '^ALERTE' "$T/verif2.out" | cut -c1-100)"
"$A" verifier --alerter --sans-fermer > "$T/verif2b.out"
[ "$(grep -c '^--$' /var/mail/plisur_essai)" = 1 ] && ! grep -q '^ALERTE' "$T/verif2b.out"
verif alerte_pas_repetee $? "même situation, une heure plus tard : rien de plus"
[ -f /etc/plisur/fermeture.txt ] && grep -q 'FERMÉ par plisur-admin' /etc/ssh/sshd_config \
    && sshd -T -C user=cabinet,host=poste,addr=127.0.0.1 | grep -qx 'refuseconnection yes' \
    && ls /etc/plisur/sshd_config.au_* > /dev/null 2>&1
verif fermeture_refuseconnection $? "fermeture.txt, RefuseConnection pour le groupe, configuration trouvée gardée"
sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot2" $O dupont@127.0.0.1 > "$T/ferme.out" 2>&1
verif depot_refuse_si_ferme "$(non $?)" "$(tail -n 1 "$T/ferme.out" | head -c 90)"
"$A" rouvrir > "$T/rouvrir1.out" 2>&1
verif rouvrir_refuse_si_critique "$(non $?)" "le mot de passe est toujours là"
usermod -p '*' dupont
"$A" rouvrir > "$T/rouvrir2.out" 2>&1
verif rouvrir $? "$(tail -n 1 "$T/rouvrir2.out")"
sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot2" $O dupont@127.0.0.1 > "$T/rouvert.out" 2>&1
verif depot_apres_rouvrir $? "dépôt accepté de nouveau"
# Révocation d'un compte (relecture par IA du 23/12, F5) : refusé dès la connexion suivante, rien d'effacé ;
# rétabli ensuite.
printf 'put %s /envoyer/cabinet/facture3.txt\nbye\n' "$T/facture.txt" > "$T/lot3"
"$A" compte revoquer dupont > "$T/revoquer.out" 2>&1 && grep -qx dupont /etc/plisur/revoques.txt \
    && sshd -T -C user=dupont,host=poste,addr=127.0.0.1 | grep -qix 'refuseconnection yes' && [ -d /srv/plisur/comptes/dupont ]
r=$?
sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot3" $O dupont@127.0.0.1 > "$T/revoque.out" 2>&1
s=$?
[ "$r" = 0 ] && [ "$s" != 0 ]
verif compte_revoque_refuse $? "$(head -n 1 "$T/revoquer.out" | cut -c1-90)"
"$A" compte retablir dupont > "$T/retablir.out" 2>&1 && ! grep -qx dupont /etc/plisur/revoques.txt
r=$?
sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot3" $O dupont@127.0.0.1 > "$T/retabli.out" 2>&1
s=$?
[ "$r" = 0 ] && [ "$s" = 0 ]
verif compte_retabli $? "$(head -n 1 "$T/retablir.out" | cut -c1-90)"
# Poste perdu : les clés d'un compte se changent sans éditeur. L'ancienne clé SSH ne se connecte plus, la nouvelle
# dépose ; le dépôt suivant s'ouvre avec la nouvelle clé de réception, pas avec l'ancienne.
ssh-keygen -q -t ed25519 -N '' -f "$T/dupont_neuf"
/b/age_essai cle "$T/cabinet_neuf_age" "$T/cabinet_neuf_age.pub"
printf 'put %s /envoyer/cabinet/facture4.txt\nbye\n' "$T/facture.txt" > "$T/lot4"
N="-i $T/dupont_neuf -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no"
"$A" compte destinataires cabinet "$T/cabinet_neuf_age.pub" > "$T/dest.out" 2>&1; d=$?
"$A" compte cle-ssh dupont "$T/dupont_neuf.pub" > "$T/cle.out" 2>&1; r=$?
touch "$T/avant_neuf"; sleep 1
# shellcheck disable=SC2086
sftp -b "$T/lot4" $O dupont@127.0.0.1 > "$T/ancienne.out" 2>&1; s=$?
# shellcheck disable=SC2086
sftp -b "$T/lot4" $N dupont@127.0.0.1 > "$T/neuve.out" 2>&1; n=$?
[ "$r" = 0 ] && [ "$s" != 0 ] && [ "$n" = 0 ]
verif cle_ssh_remplacee $? "ancienne refusée, nouvelle acceptée ; $(head -n 1 "$T/cle.out" | cut -c1-80)"
CHIFFRE=$(find /srv/plisur/comptes/dupont/sortie/cabinet -name '*.age' ! -name '*.manifeste.age' -newer "$T/avant_neuf" | head -n 1)
[ "$d" = 0 ] && [ -n "$CHIFFRE" ] && /b/age_essai dechiffrer "$T/cabinet_neuf_age" "$CHIFFRE" | cmp -s - "$T/facture.txt" \
    && ! /b/age_essai dechiffrer "$T/cabinet_age" "$CHIFFRE" > /dev/null 2>&1
verif cles_reception_remplacees $? "le dépôt suivant ne s'ouvre qu'avec la nouvelle clé"
"$A" compte cle-ssh dupont "$T/dupont.pub" > /dev/null
"$A" compte destinataires cabinet "$T/cabinet_age.pub" > /dev/null
sed -i 's/^PasswordAuthentication no$/PasswordAuthentication yes/' /etc/ssh/sshd_config && kill -HUP "$(cat /run/sshd.pid)"
sleep 1
"$A" verifier --sans-fermer > "$T/verif3.out"; r=$?
[ "$r" = 2 ] && grep -q 'passwordauthentication yes (attendu : no)' "$T/verif3.out" && [ ! -f /etc/plisur/fermeture.txt ]
verif derive_configuration "$?" "vue par sshd -T, sans fermer (--sans-fermer)"
# Constat C14 : un administrateur au mot de passe verrouillé (« ! », comme le crée cloud-init) serait enfermé dehors
# par UsePAM no : l'installation est refusée et rien ne change.
groupadd -f admins_c14
useradd -M -g admins_c14 -s /bin/bash admin_c14 2> /dev/null
usermod -p '!' admin_c14
cp /etc/ssh/sshd_config "$T/avant_c14.conf"
"$A" ssh installer --groupe-admin admins_c14 > "$T/c14.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q 'aucun membre du groupe admins_c14 ne pourrait se reconnecter' "$T/c14.out" \
    && grep -q "usermod -p '\*'" "$T/c14.out" && cmp -s /etc/ssh/sshd_config "$T/avant_c14.conf"
verif administrateur_verrouille_refuse $? "$(grep -o 'aucun membre[^(]*' "$T/c14.out" | head -n 1)"
"$A" ssh installer > "$T/installer.out" 2>&1
verif ssh_installer $? "$(head -n 1 "$T/installer.out")"
grep -q 'enfermement essayé : Landlock et seccomp appliqués' "$T/installer.out"
verif installer_essaie_enfermement $? "essai réel de Landlock et seccomp avant de brancher OpenSSH (doc 19 § 1)"
sleep 1
"$A" verifier > "$T/verif4.out"; r=$?
[ "$r" -le 1 ] && ! grep -q '^CRITIQUE' "$T/verif4.out"
verif verifier_final $? "code $r"

# Import d'annuaire : un fichier comme celui d'Export-Csv (guillemets partout, « ; »). Une ligne refusée et rien
# n'est créé ; --essai n'écrit rien ; relancé avec une ligne de plus, les comptes existants restent tels quels.
for u in leroy morel petit; do ssh-keygen -q -t ed25519 -N '' -C "$u;poste" -f "$T/an_$u"; done
/b/age_essai cle "$T/morel_age" "$T/morel_age.pub"
ligne() { printf '"%s";"%s";"%s";"%s"\n' "$1" "$(cat "$T/an_$1.pub")" "$2" "$3"; }
{
    printf '"nom";"cle_ssh";"reception";"destinataires"\n'
    ligne leroy non ""
    ligne morel oui "$(grep -v '^#' "$T/morel_age.pub" | tr '\n' ' ')"
} > "$T/annuaire.csv"
{ head -n 2 "$T/annuaire.csv"; printf '"petit";"%s";"non";""\n' "$(cat "$T/rsa.pub")"; } > "$T/annuaire_mauvais.csv"
"$A" compte importer "$T/annuaire_mauvais.csv" > "$T/import1.out" 2>&1
r=$?
[ "$r" != 0 ] && ! id leroy > /dev/null 2>&1 && grep -q '^ERREUR   ligne 3 (petit)' "$T/import1.out" \
    && grep -q "rien n'a été créé" "$T/import1.out"
verif import_annuaire_tout_ou_rien $? "code $r ; $(grep -m 1 'ligne 3' "$T/import1.out" | cut -c1-90)"
"$A" compte importer "$T/annuaire.csv" --essai > "$T/import2.out" 2>&1
r1=$?
"$A" compte importer "$T/annuaire.csv" > "$T/import3.out" 2>&1
r2=$?
[ "$r1" = 0 ] && [ "$(grep -c '^ESSAI' "$T/import2.out")" = 2 ] && [ "$r2" = 0 ] \
    && [ "$(grep -c '^OK' "$T/import3.out")" = 2 ] \
    && getent passwd leroy | grep -q ':/usr/libexec/plisur/plisur-sftp$' \
    && [ -s /etc/plisur/destinataires/morel.txt ] && grep -q '^reception = oui' /etc/plisur/comptes/morel.txt
verif import_annuaire_essai_puis_creation $? "essai ($r1) : $(grep -c '^ESSAI' "$T/import2.out") ; import ($r2) : $(grep -c '^OK' "$T/import3.out") compte(s)"
ligne petit non "" >> "$T/annuaire.csv"
avant=$(sha256sum /etc/plisur/cles/leroy /etc/plisur/comptes/morel.txt)
"$A" compte importer "$T/annuaire.csv" > "$T/import4.out" 2>&1
r=$?
"$A" verifier --sans-fermer > "$T/verif5.out" 2>&1
[ "$r" = 0 ] && [ "$(grep -c '^DÉJÀ' "$T/import4.out")" = 2 ] && grep -q '^OK       petit' "$T/import4.out" \
    && [ "$(sha256sum /etc/plisur/cles/leroy /etc/plisur/comptes/morel.txt)" = "$avant" ] \
    && ! grep -q '^CRITIQUE' "$T/verif5.out"
verif import_annuaire_relance $? "code $r ; $(grep -c '^DÉJÀ' "$T/import4.out") laissé(s) tel(s) quel(s), $(grep -c '^OK' "$T/import4.out") créé(s)"

# Environnement de l'essai, pour le tableau des versions essayées (cargo xtask versions, doc 19 § 7).
echo "ENV contexte=banc;$("$A" environnement | tr '\n' ';')"
