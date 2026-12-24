#!/bin/sh
# Sonde externe Plisur (EXG-27, doc 10 § 5), lancée chaque heure depuis une machine qui n'est pas le serveur (petite
# machine ou poste du cabinet) :
#   1. ce que le serveur annonce à tous (version, algorithmes), comparé à ce que Plisur règle (plisur serveur audit) ;
#   2. un aller-retour complet : un témoin chiffré pour une identité qui n'existe que sur la sonde, déposé, remis par le
#      facteur, reçu, vérifié et identique, avec son accusé signé ; la clé d'hôte épinglée est vérifiée au passage.
# Une alerte : une ligne « ALERTE », un message au journal système (logger, priorité crit) et le code de sortie 2.
#
# Usage : plisur-sonde <dossier d'envoi> <dossier de réception> <compte de réception> [délai de remise en s]
# Les deux dossiers sont des identités Plisur de la sonde (plisur identite creer), chacune avec son compte sur le
# serveur ; la carte de la seconde est un contact vérifié de la première. Le délai par défaut (900 s) laisse au facteur
# le temps de sa tournée. PLISUR : le client à employer (par défaut « plisur »).
set -u
USAGE="usage : plisur-sonde <dossier d envoi> <dossier de réception> <compte de réception> [délai en s]"
E=${1:?$USAGE}
R=${2:?$USAGE}
COMPTE=${3:?$USAGE}
DELAI=${4:-900}
PLISUR=${PLISUR:-plisur}
ALERTES=0
alerte() {
    ALERTES=$((ALERTES + 1))
    echo "ALERTE   $*"
    logger -t plisur-sonde -p user.crit -- "$*" 2> /dev/null || true
}
T=$(mktemp -d) || exit 2
trap 'rm -rf "$T"' EXIT

# 1. L'annonce du serveur.
if "$PLISUR" --dossier "$E" serveur audit > "$T/audit" 2>&1; then
    echo "OK       audit : $(grep -c '^OK' "$T/audit") point(s) conforme(s)"
else
    sed -n 's/^ALERTE *//p' "$T/audit" | while IFS= read -r l; do echo "ALERTE   audit : $l"; done
    alerte "audit du serveur : $(grep -c '^ALERTE' "$T/audit") écart(s), ou serveur injoignable : $(tail -n 1 "$T/audit")"
fi
# Le serveur compte une connexion fermée sans authentification ; laisser passer une seconde avant la suivante.
sleep 2

# 2. L'aller-retour.
NOM=$("$PLISUR" --dossier "$R" identite carte 2> /dev/null | sed -n 's/^nom: //p')
if [ -z "$NOM" ]; then
    alerte "identité de réception illisible dans $R"
else
    debut=$(date +%s)
    head -c 65536 /dev/urandom > "$T/temoin_$debut.bin"
    if "$PLISUR" --dossier "$E" envoyer "$NOM" "$T/temoin_$debut.bin" --vers-serveur "$COMPTE" > "$T/envoi" 2>&1; then
        ID=$(sed -n 's/^Envoi \([0-9a-f]\{32\}\) .*/\1/p' "$T/envoi" | head -n 1)
        recu=1
        while [ $(($(date +%s) - debut)) -lt "$DELAI" ]; do
            "$PLISUR" --dossier "$R" recevoir --vers "$T/arrivee" > "$T/reception" 2>&1 || true
            if [ -e "$T/arrivee/temoin_$debut.bin" ]; then
                recu=0
                break
            fi
            sleep 15
        done
        duree=$(($(date +%s) - debut))
        if [ "$recu" != 0 ]; then
            alerte "témoin $ID déposé mais pas reçu en $DELAI s (facteur arrêté ? $(tail -n 1 "$T/reception"))"
        elif ! cmp -s "$T/temoin_$debut.bin" "$T/arrivee/temoin_$debut.bin"; then
            alerte "témoin $ID reçu différent de l'envoi"
        else
            echo "OK       aller-retour : témoin $ID déposé, remis, reçu, signature vérifiée, identique, en $duree s"
            if "$PLISUR" --dossier "$E" accuses > "$T/accuses" 2>&1 && grep -q "^REMIS    envoi $ID " "$T/accuses"; then
                echo "OK       accusé signé du facteur vérifié pour le témoin"
            else
                alerte "témoin $ID remis sans accusé vérifiable : $(tail -n 1 "$T/accuses")"
            fi
        fi
    else
        # La cause est sur la première ligne (la dernière dit seulement comment reprendre l'envoi).
        alerte "dépôt du témoin impossible : $(head -n 1 "$T/envoi" | sed 's/^plisur : //')"
    fi
fi

# Les accusés des témoins passés ne servent plus : la sonde n'en garde qu'une semaine. De même pour les copies
# chiffrées des témoins reçus, que le client garde sans fin (ticket #51) : 64 Kio par heure, un demi-gigaoctet par an.
"$PLISUR" --dossier "$E" accuses ranger 7 > /dev/null 2>&1 || true
find "$R/recus/ouverts" -type f -mtime +7 -delete 2> /dev/null || true
if [ "$ALERTES" = 0 ]; then
    echo "BILAN    sonde : serveur conforme, aller-retour complet"
    exit 0
fi
echo "BILAN    sonde : $ALERTES alerte(s)"
exit 2
