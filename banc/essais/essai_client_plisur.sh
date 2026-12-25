#!/bin/sh
# Essai du client Plisur contre un vrai serveur Plisur, dans l'image du banc, sans réseau :
# dupont et cabinet créent leur identité sur leur « poste », se vérifient par le numéro de sécurité, l'administrateur
# crée leurs comptes avec les clés SSH nées sur ces postes. Le client (russh, sans l'OpenSSH du système) refuse une
# empreinte d'hôte fausse et un serveur sans échange post-quantique, envoie en mode B par SFTP, reprend après une
# coupure ; le facteur remet ; cabinet reçoit, vérifie et ouvre, sans doublon à la seconde réception. Prérequis, montés
# en lecture seule dans /b : plisur, plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai (un lecteur age
# sans code de Plisur, pour la sortie sans Plisur). Chaque vérification écrit
# « VERIF <nom> OK|ECHEC <détail> ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
non() { if [ "$1" = 0 ]; then echo 1; else echo 0; fi; }
en() { u=$1; shift; setpriv --reuid="$u" --regid="$(id -g "$u")" --init-groups "$@"; }

A=/usr/local/sbin/plisur-admin
F=/usr/libexec/plisur/plisur-facteur
C=/srv/plisur/comptes
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur "$F"
install -m 0755 /b/plisur /usr/local/bin/plisur
T=$(mktemp -d)
D="$T/poste_dupont"
K="$T/poste_cabinet"
I="$T/poste_intrus"
SORTIE="$C/dupont/sortie/cabinet"
deposes() { find "$SORTIE" -maxdepth 1 -name '*.manifeste.age' 2> /dev/null | wc -l; }

# 1. Identités nées sur les postes ; comptes créés avec leurs clés SSH.
plisur --dossier "$D" identite creer --nom dupont > /dev/null
plisur --dossier "$K" identite creer --nom cabinet > /dev/null
plisur --dossier "$I" identite creer --nom intrus > /dev/null
plisur --dossier "$D" identite cle-ssh > "$T/dupont_ssh.pub"
plisur --dossier "$K" identite cle-ssh > "$T/cabinet_ssh.pub"
# Les deux clés de réception de la carte (la sienne et celle de son kit de récupération), pour le mode A.
plisur --dossier "$K" identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet_ssh.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
r1=$?
"$A" compte creer dupont --cle-ssh "$T/dupont_ssh.pub" --plisur > /dev/null
r2=$?
"$A" relation ajouter dupont cabinet > /dev/null
r3=$?
"$A" facteur preparer > /dev/null
r4=$?
m=$(stat -c '%a' "$D/cle_ssh")
[ "$r1$r2$r3$r4" = 0000 ] && grep -q '^ssh-ed25519 AAAA.* plisur dupont$' "$T/dupont_ssh.pub" && [ "$m" = 600 ]
verif comptes_avec_cles_nees_sur_le_poste $? "clé SSH du client en $m, comptes et relation créés"

# Kit de récupération : écrit une fois à la création, il appartient à son identité et à elle seule.
plisur --dossier "$K" kit verifier "$K/kit_de_recuperation.txt" > "$T/kit.out" 2>&1
r1=$?
plisur --dossier "$K" kit verifier "$D/kit_de_recuperation.txt" > "$T/kit_faux.out" 2>&1
r2=$?
mk=$(stat -c '%a' "$K/kit_de_recuperation.txt")
cle_kit=$(sed -n 's/^age: //p' "$K/kit_de_recuperation.txt")
[ "$r1" = 0 ] && [ "$r2" != 0 ] && grep -q "n'appartient pas à cette identité" "$T/kit_faux.out" && [ "$mk" = 600 ] \
    && ! grep -qF "$cle_kit" "$K/identite.txt" && [ "$(wc -l < "$T/cabinet_age.pub")" = 2 ]
verif kit_de_recuperation $? "kit en $mk, le sien vérifié, celui de dupont refusé, secret absent de l'identité"

