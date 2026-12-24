#!/bin/sh
# Le guide de l'administrateur suivi mot pour mot sur une Debian 13 neuve (banc/machine.ps1 -Nom plisur-guide
# -Essai essai_guide_admin.sh -Attendues 13) : chaque commande est lue dans docs/guides/guide_administrateur.md
# (copié dans /e), pas recopiée ici, puis lancée telle quelle ; seuls les exemples du guide (<version>, <n>,
# chemins) sont remplacés, et ssh-keygen reçoit -N '' (sans phrase de passe, pour un script). Un partenaire dépose
# ensuite comme le dit son guide (OpenSSH, § 6), et le fichier arrive chiffré dans la boîte du destinataire. Copiés
# avant : /p (le .deb), /b (age_essai), /e (essais et guides). Lancé en root, dans un dossier de travail.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
G=/e/guide_administrateur.md
P=/e/guide_partenaire.md
T=$(mktemp -d)
chmod 0755 "$T"
cd "$T" || exit 1
. /etc/os-release
echo "INFO $PRETTY_NAME, noyau $(uname -r), guide $(sha256sum "$G" | cut -c1-12)"

# ligne <fichier> <début> : la commande d'un bloc ```sh du guide qui commence ainsi, sans son commentaire de fin.
ligne() {
    awk -v d="$2" '/^```sh/ { b = 1; next } /^```/ { b = 0 } b { c = $0; sub(/[ \t]+#.*$/, "", c); if (index(c, d) == 1) { print c; exit } }' "$1"
}
# exacte <fichier> <commande> : la commande du guide qui est exactement celle-là (un préfixe en trouverait une autre).
exacte() {
    awk -v d="$2" '/^```sh/ { b = 1; next } /^```/ { b = 0 } b { c = $0; sub(/[ \t]+#.*$/, "", c); if (c == d) { print c; exit } }' "$1"
}
# cellule <début> : une commande écrite dans le texte ou un tableau du guide, entre accents graves.
cellule() { grep -o "\`$1[^\`]*\`" "$G" | head -n 1 | tr -d '`'; }
# lancer <nom> <commande> : la montre, la lance, garde sa sortie dans $T/<nom>.out ; code de retour de la commande.
lancer() {
    echo "GUIDE $1 : $2"
    if [ -z "$2" ]; then echo "introuvable dans le guide" > "$T/$1.out"; return 99; fi
    sh -c "$2" > "$T/$1.out" 2>&1
}

# 1. Installer (§ 3) : le paquet, depuis le dossier où il a été téléchargé.
deb=$(ls /p/plisur_*_amd64.deb | head -n 1)
V=$(basename "$deb" | sed 's/^plisur_\(.*\)_amd64\.deb$/\1/')
cd /p || exit 1
lancer installer "$(ligne "$G" 'sudo apt install ./plisur_' | sed "s/<version>/$V/")"
r=$?
cd "$T" || exit 1
[ "$r" = 0 ] && [ -x /usr/sbin/plisur-admin ] && dpkg -s plisur 2> /dev/null | grep -q '^Status: install ok installed'
verif guide_installer $? "code $r ; plisur $V"

# 2. Brancher OpenSSH (§ 4) : afficher, puis installer.
lancer ssh_generer "$(ligne "$G" 'sudo plisur-admin ssh generer --groupe-admin sudo')"
r1=$?
lancer ssh_installer "$(ligne "$G" 'sudo plisur-admin ssh installer --groupe-admin sudo')"
r2=$?
[ "$r1" = 0 ] && grep -q '^Match Group plisur-comptes' "$T/ssh_generer.out" && [ "$r2" = 0 ] \
    && grep -q 'OpenSSH recharg' "$T/ssh_installer.out"
verif guide_brancher_openssh $? "generer ($r1), installer ($r2) : $(grep -c '^OK' "$T/ssh_installer.out") étape(s)"

# 3. L'empreinte à donner (§ 5).
lancer empreinte "$(ligne "$G" 'ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub')"
r=$?
EMP=$(grep -o 'SHA256:[A-Za-z0-9+/]*' "$T/empreinte.out" | head -n 1)
[ "$r" = 0 ] && [ -n "$EMP" ]
verif guide_empreinte $? "$EMP"

# 4. Comptes (§ 6) : un destinataire avec ses clés, un déposant ; les commandes du tableau.
ssh-keygen -q -t ed25519 -N '' -C 'poste de dupont' -f "$T/dupont"
cp "$T/dupont.pub" dupont.pub
ssh-keygen -q -t ed25519 -N '' -f "$T/cabinet"
cp "$T/cabinet.pub" cabinet_ssh.pub
/b/age_essai cle "$T/cabinet_age" cabinet_age.pub
lancer compte_destinataire "$(cellule 'sudo plisur-admin compte creer cabinet')"
r1=$?
lancer compte_deposant "$(cellule 'sudo plisur-admin compte creer dupont')"
r2=$?
[ "$r1" = 0 ] && [ "$r2" = 0 ] && [ -f /etc/plisur/comptes/cabinet.txt ] && [ -f /etc/plisur/comptes/dupont.txt ]
verif guide_comptes $? "destinataire ($r1), déposant ($r2)"

