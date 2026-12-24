#!/bin/sh
# Essai du facteur (lot 1.6) dans l'image du banc, sans réseau, avec de vrais utilisateurs : dupont dépose par SFTP
# pour cabinet, plisur-facteur (son propre UID) remet, cabinet retire et déchiffre par SFTP, dupont retire son accusé
# signé, le journal chaîné se vérifie, une retouche du journal est vue et arrête le facteur. Prérequis, montés en
# lecture seule dans /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai. Chaque vérification écrit
# « VERIF <nom> OK|ECHEC <détail> ».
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
for u in dupont cabinet martin durand; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
/b/age_essai cle "$T/martin_age" "$T/martin_age.pub"

# 1. Comptes, relation, facteur préparé.
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --plisur --destinataires "$T/cabinet_age.pub" > /dev/null
"$A" compte creer martin --cle-ssh "$T/martin.pub" --reception --destinataires "$T/martin_age.pub" > /dev/null
"$A" compte creer dupont --cle-ssh "$T/dupont.pub" > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
d=$(stat -c '%a %U %G' $C/dupont/sortie/cabinet); e=$(stat -c '%a %U %G' $C/cabinet/entree)
[ "$d" = '2770 dupont plisur-facteur' ] && [ "$e" = '2770 cabinet plisur-facteur' ]
verif boites_facteur $? "sortie/cabinet : $d ; entree : $e"
"$A" facteur preparer > "$T/preparer.out"
r=$?; k=$(stat -c '%a %U' /etc/plisur/facteur/cle_accuses); j=$(stat -c '%a %U' /var/lib/plisur/journal)
[ "$r" = 0 ] && [ "$k" = '400 plisur-facteur' ] && [ "$j" = '750 plisur-facteur' ]
verif facteur_preparer $? "clé $k, journal $j, $(grep -o 'plisur-accuses-hybride:[A-Za-z0-9_-]\{8\}' "$T/preparer.out")…"

