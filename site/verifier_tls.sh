#!/bin/sh
# Contrôle le site en ligne (site/lisez_moi.md, « Après la mise en ligne ») : HTTP renvoyé vers HTTPS, HSTS, aucune clé
# d'autorité ECDSA P-256 dans la chaîne (Chrome refuse ces chaînes à partir du 15/03/2027), durée du certificat (200
# jours au plus depuis le 15/03/2026, 100 à partir du 15/03/2027, règles du CA/Browser Forum), security.txt présent et
# non expiré. Lecture seule : quatre requêtes vers le site, rien d'autre.
# Usage : sh site/verifier_tls.sh <domaine>
set -u
D=${1:?usage : verifier_tls.sh <domaine>}
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
echecs=0
ok() { echo "OK     $1"; }
ko() { echo "ÉCHEC  $1"; echecs=$((echecs + 1)); }
info() { echo "INFO   $1"; }

# 1. HTTP renvoie vers HTTPS.
loc=$(curl -s -o /dev/null -w '%{redirect_url}' --max-time 20 "http://$D/")
case "$loc" in https://*) ok "http:// renvoie vers $loc" ;; *) ko "http:// ne renvoie pas vers https:// ($loc)" ;; esac

# 2. HSTS : l'en-tête, ou un domaine de premier niveau préchargé en HSTS dans les navigateurs (.dev, .app, .page).
hsts=$(curl -sI --max-time 20 "https://$D/" | tr -d '\r' | grep -i '^strict-transport-security:' || true)
case "$D" in
    *.dev | *.app | *.page) ok "HSTS par le domaine de premier niveau (.${D##*.}, préchargé dans les navigateurs)" ;;
    *) if [ -n "$hsts" ]; then ok "$hsts"; else ko "pas d'en-tête HSTS (GitHub Pages ne permet pas d'en ajouter : voir lisez_moi)"; fi ;;
esac

# 3. La chaîne envoyée par le serveur : aucune autorité à clé ECDSA P-256.
openssl s_client -connect "$D:443" -servername "$D" -showcerts < /dev/null > "$T/chaine" 2> /dev/null
awk -v d="$T" '/BEGIN CERTIFICATE/ { n++; dedans = 1 } dedans { print > (d "/c" n ".pem") }
    /END CERTIFICATE/ { dedans = 0; close(d "/c" n ".pem") }' "$T/chaine"
n=$(find "$T" -name "c*.pem" | wc -l)
if [ "$n" -lt 1 ] || ! openssl x509 -in "$T/c1.pem" -noout 2> /dev/null; then
    ko "aucun certificat lisible reçu de $D:443"
    exit 1
fi
i=1
while [ "$i" -le "$n" ]; do
    c="$T/c$i.pem"
    sujet=$(openssl x509 -in "$c" -noout -subject | sed 's/^subject=//')
    cle=$(openssl x509 -in "$c" -noout -text | grep -E 'Public Key Algorithm|ASN1 OID|NIST CURVE|Public-Key:' | tr -s ' ' | tr '\n' ' ')
    if [ "$i" -gt 1 ] && echo "$cle" | grep -qE 'prime256v1|P-256'; then
        ko "autorité à clé ECDSA P-256 : $sujet ($cle) ; Chrome la refusera à partir du 15/03/2027"
    else
        info "certificat $i : $sujet ; $cle"
    fi
    i=$((i + 1))
done
racine=$(openssl x509 -in "$T/c$n.pem" -noout -issuer | sed 's/^issuer=//')
info "racine (non envoyée, à vérifier une fois : sa clé ne doit pas être ECDSA P-256) : $racine"

# 4. La durée du certificat du site.
debut=$(date -d "$(openssl x509 -in "$T/c1.pem" -noout -startdate | cut -d= -f2)" +%s)
fin=$(date -d "$(openssl x509 -in "$T/c1.pem" -noout -enddate | cut -d= -f2)" +%s)
jours=$(( (fin - debut) / 86400 ))
max=200
[ "$debut" -ge "$(date -d 2027-03-15 +%s)" ] && max=100
if [ "$jours" -le "$max" ]; then ok "certificat de $jours jours (au plus $max)"; else ko "certificat de $jours jours (au plus $max)"; fi
reste=$(( (fin - $(date +%s)) / 86400 ))
if [ "$reste" -ge 14 ]; then ok "expire dans $reste jours"; else ko "expire dans $reste jours : le renouvellement automatique a-t-il échoué ?"; fi

# 5. security.txt (RFC 9116) présent et non expiré.
st=$(curl -s --max-time 20 "https://$D/.well-known/security.txt")
exp=$(echo "$st" | sed -n 's/^Expires: //p' | head -n 1)
if [ -n "$exp" ] && [ "$(date -d "$exp" +%s 2> /dev/null || echo 0)" -gt "$(date +%s)" ]; then
    ok "security.txt présent, expire le $exp"
else
    ko "security.txt absent ou expiré"
fi

echo "$echecs échec(s)"
[ "$echecs" -eq 0 ]