# 5. Relations (§ 6) : les quatre lignes, dans l'ordre du guide, puis la relation remise pour le dépôt.
lancer relation_ajouter "$(ligne "$G" 'sudo plisur-admin relation ajouter dupont cabinet')"
r1=$?
lancer relation_lister "$(ligne "$G" 'sudo plisur-admin relation lister dupont')"
r2=$?
lancer relation_retirer "$(ligne "$G" 'sudo plisur-admin relation retirer dupont cabinet')"
r3=$?
lancer compte_lister "$(exacte "$G" 'sudo plisur-admin compte lister')"
r4=$?
[ "$r1$r2$r3$r4" = 0000 ] && grep -q cabinet "$T/relation_lister.out" && grep -q '^dupont' "$T/compte_lister.out"
verif guide_relations $? "ajouter, lister, retirer, compte lister : $r1$r2$r3$r4"
sh -c "$(ligne "$G" 'sudo plisur-admin relation ajouter dupont cabinet')" > /dev/null 2>&1

# 6. Import d'annuaire (§ 6) : un fichier au format de l'exemple, essai puis import.
ssh-keygen -q -t ed25519 -N '' -f "$T/durand"
/b/age_essai cle "$T/morel_age" "$T/morel_age.pub"
ssh-keygen -q -t ed25519 -N '' -f "$T/morel"
{
    awk '/^```text/ { b = 1; next } /^```/ { if (b) exit } b' "$G" | head -n 1
    printf '"durand";"%s";"non";""\n' "$(cat "$T/durand.pub")"
    printf '"morel";"%s";"oui";"%s"\n' "$(cat "$T/morel.pub")" "$(grep -v '^#' "$T/morel_age.pub" | tr '\n' ' ')"
} > comptes.csv
lancer import_essai "$(ligne "$G" 'sudo plisur-admin compte importer comptes.csv --essai')"
r1=$?
lancer import "$(exacte "$G" 'sudo plisur-admin compte importer comptes.csv')"
r2=$?
[ "$r1" = 0 ] && grep -q '^ESSAI' "$T/import_essai.out" && [ "$r2" = 0 ] && [ "$(grep -c '^OK' "$T/import.out")" = 2 ]
verif guide_import_annuaire $? "en-tête du guide : $(head -n 1 comptes.csv) ; essai ($r1), import ($r2)"

# 7. Certificats (§ 6, option) : l'autorité, son installation, un certificat pour dupont.
lancer autorite_cle "$(ligne "$G" 'ssh-keygen -t ed25519 -f ac_cabinet') -N ''"
r1=$?
lancer autorite_installer "$(ligne "$G" 'sudo plisur-admin autorite installer ac_cabinet.pub')"
r2=$?
lancer certificat "$(ligne "$G" 'ssh-keygen -s ac_cabinet -I dupont@poste -n dupont -V +8h dupont.pub')"
r3=$?
[ "$r1$r2$r3" = 000 ] && [ -f dupont-cert.pub ] && grep -qx '    TrustedUserCAKeys /etc/plisur/autorite/ac.pub' /etc/ssh/sshd_config
verif guide_certificats $? "clé ($r1), installer ($r2), certificat ($r3)"

# 8. Le partenaire dépose comme son guide le dit (OpenSSH, en script), depuis un compte du système à lui, son
# certificat posé à côté de sa clé (ssh le présente de lui-même), l'empreinte déjà enregistrée.
useradd -m -s /bin/sh partenaire 2> /dev/null
H=/home/partenaire
mkdir -p "$H/.ssh"
cp "$T/dupont" "$H/.ssh/plisur"
cp "$T/dupont.pub" "$H/.ssh/plisur.pub"
cp dupont-cert.pub "$H/.ssh/plisur-cert.pub"
printf 'localhost %s\n' "$(cut -d' ' -f1-2 /etc/ssh/ssh_host_ed25519_key.pub)" > "$H/.ssh/known_hosts"
head -c 200000 /dev/urandom > "$H/facture-2026-12.pdf"
chown -R partenaire "$H"
chmod 0700 "$H/.ssh"
chmod 0600 "$H/.ssh/plisur"
l1=$(ligne "$P" "printf 'put %s /envoyer/cabinet/")
l2=$(ligne "$P" 'sftp -b lot.txt -i ~/.ssh/plisur' | sed 's/plisur\.exemple\.fr/localhost/')
echo "GUIDE partenaire : $l1 ; $l2"
su - partenaire -c "$l1 && $l2" > "$T/depot.out" 2>&1
r=$?
recu=""
for _ in $(seq 1 30); do
    recu=$(find /srv/plisur/comptes/cabinet/entree -type f -name '*.age' ! -name '*.manifeste.age' 2> /dev/null | head -n 1)
    [ -n "$recu" ] && break
    sleep 5