# 2. Dépôt réel par SFTP.
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
O="-o IdentitiesOnly=yes -o BatchMode=yes -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR"
head -c 300000 /dev/urandom > "$T/plan.dwg"
printf 'put %s /envoyer/cabinet/plan-entrepot.dwg\nbye\n' "$T/plan.dwg" > "$T/lot"
# shellcheck disable=SC2086
sftp -b "$T/lot" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot.out" 2>&1
r=$?; m=$(stat -c '%a %G' $C/dupont/sortie/cabinet/*.manifeste.age 2> /dev/null | sort -u)
[ "$r" = 0 ] && [ "$m" = '640 plisur-facteur' ]
verif depot_lisible_par_le_facteur_seul $? "dépôt en $m"

# 3. La tournée : jamais en root, sous l'UID du facteur.
"$F" tournee > "$T/root.out" 2>&1
verif facteur_refuse_root "$(non $?)" "$(head -c 90 "$T/root.out")"
en plisur-facteur "$F" tournee > "$T/tournee1.out" 2>&1
r=$?; [ "$r" = 0 ] && grep -q '^BILAN    1 remis, 0 retenus, 0 en erreur' "$T/tournee1.out"
verif tournee $? "$(tail -n 1 "$T/tournee1.out" | cut -c1-80)"
ID=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee1.out")
s=$(ls -A $C/dupont/sortie/cabinet | wc -l); n=$(ls $C/cabinet/entree | wc -l); p=$(stat -c '%a %U' "$C/cabinet/entree/$ID.age" 2> /dev/null)
[ -n "$ID" ] && [ "$s" = 0 ] && [ "$n" = 2 ] && [ "$p" = '644 plisur-facteur' ]
verif remis_dans_entree $? "sortie vide, entree : $n fichiers ($p)"

# 4. Le destinataire retire et déchiffre ; le déposant retire son accusé et le vérifie.
printf 'ls -1 /recus\nget /recus/%s.age %s/recu.age\nget /recus/%s.manifeste.age %s/recu.manifeste.age\nbye\n' "$ID" "$T" "$ID" "$T" > "$T/lot_recus"
# shellcheck disable=SC2086
sftp -b "$T/lot_recus" -i "$T/cabinet" $O cabinet@127.0.0.1 > "$T/recus.out" 2>&1
r=1; [ -f "$T/recu.age" ] && /b/age_essai dechiffrer "$T/cabinet_age" "$T/recu.age" | cmp -s - "$T/plan.dwg" && r=0
verif reception_sftp_dechiffree "$r" "300 000 octets retrouvés à l'identique"
r=1; /b/age_essai dechiffrer "$T/cabinet_age" "$T/recu.manifeste.age" 2> /dev/null | grep -q '^nom: plan-entrepot.dwg$' && r=0
verif manifeste_dechiffre "$r" "nom d'origine dans le manifeste chiffré seulement"
printf 'get /accuses/%s.accuse %s/accuse.txt\nbye\n' "$ID" "$T" > "$T/lot_accuse"
# shellcheck disable=SC2086
sftp -b "$T/lot_accuse" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1
chmod 0644 "$T/accuse.txt" # copie téléchargée par root, vérifiée par dupont
en dupont "$A" accuse verifier "$T/accuse.txt" > "$T/accuse.out" 2>&1
verif accuse_signe_verifie $? "$(grep -o 'maillon [0-9]*' "$T/accuse.out")"
sed 's/^taille: \([0-9]*\)/taille: 1\1/' "$T/accuse.txt" > "$T/accuse_faux.txt"
en dupont "$A" accuse verifier "$T/accuse_faux.txt" > /dev/null 2>&1
verif accuse_retouche_refuse "$(non $?)" "taille retouchée"

# 5. Cloisonnement : ni un autre destinataire ni le déposant ne lisent la boîte d'entrée de cabinet.
en martin cat "$C/cabinet/entree/$ID.age" > /dev/null 2>&1; a=$?
en dupont cat "$C/cabinet/entree/$ID.age" > /dev/null 2>&1; b=$?
en dupont ls "$C/cabinet" > /dev/null 2>&1; c=$?
[ "$a" != 0 ] && [ "$b" != 0 ] && [ "$c" != 0 ]
verif entree_cloisonnee $? "martin et dupont refusés par le noyau"
grep -q 'plan-entrepot' "$J" 2> /dev/null
verif journal_sans_nom "$(non $?)" "aucun nom de fichier d'origine dans le journal"

# 6. Journal : vérifié, retouche vue, facteur arrêté, reprise après restauration.
"$A" journal verifier > "$T/journal1.out" 2>&1
verif journal_verifier $? "$(tail -n 1 "$T/journal1.out" | cut -c1-110)"
# Export pour un SIEM (#40) : une ligne JSON par maillon, sans aucune empreinte du contenu ni du manifeste.
"$A" journal exporter > "$T/export.jsonl" 2> "$T/export.err"; r=$?
n_export=$(grep -c '^{"format":"plisur-journal v1",' "$T/export.jsonl")
n_journal=$(wc -l < "$J")
fuite=0; for h in $(cut -d' ' -f8,9 "$J"); do grep -q "$h" "$T/export.jsonl" && fuite=1; done
[ "$r" = 0 ] && [ "$n_journal" -gt 0 ] && [ "$n_export" = "$n_journal" ] && [ "$fuite" = 0 ]
verif journal_exporte_pour_le_siem $? "$n_export ligne(s) JSON pour $n_journal maillon(s), aucune empreinte du contenu"
cp -p "$J" "$T/journal.sauvegarde"
sed -i '1s/ dupont cabinet / dupont martin /' "$J"
"$A" journal verifier > "$T/journal2.out" 2>&1
r=$?; [ "$r" = 2 ] && grep -q 'journal altéré, ligne 1' "$T/journal2.out"
verif journal_retouche_vue $? "$(grep -m1 CRITIQUE "$T/journal2.out" | cut -c1-100)"
"$A" journal exporter > "$T/export2.jsonl" 2> "$T/export2.err"; r=$?
[ "$r" != 0 ] && [ ! -s "$T/export2.jsonl" ] && grep -q 'altéré' "$T/export2.err"
verif export_refuse_journal_altere $? "journal altéré : rien d'exporté, $(cut -c1-80 "$T/export2.err")"
# Bulletin JSON pour les superviseurs (#39) : même constat, même code de sortie que le texte.
"$A" verifier --sans-fermer --json > "$T/verifier1.json" 2> /dev/null; rj=$?
[ "$rj" = 2 ] && [ "$(wc -l < "$T/verifier1.json")" = 1 ] && grep -q '^{"format":"plisur-verifier v1",' "$T/verifier1.json" \
  && grep -q '"niveau":"critique"' "$T/verifier1.json" && grep -q 'journal altéré' "$T/verifier1.json"
verif verifier_json $? "un document JSON, code $rj comme le bulletin texte"
# Syslog local absent (conteneur) : dit, et le bulletin sort quand même.
"$A" verifier --sans-fermer --syslog > "$T/verifier_syslog.out" 2> "$T/verifier_syslog.err"
grep -q 'injoignable' "$T/verifier_syslog.err" && grep -q '^BILAN' "$T/verifier_syslog.out"
verif syslog_absent_sans_perte $? "$(cut -c1-80 "$T/verifier_syslog.err")"
"$A" verifier --sans-fermer > "$T/verifier1.out" 2>&1
grep -q 'CRITIQUE.*journal altéré' "$T/verifier1.out"
verif verifier_voit_le_journal $? "contrôle 7 du doc 10 § 4"
printf 'put %s /envoyer/cabinet/second.dwg\nbye\n' "$T/plan.dwg" > "$T/lot2"
# shellcheck disable=SC2086
sftp -b "$T/lot2" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1
en plisur-facteur "$F" tournee > "$T/tournee2.out" 2>&1
r=$?; [ "$r" != 0 ] && [ "$(ls $C/dupont/sortie/cabinet | wc -l)" = 2 ]
verif facteur_arrete_si_journal_altere $? "$(head -c 100 "$T/tournee2.out")"
cp -p "$T/journal.sauvegarde" "$J"
en plisur-facteur "$F" tournee > "$T/tournee3.out" 2>&1
r=$?; "$A" journal verifier > "$T/journal3.out" 2>&1; v=$?
[ "$r" = 0 ] && [ "$v" = 0 ] && grep -q '2 maillon(s)' "$T/journal3.out" && grep -q '2 accusé(s)' "$T/journal3.out"
verif reprise_apres_restauration $? "$(tail -n 1 "$T/journal3.out" | cut -c1-110)"
# Copie distante (EXG-17, #8 contrôle 7) : l'export pour le SIEM porte les mêmes lignes que la copie par syslog.
"$A" journal exporter > "$T/copie.jsonl" 2> /dev/null
"$A" journal verifier --copie "$T/copie.jsonl" > "$T/copie1.out" 2>&1; r=$?
[ "$r" = 0 ] && grep -q '2 maillon(s) identique(s) ; 0 faute(s)' "$T/copie1.out"
verif copie_distante_conforme $? "$(grep -m1 BILAN "$T/copie1.out" | cut -c1-100)"
# root efface le dernier maillon : ce qui reste se vérifie seul, la copie distante voit le retrait.
cp -p "$J" "$T/journal.avant_retrait"
head -n -1 "$T/journal.avant_retrait" > "$J"
"$A" journal verifier > "$T/journal_tronque.out" 2>&1; rv=$?
"$A" journal verifier --copie "$T/copie.jsonl" > "$T/copie2.out" 2>&1; r=$?
[ "$r" = 2 ] && grep -q 'absent(s) du journal' "$T/copie2.out"
verif copie_distante_voit_le_retrait $? "journal seul : code $rv ; copie : $(grep -m1 CRITIQUE "$T/copie2.out" | cut -c1-80)"
cp -p "$T/journal.avant_retrait" "$J"
# Syslog local absent (conteneur) : l'envoi échoue et rien n'est noté comme envoyé (une coupure fait renvoyer).
"$A" journal exporter --syslog > "$T/envoi.out" 2> "$T/envoi.err"; r=$?
[ "$r" != 0 ] && grep -q 'injoignable' "$T/envoi.err" && [ ! -e /var/lib/plisur/journal_envoye ]
verif envoi_syslog_absent_rien_note $? "$(cut -c1-80 "$T/envoi.err")"

# 7. Relation retirée : le dépôt suivant est retenu, pas perdu.
"$A" relation retirer dupont cabinet > /dev/null
# shellcheck disable=SC2086
sftp -b "$T/lot2" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/apres_retrait.out" 2>&1
r=$?; en plisur-facteur "$F" tournee > "$T/tournee4.out" 2>&1
[ "$r" != 0 ] && grep -q '^BILAN    0 remis' "$T/tournee4.out"
verif relation_retiree "$?" "dépôt refusé par plisur-sftp, rien à remettre"

# 8. Mode B (lot 1.5) : un fichier déjà chiffré par le client pour la clé post-quantique de cabinet passe tel quel ;
#    un fichier age sans destinataire post-quantique (phrase de passe) est refusé (EXG-14).
"$A" compte creer durand --cle-ssh "$T/durand.pub" --plisur > /dev/null
"$A" relation ajouter durand cabinet > /dev/null
head -c 200000 /dev/urandom > "$T/contrat.pdf"
/b/age_essai chiffrer "$T/cabinet_age.pub" "$T/contrat.pdf" "$T/contrat.pdf.age"
/b/age_essai chiffrer-sans-pq "$T/contrat.pdf" "$T/classique.age"
printf 'put %s /plisur/cabinet/contrat.pdf.age\nbye\n' "$T/contrat.pdf.age" > "$T/lot_b"
printf 'put %s /plisur/cabinet/classique.age\nbye\n' "$T/classique.age" > "$T/lot_b2"
# shellcheck disable=SC2086
sftp -b "$T/lot_b" -i "$T/durand" $O durand@127.0.0.1 > "$T/b.out" 2>&1; rb=$?
# shellcheck disable=SC2086
sftp -b "$T/lot_b2" -i "$T/durand" $O durand@127.0.0.1 > "$T/b2.out" 2>&1; rc=$?
en plisur-facteur "$F" tournee > "$T/tournee_b.out" 2>&1
IDB=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) durand .*/\1/p' "$T/tournee_b.out")
r=1; [ "$rb" = 0 ] && [ -n "$IDB" ] && /b/age_essai dechiffrer "$T/cabinet_age" "$C/cabinet/entree/$IDB.age" | cmp -s - "$T/contrat.pdf" && r=0
verif mode_b_remis_tel_quel "$r" "chiffré sur le poste, remis sans être rechiffré, déchiffré par cabinet"
[ "$rc" != 0 ] && [ "$(grep -c '^REMIS' "$T/tournee_b.out")" = 1 ]
verif mode_b_sans_pq_refuse $? "$(grep -i 'refus\|post-quantique\|age' "$T/b2.out" | tail -n 1 | cut -c1-90)"

# 9. Diagnostic : rien de ce qui identifie un client, un compte ou un fichier.
"$A" diagnostic --journal-sshd "$T/sshd.log" > "$T/diagnostic.txt" 2>&1; r=$?
fuite=""
for mot in dupont durand cabinet martin plan-entrepot contrat second.dwg age1pq AAAAC3NzaC1lZDI1NTE5 AGE-SECRET 127.0.0.1; do
    grep -q -- "$mot" "$T/diagnostic.txt" && fuite="$fuite $mot"
done
[ "$r" = 0 ] && [ -z "$fuite" ] && grep -q '^Comptes       4' "$T/diagnostic.txt" && grep -q 'compte-1' "$T/diagnostic.txt"
verif diagnostic_sans_secret $? "fuites :${fuite:- aucune} ; $(grep '^Refus\|authentification refusée' "$T/diagnostic.txt" | tr '\n' ' ' | cut -c1-80)"

# 10. Autocontrôle complet : droits des espaces et des boîtes, journal.
"$A" verifier --sans-fermer > "$T/verifier2.out" 2>&1
! grep -q '^CRITIQUE' "$T/verifier2.out"
verif verifier_sans_critique $? "$(grep -E '^(OK|AVERT|CRITIQUE) +(droits|journal)' "$T/verifier2.out" | tr '\n' ' ' | cut -c1-160)"

# 11. Enfermement d'une vraie session (lot 1.3, contrôle 6 du doc 10) : pendant qu'une session SFTP de dupont reste
# ouverte, le processus plisur-sftp de dupont porte no_new_privs et exactement trois filtres seccomp de plus que son
# parent sshd (garde x32, liste de refus, clone3 sans effet ; Docker et sshd posent les leurs avant). Landlock ne s'affiche pas dans
# /proc ; une session ouverte prouve qu'il a été posé, sinon plisur-sftp refuse (tests du crate plisur_serveur :
# accès hors espace refusé par le noyau, execve et socket tuent le processus).
mkfifo "$T/attente"
# shellcheck disable=SC2086
sftp -b "$T/attente" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/attente.out" 2>&1 &
exec 9> "$T/attente"
p=""; for _ in 1 2 3 4 5 6 7 8 9 10; do p=$(pgrep -u dupont -x plisur-sftp | head -n 1); [ -n "$p" ] && break; sleep 0.5; done
champ() { sed -n "s/^$2:[[:space:]]*//p" "/proc/$1/status"; }
nnp=""; f=""; fp=""
if [ -n "$p" ]; then pp=$(champ "$p" PPid); nnp=$(champ "$p" NoNewPrivs); f=$(champ "$p" Seccomp_filters); fp=$(champ "$pp" Seccomp_filters); fi
echo "pwd" >&9; echo "bye" >&9; exec 9>&-; wait
[ "$nnp" = 1 ] && [ -n "$f" ] && [ -n "$fp" ] && [ "$f" = "$((fp + 3))" ] && grep -q '^Remote working directory: /' "$T/attente.out"
verif enfermement_session $? "no_new_privs ${nnp:-?}, filtres seccomp ${f:-?} (parent sshd ${fp:-?}), session : $(grep -m1 '^Remote' "$T/attente.out")"

# 12. Horloge fausse (ticket #35, doc 19 § 3) : une remise sous une horloge en avance d'un an, puis une autre sous une
# horloge en retard d'un an (libfaketime, pour les seuls programmes lancés ici). Rien n'est refusé à cause de l'heure ;
# verifier le dit, avec l'écart, et rien n'est critique.
LF=$(find /usr/lib -name libfaketime.so.1 -path '*faketime*' 2> /dev/null | head -n 1)
decale() { d=$1; shift; env LD_PRELOAD="$LF" FAKETIME="$d" FAKETIME_DONT_FAKE_MONOTONIC=1 "$@"; }
"$A" relation ajouter dupont cabinet > /dev/null # retirée au § 7
deposer() {
    printf 'put %s /envoyer/cabinet/%s\nbye\n' "$T/plan.dwg" "$1" > "$T/lot_h"
    # shellcheck disable=SC2086
    sftp -b "$T/lot_h" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1
}
deposer horloge-en-avance.dwg
en plisur-facteur env LD_PRELOAD="$LF" FAKETIME=+365d FAKETIME_DONT_FAKE_MONOTONIC=1 "$F" tournee > "$T/tournee_h1.out" 2>&1
r=$?; h=$(tail -n 1 "$J" | cut -d' ' -f2); maintenant=$(date +%s)
[ -n "$LF" ] && [ "$r" = 0 ] && grep -q '^BILAN    1 remis' "$T/tournee_h1.out" && [ "$h" -gt $((maintenant + 300 * 86400)) ]
verif horloge_en_avance_remise $? "remis ; maillon daté du $(date -u -d "@$h" +%F 2> /dev/null)"
"$A" verifier --sans-fermer > "$T/verifier_h1.out" 2>&1
grep -Eq '^AVERT +horloge +l.heure a recul' "$T/verifier_h1.out" && grep -Eq '^OK +journal +journal intact' "$T/verifier_h1.out" \
    && ! grep -q '^CRITIQUE' "$T/verifier_h1.out"
verif horloge_recul_signale $? "$(grep -E '^AVERT +horloge' "$T/verifier_h1.out" | head -n 1 | cut -c1-110)"
deposer horloge-en-retard.dwg
en plisur-facteur env LD_PRELOAD="$LF" FAKETIME=-365d FAKETIME_DONT_FAKE_MONOTONIC=1 "$F" tournee > "$T/tournee_h2.out" 2>&1
r=$?
"$A" journal verifier > "$T/journal_h.out" 2>&1
j=$?
[ "$r" = 0 ] && grep -q '^BILAN    1 remis' "$T/tournee_h2.out" && [ "$j" = 0 ] && grep -q 'recul(s) de l.heure' "$T/journal_h.out"
verif horloge_en_retard_journal_intact $? "$(grep '^BILAN' "$T/journal_h.out" | cut -c1-110)"
decale -365d "$A" verifier --sans-fermer > "$T/verifier_h2.out" 2>&1
grep -Eq '^AVERT +horloge +heure du serveur : .*antérieure' "$T/verifier_h2.out" \
    && grep -Eq '^AVERT +horloge +le journal montre 1 recul' "$T/verifier_h2.out" && ! grep -q '^CRITIQUE' "$T/verifier_h2.out"
r=$?
verif horloge_ancienne_signalee_sans_critique $r "$(grep -E '^AVERT +horloge +heure' "$T/verifier_h2.out" | cut -c1-110)"
# En cas d'échec, le bulletin entier (sans secret) pour comprendre.
[ "$r" = 0 ] || grep -E '^(CRITIQUE|AVERT|ECHEC)' "$T/verifier_h2.out" | cut -c1-160 | sed 's/^/  bulletin : /'

# 13. Mise à jour d'un serveur d'une version précédente (ticket #32) : le compte « ancien » est remis au format d'avant
# le lot 1.6 (espace 0700 et boîtes sans setgid, au groupe des comptes) ; son dépôt reste bloqué, plisur-admin migrer
# le débloque sans rien effacer, puis ne trouve plus rien à faire.
ssh-keygen -q -t ed25519 -N '' -f "$T/ancien"
"$A" compte creer ancien --cle-ssh "$T/ancien.pub" > /dev/null
"$A" relation ajouter ancien cabinet > /dev/null
for p in "$C/ancien" "$C/ancien/sortie" "$C/ancien/entree" "$C/ancien/accuses" "$C/ancien/sortie/cabinet"; do
    chgrp plisur-comptes "$p" && chmod 0770 "$p"
done
chmod 0700 "$C/ancien"
head -c 50000 /dev/urandom > "$T/ancien.bin"
printf 'put %s /envoyer/cabinet/ancien.bin\nbye\n' "$T/ancien.bin" > "$T/lot_ancien"
# shellcheck disable=SC2086
sftp -b "$T/lot_ancien" -i "$T/ancien" $O ancien@127.0.0.1 > "$T/depot_ancien.out" 2>&1
r=$?
en plisur-facteur "$F" tournee > "$T/tournee_a1.out" 2>&1
[ "$r" = 0 ] && ! grep -q '^BILAN    1 remis' "$T/tournee_a1.out" && ls "$C/ancien/sortie/cabinet" | grep -q .
verif ancien_format_depot_bloque $? "dépôt fait, $(grep '^BILAN' "$T/tournee_a1.out" | cut -c1-70)"
"$A" migrer > "$T/migrer1.out" 2>&1
r=$?
[ "$r" = 0 ] && grep -q 'ancien : droits 0700 → 0710' "$T/migrer1.out" && grep -q 'dépôt(s) en attente rendus lisibles' "$T/migrer1.out" \
    && [ "$(stat -c '%a %G' "$C/ancien/sortie/cabinet")" = '2770 plisur-facteur' ]
verif migrer_ancien_format $? "$(grep -c '^OK' "$T/migrer1.out") changement(s), code $r"
en plisur-facteur "$F" tournee > "$T/tournee_a2.out" 2>&1
grep -q '^BILAN    1 remis' "$T/tournee_a2.out"
verif depot_debloque_remis $? "$(grep '^BILAN' "$T/tournee_a2.out" | cut -c1-70)"
"$A" migrer > "$T/migrer2.out" 2>&1
r=$?
"$A" verifier --sans-fermer > "$T/verifier_m.out" 2>&1
[ "$r" = 0 ] && grep -q 'rien à migrer' "$T/migrer2.out" && ! grep -q '^CRITIQUE' "$T/verifier_m.out"
verif migrer_rien_a_refaire $? "$(head -n 1 "$T/migrer2.out" | cut -c1-90)"


# 14. Accusés hybrides et rotation de la clé (ticket #34) : l'accusé du § 4 porte les deux signatures ; après
# plisur-admin facteur rotation, il reste vérifiable avec l'ancienne clé publique, le dépôt suivant est signé par la
# nouvelle, et le journal concorde de bout en bout.
grep -q '^signature-ed25519: ' "$T/accuse.txt" && grep -q '^signature-mldsa65: ' "$T/accuse.txt" && grep -q 'hybride' "$T/accuse.out"
verif accuse_hybride $? "$(wc -c < "$T/accuse.txt") octets, Ed25519 + ML-DSA-65"
avant=$(cat /etc/plisur/facteur/cle_accuses.pub)
"$A" facteur rotation > "$T/rotation.out" 2>&1
r=$?; k=$(stat -c '%a %U' /etc/plisur/facteur/cle_accuses); n=$(find /etc/plisur/facteur/anciennes -name '*.pub' | wc -l)
en dupont "$A" accuse verifier "$T/accuse.txt" > "$T/accuse_r.out" 2>&1
a=$?
[ "$r" = 0 ] && [ "$k" = '400 plisur-facteur' ] && [ "$n" = 1 ] && [ "$(cat /etc/plisur/facteur/cle_accuses.pub)" != "$avant" ] \
    && [ "$a" = 0 ] && grep -q 'remplacée depuis' "$T/accuse_r.out"
verif rotation_cle_accuses $? "clé $k, $n ancienne(s) ; accusé d'avant encore vérifié"
head -c 20000 /dev/urandom > "$T/apres.bin"
printf 'put %s /envoyer/cabinet/apres-rotation.bin\nbye\n' "$T/apres.bin" > "$T/lot_apres"
# shellcheck disable=SC2086
sftp -b "$T/lot_apres" -i "$T/dupont" $O dupont@127.0.0.1 > "$T/depot_apres.out" 2>&1
en plisur-facteur "$F" tournee > "$T/tournee_r.out" 2>&1
ID2=$(sed -n 's/^REMIS    \([0-9a-f]\{32\}\) .*/\1/p' "$T/tournee_r.out")
cp "$C/dupont/accuses/$ID2.accuse" "$T/accuse2.txt" 2> /dev/null && chmod 0644 "$T/accuse2.txt"
en dupont "$A" accuse verifier "$T/accuse2.txt" > "$T/accuse2.out" 2>&1
a=$?
"$A" journal verifier > "$T/journal_r.out" 2>&1
j=$?
[ -n "$ID2" ] && [ "$a" = 0 ] && grep -q 'hybride' "$T/accuse2.out" && ! grep -q 'remplacée' "$T/accuse2.out" && [ "$j" = 0 ]
verif apres_rotation_tout_concorde $? "$(grep '^BILAN' "$T/journal_r.out" | cut -c1-110)"

# EXG-30 : plisur-sftp tué net en plein dépôt (rien n'a pu être nettoyé) : le reste est gardé tant qu'il est récent,
# puis le facteur le balaie.
head -c 30000000 /dev/urandom > "$T/long.bin"
printf 'put %s /envoyer/cabinet/long.bin\nbye\n' "$T/long.bin" > "$T/lot_long"
# shellcheck disable=SC2086
sftp -l 4000 -b "$T/lot_long" -i "$T/dupont" $O dupont@127.0.0.1 > /dev/null 2>&1 &
sleep 3
for p in /proc/[0-9]*; do [ "$(cat "$p/comm" 2> /dev/null)" = plisur-sftp ] && kill -9 "${p#/proc/}"; done
wait
P=$(find $C/dupont/sortie/cabinet -name '*.age.partiel' | head -n 1)
en plisur-facteur "$F" tournee > "$T/tournee_p1.out" 2>&1
[ -n "$P" ] && [ -f "$P" ] && ! grep -q '^BALAYE' "$T/tournee_p1.out"
verif depot_interrompu_garde_s_il_est_recent $? "$(basename "${P:-aucun reste}") gardé ($(stat -c %s "$P" 2> /dev/null) octets)"
touch -d '2 hours ago' "$P"
en plisur-facteur "$F" tournee > "$T/tournee_p2.out" 2>&1
r=$?; [ "$r" = 0 ] && [ ! -e "$P" ] && grep -q '^BALAYE .*dépôt interrompu' "$T/tournee_p2.out"
verif depot_interrompu_balaye $? "$(grep '^BALAYE' "$T/tournee_p2.out" | cut -c1-90)"
