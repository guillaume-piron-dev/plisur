#!/bin/sh
# Le client `plisur` statique (musl) sur des systèmes d'avant OpenSSH 10, contre le serveur Plisur en conteneur
# (cargo xtask conteneur). Le binaire est dans /b/plisur-musl ; les « postes » (dossiers du client) dans /p.
#
#   poste <nom>                              crée l'identité, écrit /p/<nom>/{cle_ssh.pub,carte,age.pub,systeme}
#   verifier_contacts <moi> <contact>…       ajoute les cartes et les vérifie par le numéro de sécurité
#   envoyer <nom> <hôte> <empreinte>         envoie un fichier à bureau, écrit son empreinte dans /p/<nom>/sha256
#   recevoir <hôte> <empreinte> <nom>…       bureau reçoit, vérifie et ouvre ; compare aux empreintes des envois
#
# Les systèmes n'ont que leur shell : POSIX, BusyBox compris. Chaque vérification écrit « VERIF <nom> OK|ECHEC … ».
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }
C=/b/plisur-musl
systeme() { . /etc/os-release && echo "$ID $VERSION_ID"; }

case "$1" in
poste)
    n=$2
    $C --dossier "/p/$n" identite creer --nom "$n" > /dev/null || exit 1
    $C --dossier "/p/$n" identite cle-ssh > "/p/$n/cle_ssh.pub" || exit 1
    $C --dossier "/p/$n" identite carte > "/p/$n/carte" || exit 1
    grep -E '^(age|recuperation): ' "/p/$n/carte" | cut -d' ' -f2 > "/p/$n/age.pub"
    systeme > "/p/$n/systeme"
    chmod 0644 "/p/$n/cle_ssh.pub" "/p/$n/carte" "/p/$n/age.pub" "/p/$n/systeme"
    ;;
verifier_contacts)
    moi=$2
    shift 2
    for c in "$@"; do
        $C --dossier "/p/$moi" contact ajouter "/p/$c/carte" > /dev/null || exit 1
        # Le numéro seul : sans la ligne d'en-tête, qui contient le nom (et ses chiffres).
        num=$($C --dossier "/p/$moi" contact numero "$c" | sed '1d;/^Comparez/,$d' | tr -cd '0-9')
        $C --dossier "/p/$moi" contact verifier "$c" "$num" > /dev/null || exit 1
    done
    ;;
envoyer)
    n=$2
    T=$(mktemp -d)
    head -c 3000000 /dev/urandom > "$T/releve_$n.bin"
    sha256sum "$T/releve_$n.bin" | cut -d' ' -f1 > "/p/$n/sha256"
    $C --dossier "/p/$n" serveur choisir "$3" 22 "$n" "$4" > /dev/null
    $C --dossier "/p/$n" envoyer bureau "$T/releve_$n.bin" --vers-serveur bureau > "$T/envoi.out" 2>&1
    r=$?
    [ "$r" = 0 ] && grep -q 'manifeste signé déposé : envoi complet' "$T/envoi.out"
    verif "client_statique_$(systeme | tr ' .' '__')" $? "$(systeme) : $(head -c 70 "$T/envoi.out")"
    ;;
recevoir)
    h=$2
    e=$3
    shift 3
    T=$(mktemp -d)
    $C --dossier /p/bureau serveur choisir "$h" 22 bureau "$e" > /dev/null
    $C --dossier /p/bureau recevoir --vers "$T/arrivee" > "$T/recevoir.out" 2>&1
    r=$?
    ok=0
    for n in "$@"; do
        s=$(sha256sum "$T/arrivee/releve_$n.bin" 2> /dev/null | cut -d' ' -f1)
        [ -n "$s" ] && [ "$s" = "$(cat "/p/$n/sha256")" ] && ok=$((ok + 1))
    done
    [ "$r" = 0 ] && [ "$ok" = "$#" ] && [ "$(grep -c '^OUVERT' "$T/recevoir.out")" = "$#" ]
    verif reception_des_systemes_anciens $? "$(systeme) : $ok fichier(s) sur $# identiques, signatures vérifiées"
    [ "$ok" = "$#" ] || cat "$T/recevoir.out"
    ;;
*)
    echo "usage : $0 poste|verifier_contacts|envoyer|recevoir …" >&2
    exit 2
    ;;
esac