# 2. Cartes échangées, numéros de sécurité comparés « de vive voix ».
plisur --dossier "$D" identite carte > "$T/dupont.carte"
plisur --dossier "$K" identite carte > "$T/cabinet.carte"
plisur --dossier "$D" contact ajouter "$T/cabinet.carte" > /dev/null
plisur --dossier "$K" contact ajouter "$T/dupont.carte" > /dev/null
nd=$(plisur --dossier "$D" contact numero cabinet | tr -cd '0-9')
nk=$(plisur --dossier "$K" contact numero dupont | tr -cd '0-9')
plisur --dossier "$D" contact verifier cabinet "$nd" > /dev/null && plisur --dossier "$K" contact verifier dupont "$nk" > /dev/null
r=$?
[ "$r" = 0 ] && [ "$nd" = "$nk" ] && [ "${#nd}" = 60 ]
verif contacts_verifies $? "même numéro de ${#nd} chiffres des deux côtés"

# Serveur : configuration de plisur-admin, clé d'hôte Ed25519, empreinte publiée par l'administrateur.
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
EMPREINTE=$(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)
head -c 2000 /dev/urandom > "$T/note.txt"
head -c 20000000 /dev/urandom > "$T/plans.zip"
head -c 100000000 /dev/urandom > "$T/archives.tar"

# 3. Empreinte fausse : arrêt avant toute authentification, rien de déposé.
plisur --dossier "$D" serveur choisir 127.0.0.1 22 dupont 'SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU' > /dev/null
plisur --dossier "$D" envoyer cabinet "$T/note.txt" --vers-serveur cabinet > "$T/faux.out" 2>&1
r=$?
a=$(grep -c 'Accepted publickey' "$T/sshd.log")
[ "$r" != 0 ] && grep -q "CLÉ D'HÔTE INATTENDUE" "$T/faux.out" && grep -q "$EMPREINTE" "$T/faux.out" && [ "$a" = 0 ] \
    && [ "$(deposes)" = 0 ]
verif empreinte_fausse_refusee $? "$(grep -o "CLÉ D'HÔTE INATTENDUE[^:]*" "$T/faux.out" | head -n 1), $a authentification"

# 4. Serveur sans échange post-quantique (même clé d'hôte) : refusé, rien n'est envoyé.
cat > "$T/sshd_classique" << FIN
Port 2222
ListenAddress 127.0.0.1
HostKey /etc/ssh/ssh_host_ed25519_key
KexAlgorithms curve25519-sha256
PidFile $T/sshd_classique.pid
FIN
/usr/sbin/sshd -f "$T/sshd_classique" -E "$T/sshd_classique.log"
sleep 1
plisur --dossier "$D" serveur choisir 127.0.0.1 2222 dupont "$EMPREINTE" > /dev/null
plisur --dossier "$D" reprendre "$(plisur --dossier "$D" envois | cut -d' ' -f1)" --vers-serveur cabinet > "$T/classique.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q "ne propose pas l'échange de clés post-quantique mlkem768x25519-sha256" "$T/classique.out"
verif serveur_sans_post_quantique_refuse $? "$(head -c 110 "$T/classique.out")"
kill "$(cat "$T/sshd_classique.pid")" 2> /dev/null

# 5. Le bon serveur : l'envoi resté en cours repart, un second envoi de 3 morceaux suit, par SFTP, en mode B.
plisur --dossier "$D" serveur choisir 127.0.0.1 22 dupont "$EMPREINTE" > /dev/null
ID1=$(plisur --dossier "$D" envois | cut -d' ' -f1)
plisur --dossier "$D" reprendre "$ID1" --vers-serveur cabinet > "$T/reprise1.out" 2>&1
r1=$?
plisur --dossier "$D" envoyer cabinet "$T/plans.zip" --vers-serveur cabinet > "$T/plans.out" 2>&1
r2=$?
n=$(deposes)
[ "$r1$r2" = 00 ] && grep -q '3 morceau(x) déposé(s) cette fois, 0 déjà parti(s), sur 3 ; manifeste signé' "$T/plans.out" \
    && [ "$n" = 6 ]
verif envoi_mode_b_par_sftp $? "$n dépôts chiffrés sur le serveur ($(tail -n 1 "$T/plans.out" | cut -c1-60)…)"