done
[ "$r" = 0 ] && [ -n "$recu" ] && /b/age_essai dechiffrer "$T/cabinet_age" "$recu" | cmp -s - "$H/facture-2026-12.pdf"
verif guide_partenaire_depot $? "dépôt ($r) ; remis chiffré pour cabinet et identique une fois ouvert : $(basename "${recu:-aucun}")"

# 8 bis. Changer les clés d'un compte (§ 6, poste perdu) : les trois commandes du guide, avec des clés neuves.
ssh-keygen -q -t ed25519 -N '' -f "$T/cabinet_neuf"
cp "$T/cabinet_neuf.pub" cabinet_ssh.pub
/b/age_essai cle "$T/cabinet_neuf_age" "$T/cabinet_neuf_age.pub"
cp "$T/cabinet_neuf_age.pub" cabinet_age.pub
ssh-keygen -q -t ed25519 -N '' -f "$T/winscp"
lancer changer_cle_ssh "$(ligne "$G" 'sudo plisur-admin compte cle-ssh cabinet cabinet_ssh.pub')"
r1=$?
lancer changer_reception "$(ligne "$G" 'sudo plisur-admin compte destinataires cabinet cabinet_age.pub')"
r2=$?
lancer ajouter_cle_ssh "$(ligne "$G" 'sudo plisur-admin compte cle-ssh cabinet winscp.pub --ajouter')"
r3=$?
[ "$r1$r2$r3" = 000 ] && [ "$(wc -l < /etc/plisur/cles/cabinet)" = 2 ] \
    && grep -q "$(cut -d' ' -f2 "$T/cabinet_neuf.pub")" /etc/plisur/cles/cabinet \
    && ! grep -q "$(cut -d' ' -f2 "$T/cabinet.pub")" /etc/plisur/cles/cabinet \
    && grep -qF "$(grep '^age1pq' "$T/cabinet_neuf_age.pub" | head -n 1)" /etc/plisur/destinataires/cabinet.txt
verif guide_changer_cles $? "clé SSH ($r1), clés de réception ($r2), clé ajoutée ($r3)"

# 9. Surveiller (§ 8) et le journal (§ 9).
lancer verifier "$(exacte "$G" 'sudo plisur-admin verifier')"
r1=$?
lancer diagnostic "$(ligne "$G" 'sudo plisur-admin diagnostic')"
r2=$?
lancer journal_verifier "$(ligne "$G" 'sudo plisur-admin journal verifier')"
r3=$?
lancer journal_exporter "$(ligne "$G" 'sudo plisur-admin journal exporter --depuis' | sed 's/<n>/0/')"
r4=$?
[ "$r1" -le 1 ] && ! grep -q '^CRITIQUE' "$T/verifier.out" && [ "$r2" = 0 ] && [ "$r3" = 0 ] && [ "$r4" = 0 ] \
    && grep -q 'plisur-journal' "$T/journal_exporter.out"
verif guide_surveiller $? "verifier ($r1), diagnostic ($r2), journal verifier ($r3), exporter ($r4) : $(wc -l < "$T/journal_exporter.out") ligne(s)"

# 10. Sauvegarder (§ 10).
lancer sauvegarde "$(ligne "$G" 'sudo plisur-admin sauvegarde /chemin/vers/un/dossier/neuf' | sed "s#/chemin/vers/un/dossier/neuf#$T/sauvegarde#")"
r=$?
[ "$r" = 0 ] && [ -n "$(ls "$T/sauvegarde" 2> /dev/null)" ]
verif guide_sauvegarde $? "code $r ; $(ls "$T/sauvegarde" 2> /dev/null | tr '\n' ' ')"

# 11. Un partenaire sans post-quantique (§ 12) : dérogation activée, compte autorisé, dérogation retirée.
lancer derogation_activer "$(ligne "$G" 'sudo plisur-admin derogation activer --port 2222')"
r1=$?
lancer compte_compat "$(ligne "$G" 'sudo plisur-admin compte compat dupont oui')"
r2=$?
lancer derogation_desactiver "$(ligne "$G" 'sudo plisur-admin derogation desactiver')"
r3=$?
[ "$r1$r2$r3" = 000 ]
verif guide_derogation $? "activer ($r1), compat ($r2), desactiver ($r3)"

# Environnement de la machine, pour le tableau des versions essayées (cargo xtask versions, doc 19 § 7).
echo "ENV contexte=machine_guide;$(/usr/sbin/plisur-admin environnement | tr '\n' ';')"