# 6. Coupure en plein envoi (le serveur tombe, tué net) ; reprise sans renvoyer ce qui est parti. Chaque morceau est
#    remis au CLOSE (fsync@openssh.com) : ce que le client compte comme parti est bien sur le serveur. Le serveur
#    tombe quand trois morceaux y sont : le client a alors forcément reçu la réponse au CLOSE des deux premiers (il
#    n'ouvre le suivant qu'après), quelle que soit la charge de la machine (avec deux, la réponse au second pouvait
#    ne pas être arrivée : essai instable sous charge, vu le 23/12).
plisur --dossier "$D" envoyer cabinet "$T/archives.tar" --vers-serveur cabinet > "$T/coupure.out" 2>&1 &
client=$!
i=0
while [ "$(deposes)" -lt 9 ] && [ "$i" -lt 600 ]; do sleep 0.1; i=$((i + 1)); done
pkill -KILL -f /usr/libexec/plisur/plisur-sftp
wait "$client"
r1=$?
ID3=$(plisur --dossier "$D" envois | cut -d' ' -f1)
plisur --dossier "$D" reprendre "$ID3" --vers-serveur cabinet > "$T/reprise2.out" 2>&1
r2=$?
deja=$(sed -n 's/.*cette fois, \([0-9]*\) déjà parti(s), sur 12 ; manifeste signé.*/\1/p' "$T/reprise2.out")
[ "$r1" != 0 ] && grep -q "plisur reprendre $ID3 --vers-serveur cabinet" "$T/coupure.out" && [ "$r2" = 0 ] \
    && [ -n "$deja" ] && [ "$deja" -ge 2 ] && [ -z "$(plisur --dossier "$D" envois)" ]
verif coupure_puis_reprise $? "client coupé (code $r1), reprise : ${deja:-?} morceaux déjà partis sur 12"

# 7. Un dépôt sans le client (mode A, OpenSSH, avec la clé SSH du poste de dupont), puis le facteur remet tout.
head -c 5000 /dev/urandom > "$T/facture.pdf"
printf 'put %s /envoyer/cabinet/facture.pdf\nbye\n' "$T/facture.pdf" > "$T/lot_a"
sftp -b "$T/lot_a" -i "$D/cle_ssh" -o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null \
    -o StrictHostKeyChecking=no -o LogLevel=ERROR dupont@127.0.0.1 > "$T/mode_a.out" 2>&1
en plisur-facteur "$F" tournee > "$T/tournee.out" 2>&1
r=$?
remis=$(sed -n 's/^BILAN    \([0-9]*\) remis, 0 retenus, 0 en erreur.*/\1/p' "$T/tournee.out")
reste=$(find "$SORTIE" -maxdepth 1 -name '*.age' | wc -l)
partiels=$(find "$SORTIE" -maxdepth 1 -name '*.partiel' | wc -l)
[ "$r" = 0 ] && [ -n "$remis" ] && [ "$remis" -ge 19 ] && [ "$reste" = 0 ]
verif tournee_remet_tout $? "$(tail -n 1 "$T/tournee.out" | cut -c1-60), $partiels dépôt(s) coupé(s) laissé(s) en .partiel"

# 7 bis. dupont relève ses accusés : signés par le facteur, vérifiés avec la clé que l'administrateur lui a donnée,
#    rapprochés de ses envois.
plisur --dossier "$D" serveur cle-accuses /etc/plisur/facteur/cle_accuses.pub > "$T/cle_accuses.out" 2>&1
plisur --dossier "$D" accuses > "$T/accuses.out" 2>&1
r=$?
remis_ok=$(grep -c '^REMIS    envoi .* remis à cabinet, accusés signés vérifiés' "$T/accuses.out")
[ "$r" = 0 ] && [ "$remis_ok" = 3 ] && grep -q '^AUTRE    accusé du dépôt' "$T/accuses.out" \
    && grep -q "archives.tar) : 13 dépôt(s) sur 13 remis" "$T/accuses.out" && ! grep -q '^REFUSÉ' "$T/accuses.out"
verif accuses_signes_rapproches $? "$(head -n 1 "$T/accuses.out") ; $remis_ok envois remis, le dépôt mode A à part"
[ "$remis_ok" = 3 ] || cat "$T/accuses.out"

# 7 ter. dupont range les accusés de ses envois remis : retirés du poste avec leurs lignes de depots.txt,
#    jamais retéléchargés tant que le serveur les garde.
n_avant=$(ls "$D/accuses" | wc -l)
plisur --dossier "$D" accuses ranger 0 > "$T/ranger.out" 2>&1
r=$?
plisur --dossier "$D" accuses > "$T/accuses2.out" 2>&1
a=$?
n_apres=$(ls "$D/accuses" | wc -l)
[ "$r" = 0 ] && [ "$a" = 0 ] && [ "$(grep -c '^RANGÉ    envoi' "$T/ranger.out")" = 3 ] \
    && grep -q '^0 accusé(s) téléchargé(s)' "$T/accuses2.out" && ! grep -q '^REMIS\|^AUTRE' "$T/accuses2.out" \
    && [ "$n_apres" -lt "$n_avant" ] && [ "$(ls "$C/dupont/accuses" | wc -l)" -gt 0 ]
verif accuses_ranges_pas_retelecharges $? "$(tail -n 1 "$T/ranger.out" | cut -c1-60)… ; $n_avant → $n_apres sur le poste, gardés sur le serveur"

# 8 bis (préparation). Une copie de ce qui attend cabinet, comme sur une clé USB, pour `plisur ouvrir --depuis`.
mkdir -p "$T/cle_usb" && cp -p "$C/cabinet/entree/"* "$T/cle_usb/" && chmod -R a+rX "$T/cle_usb"

# 8. cabinet reçoit, vérifie et ouvre : les trois envois signés et le dépôt mode A à l'identique, puis tout est effacé
#    sur le serveur.
"$A" compte connexion cabinet --adresse 127.0.0.1 > "$T/connexion_cabinet.txt" 2> "$T/connexion.err"
plisur --dossier "$K" serveur importer "$T/connexion_cabinet.txt" 'SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU' > "$T/importer_faux.out" 2>&1
r1=$?
[ ! -e "$K/serveur.txt" ]
r2=$?
plisur --dossier "$K" serveur importer "$T/connexion_cabinet.txt" "$EMPREINTE" > "$T/importer.out" 2>&1
r3=$?
[ "$r1" != 0 ] && [ "$r2" = 0 ] && [ "$r3" = 0 ] && grep -q "Clé des accusés ajoutée" "$T/importer.out" && grep -qF "$EMPREINTE" "$T/connexion.err"
verif fichier_de_connexion $? "fausse empreinte : code $r1, rien d'enregistré ; bonne : $(head -c 60 "$T/importer.out")…"
plisur --dossier "$K" recevoir --vers "$T/arrivee" > "$T/recevoir1.out" 2>&1
r=$?
entree=$(ls -A "$C/cabinet/entree" | wc -l)
[ "$r" = 0 ] && [ "$(grep -c '^OUVERT' "$T/recevoir1.out")" = 4 ] && cmp -s "$T/note.txt" "$T/arrivee/note.txt" \
    && cmp -s "$T/plans.zip" "$T/arrivee/plans.zip" && cmp -s "$T/archives.tar" "$T/arrivee/archives.tar" \
    && cmp -s "$T/facture.pdf" "$T/arrivee/facture.pdf" \
    && grep -q "^OUVERT   .*facture.pdf (5000 octets), déposé par le compte dupont sans le client Plisur" "$T/recevoir1.out" \
    && [ "$entree" = 0 ]
verif recevoir_verifie_ouvre_et_efface $? "$(head -n 1 "$T/recevoir1.out" | cut -c1-40)… 3 envois signés et 1 dépôt mode A identiques, $(tail -n 1 "$T/recevoir1.out" | cut -c1-30)…, entree vide"
[ "$entree" = 0 ] || cat "$T/recevoir1.out"

# 9. Seconde réception : rien retéléchargé, rien rouvert, aucune copie en double.
plisur --dossier "$K" recevoir --vers "$T/arrivee" > "$T/recevoir2.out" 2>&1
r=$?
[ "$r" = 0 ] && grep -q '^0 fichier(s) téléchargé(s)' "$T/recevoir2.out" && ! grep -q '^OUVERT' "$T/recevoir2.out" \
    && [ "$(ls "$T/arrivee" | wc -l)" = 4 ]
verif seconde_reception_sans_doublon $? "$(head -n 1 "$T/recevoir2.out")"

# 9 bis. Effacées du serveur, les copies chiffrées gardées sur le poste sont vidées : la garde reste, la place revient.
gardes=$(find "$K/recus/ouverts" -type f | wc -l)
pleines=$(find "$K/recus/ouverts" -type f -size +0 | wc -l)
[ "$gardes" -gt 0 ] && [ "$pleines" = 0 ]
verif copies_videes_apres_effacement $? "$gardes repère(s) gardé(s), $pleines copie(s) pleine(s)"

# 9 ter. Ouvrir depuis un dossier (la copie de la clé USB) : ouvert à l'identique et noté dans l'historique des reçus,
#    comme une réception par le serveur.
avant=$(wc -l < "$K/historique_recus.txt")
plisur --dossier "$K" ouvrir --depuis "$T/cle_usb" --vers "$T/depuis_usb" > "$T/usb.out" 2>&1
r=$?
apres=$(wc -l < "$K/historique_recus.txt")
[ "$r" = 0 ] && [ "$(grep -c '^OUVERT' "$T/usb.out")" = 4 ] && cmp -s "$T/plans.zip" "$T/depuis_usb/plans.zip" \
    && [ "$apres" = $((avant + 4)) ]
verif ouvrir_depuis_un_dossier_note_l_historique $? "$(grep -c '^OUVERT' "$T/usb.out") ouvert(s), historique $avant → $apres ligne(s)"

# 10. Une clé SSH inconnue du serveur : refusée, même avec la bonne empreinte et un vrai nom de compte.
plisur --dossier "$I" serveur choisir 127.0.0.1 22 dupont "$EMPREINTE" > /dev/null
plisur --dossier "$I" recevoir --vers "$T/intrus" > "$T/intrus.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q 'le serveur refuse le compte « dupont » avec votre clé SSH' "$T/intrus.out" && [ ! -e "$T/intrus" ]
verif cle_ssh_inconnue_refusee $? "$(head -c 90 "$T/intrus.out")"

# 11. Sans Plisur (guide du destinataire § 9) : la copie de ce que le serveur avait remis à cabinet (8 bis), ouverte
#     avec la seule ligne « age: » du kit et un lecteur age sans code de Plisur (l'exemple age_essai ; l'outil age de
#     référence a été essayé à part, le 24/12), puis remise en ordre par le script du guide, tel quel. L'envoi choisi,
#     archives.tar (12 morceaux), a été coupé puis repris : un morceau peut y être arrivé deux fois.
S="$T/sans_plisur"
mkdir -p "$S/clair"
sed -n 's/^age: //p' "$K/kit_de_recuperation.txt" > "$S/identite.txt"
for f in "$T/cle_usb"/*; do
  /b/age_essai dechiffrer "$S/identite.txt" "$f" > "$S/clair/$(basename "$f")" 2> /dev/null || echo "$f" >> "$S/echecs"
done
(
  cd "$S" || exit 1
  e=$(grep -l '^plisur-envoi v1' clair/* | xargs grep -l '^nom: archives.tar$' | head -n 1 | xargs sed -n 's/^envoi: //p')
  for f in clair/*; do [ "$(head -n 2 "$f")" = "$(printf 'plisur-envoi v1\nenvoi: %s' "$e")" ] && m=$f; done
  : > fichier
  for n in $(seq 1 "$(sed -n 's/^morceaux: //p' "$m")"); do
    for f in clair/*; do
      if [ "$(head -n 3 "$f")" = "$(printf 'plisur-morceau v1\nenvoi: %s\nnumero: %s' "$e" "$n")" ]; then
        tail -n +7 "$f" >> fichier; break
      fi
    done
  done
  [ "$(sha256sum fichier | cut -d' ' -f1)" = "$(sed -n 's/^sha256: //p' "$m")" ] && cmp -s fichier "$T/archives.tar"
)
b=$?
# Le dépôt du mode A : le manifeste du serveur (plisur-manifeste v1, mode A) nomme le dépôt du même identifiant.
ma=$(grep -l '^plisur-manifeste v1' "$S/clair"/* | xargs grep -l '^mode: A$' | head -n 1)
a=1
if [ -n "$ma" ]; then
  depot="${ma%.manifeste.age}.age"
  [ "$(sha256sum "$depot" | cut -d' ' -f1)" = "$(sed -n 's/^sha256: //p' "$ma")" ] && cmp -s "$depot" "$T/facture.pdf" && a=0
fi
[ ! -e "$S/echecs" ] && [ "$b" = 0 ] && [ "$a" = 0 ]
verif ouvert_sans_plisur_avec_le_kit $? "$(ls "$S/clair" | wc -l) fichier(s) déchiffré(s) avec le kit ; envoi en 12 morceaux remis en ordre : code $b ; dépôt du mode A : code $a"

