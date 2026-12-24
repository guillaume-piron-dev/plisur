#!/bin/sh
# Essai des certificats SSH de courte durée (EXG-24, doc 10 § 2) dans l'image du banc, sans réseau. Une autorité du
# cabinet (sa clé privée reste ici, comme sur un poste hors ligne) signe pour quelques minutes la clé du compte martin,
# dont la clé n'est pas autorisée autrement : accepté. Sans certificat, expiré, émis pour un autre compte ou signé par
# une autre autorité : refusé. Clé révoquée : refusée dès la connexion suivante, sans recharger OpenSSH. Un compte créé
# avec --certificat n'a aucune clé : il n'entre que par un certificat. `verifier` contrôle l'autorité et ses fichiers. Chaque tentative part d'une adresse de boucle locale différente (127.0.0.x).
# Prérequis, montés en lecture seule dans /b : plisur-admin, plisur-sftp, plisur-facteur et l'exemple age_essai.
set -u
verif() { if [ "$2" = 0 ]; then echo "VERIF $1 OK $3"; else echo "VERIF $1 ECHEC $3"; fi; }

A=/usr/local/sbin/plisur-admin
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -D -m 0755 /b/plisur-facteur /usr/libexec/plisur/plisur-facteur
T=$(mktemp -d)
chmod 0755 "$T"
for u in martin martin_autre durand cabinet ac ac_pirate; do ssh-keygen -q -t ed25519 -N '' -f "$T/$u"; done
ssh-keygen -q -t rsa -b 2048 -N '' -f "$T/ac_rsa"
/b/age_essai cle "$T/cabinet_age" "$T/cabinet_age.pub"
"$A" compte creer cabinet --cle-ssh "$T/cabinet.pub" --reception --destinataires "$T/cabinet_age.pub" > /dev/null
# La clé de martin n'est pas dans /etc/plisur/cles (une autre y est) : il n'entre que par un certificat.
"$A" compte creer martin --cle-ssh "$T/martin_autre.pub" > /dev/null
"$A" relation ajouter martin cabinet > /dev/null
"$A" facteur preparer > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -E "$T/sshd.log"
sleep 1
printf 'bonjour\n' > "$T/f.txt"
n=1
# signer <nom> <autorité> <principal> <validité> : certificat de la clé de martin, rangé sous un nom à part (sinon
# ssh le prendrait de lui-même à côté de la clé).
signer() {
    ssh-keygen -q -s "$T/$2" -I "martin@poste" -n "$3" -V "$4" "$T/martin.pub" 2> "$T/signer_$1.err"
    mv "$T/martin-cert.pub" "$T/cert_$1.pub"
}
# depot <nom> [<certificat>] : dépôt de martin avec sa clé (et ce certificat), depuis une nouvelle adresse 127.0.0.<n>.
depot() {
    n=$((n + 1))
    printf 'put %s /envoyer/cabinet/%s.txt\nbye\n' "$T/f.txt" "$1" > "$T/lot_$1"
    set -- "$1" "${2:-}"
    if [ -n "$2" ]; then
        sftp -v -b "$T/lot_$1" -i "$T/martin" -o CertificateFile="$2" -o IdentitiesOnly=yes -o BatchMode=yes \
            -o ConnectTimeout=5 -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no \
            -o BindAddress="127.0.0.$n" martin@127.0.0.1 > "$T/$1.out" 2> "$T/$1.log"
    else
        sftp -v -b "$T/lot_$1" -i "$T/martin" -o IdentitiesOnly=yes -o BatchMode=yes \
            -o ConnectTimeout=5 -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no \
            -o BindAddress="127.0.0.$n" martin@127.0.0.1 > "$T/$1.out" 2> "$T/$1.log"
    fi
}

# durand_sftp <nom> [<certificat>] : dépôt de durand (compte à certificats seulement), depuis une nouvelle adresse.
durand_sftp() {
    n=$((n + 1))
    nom=$1
    printf 'put %s /envoyer/cabinet/%s.txt\nbye\n' "$T/f.txt" "$nom" > "$T/lot_$nom"
    if [ -n "${2:-}" ]; then set -- -o "CertificateFile=$2"; else set --; fi
    sftp -v -b "$T/lot_$nom" -i "$T/durand" "$@" -o IdentitiesOnly=yes -o BatchMode=yes \
        -o ConnectTimeout=5 -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no \
        -o BindAddress="127.0.0.$n" durand@127.0.0.1 > "$T/$nom.out" 2> "$T/$nom.log"
}

# 0. Un compte à certificats seulement, sans autorité installée : refusé, aucun utilisateur créé.
"$A" compte creer duval --certificat > "$T/duval.out" 2>&1
r=$?
[ "$r" != 0 ] && ! id duval > /dev/null 2>&1 && grep -q 'aucune autorité' "$T/duval.out"
verif certificats_seulement_sans_autorite_refuse $? "code $r ; $(head -n 1 "$T/duval.out" | cut -c1-80)"

# 1. Une clé d'autorité qui n'est pas Ed25519 est refusée, rien n'est installé.
"$A" autorite installer "$T/ac_rsa.pub" > "$T/rsa.out" 2>&1
r=$?
[ "$r" != 0 ] && [ ! -e /etc/plisur/autorite/ac.pub ] && grep -q 'ssh-ed25519' "$T/rsa.out"
verif autorite_rsa_refusee $? "code $r ; $(head -n 1 "$T/rsa.out" | cut -c1-90)"

# 2. L'autorité installée : configuration réécrite, validée et rechargée ; fichier des révocations créé.
"$A" autorite installer "$T/ac.pub" > "$T/installer.out" 2>&1
r=$?
sleep 1
[ "$r" = 0 ] && grep -qx '    TrustedUserCAKeys /etc/plisur/autorite/ac.pub' /etc/ssh/sshd_config \
    && grep -qx 'RevokedKeys /etc/plisur/autorite/revocations' /etc/ssh/sshd_config \
    && [ -f /etc/plisur/autorite/revocations ] && grep -q 'OpenSSH rechargé' "$T/installer.out"
verif autorite_installee $? "code $r ; $(grep -c '^OK' "$T/installer.out") étape(s)"

# 3. Certificat valide, émis pour martin : accepté, alors que sa clé seule ne l'est pas.
signer valide ac martin -1m:+10m
depot valide "$T/cert_valide.pub"
r=$?
[ "$r" = 0 ] && grep -q 'Server accepts key: .*ED25519-CERT' "$T/valide.log"
verif certificat_valide_accepte $? "accepté : $(grep -o 'ED25519-CERT SHA256:[^ ]*' "$T/valide.log" | head -n 1 | cut -c1-40)"

# 4. La même clé sans certificat : refusée.
depot sans
r=$?
[ "$r" != 0 ]
verif cle_seule_refusee $? "code $r ; $(grep -o 'Permission denied[^.]*' "$T/sans.log" | head -n 1)"

# 5. Certificat expiré : refusé.
signer expire ac martin 20200101:20200102
depot expire "$T/cert_expire.pub"
r=$?
[ "$r" != 0 ] && grep -qi 'expired\|not yet valid\|invalid' "$T/sshd.log"
verif certificat_expire_refuse $? "code $r ; $(grep -io 'certificate invalid: [a-z ]*' "$T/sshd.log" | head -n 1)"

# 6. Certificat émis pour un autre compte : refusé.
signer autre_compte ac cabinet -1m:+10m
depot autre_compte "$T/cert_autre_compte.pub"
r=$?
[ "$r" != 0 ] && grep -q 'principal' "$T/sshd.log"
verif autre_compte_refuse $? "code $r ; $(grep -o 'name is not a listed principal' "$T/sshd.log" | head -n 1)"

# 7. Certificat signé par une autre autorité : refusé.
signer pirate ac_pirate martin -1m:+10m
depot pirate "$T/cert_pirate.pub"
r=$?
[ "$r" != 0 ]
verif autre_autorite_refusee $? "code $r"

# 7 bis. Compte créé avec --certificat : fichier de clés vide ; avec un certificat valide il entre, sans il est refusé.
"$A" compte creer durand --certificat > "$T/durand_creer.out" 2>&1
r1=$?
"$A" relation ajouter durand cabinet > /dev/null 2>&1
ssh-keygen -q -s "$T/ac" -I "durand@poste" -n durand -V -1m:+10m "$T/durand.pub" 2> /dev/null
mv "$T/durand-cert.pub" "$T/cert_durand.pub"
durand_sftp durand_cert "$T/cert_durand.pub"
r2=$?
durand_sftp durand_sans
r3=$?
[ "$r1" = 0 ] && [ -f /etc/plisur/cles/durand ] && [ ! -s /etc/plisur/cles/durand ] \
    && grep -q "certificats de l'autorité seulement" "$T/durand_creer.out" && [ "$r2" = 0 ] && [ "$r3" != 0 ]
verif compte_certificats_seulement $? "créé ($r1), clés : $(wc -c < /etc/plisur/cles/durand 2> /dev/null) octet(s), avec certificat ($r2), sans ($r3)"

# 8. La clé de martin révoquée : son certificat encore valide est refusé dès la connexion suivante.
"$A" autorite revoquer "$T/martin.pub" > "$T/revoquer.out" 2>&1
r1=$?
depot revoque "$T/cert_valide.pub"
r=$?
[ "$r1" = 0 ] && [ "$r" != 0 ] && grep -qi 'revoked' "$T/sshd.log"
verif cle_revoquee_refusee $? "révoquée ($r1), dépôt refusé ($r) ; $(grep -io 'key [A-Z0-9-]* [^ ]* revoked[^,]*' "$T/sshd.log" | head -n 1 | cut -c1-60)"

# 9. On révoque une clé, pas un certificat : refus qui l'explique.
"$A" autorite revoquer "$T/cert_valide.pub" > "$T/revoquer_cert.out" 2>&1
r=$?
[ "$r" != 0 ] && grep -q 'certificat' "$T/revoquer_cert.out"
verif revocation_de_certificat_expliquee $? "code $r ; $(head -n 1 "$T/revoquer_cert.out" | cut -c1-80)"

# 10. verifier contrôle l'autorité : en place ; modifiable par tous, critique.
"$A" verifier --sans-fermer > "$T/verifier1.out" 2>&1
chmod 0666 /etc/plisur/autorite/ac.pub
"$A" verifier --sans-fermer > "$T/verifier2.out" 2>&1
chmod 0644 /etc/plisur/autorite/ac.pub
grep -Eq '^OK +openssh +autorité des certificats en place, 1 clé\(s\) révoquée\(s\)' "$T/verifier1.out" \
    && grep -Eq '^OK +openssh +revokedkeys /etc/plisur/autorite/revocations' "$T/verifier1.out" \
    && ! grep -q '^CRITIQUE' "$T/verifier1.out" \
    && grep -Eq '^CRITIQUE +openssh +/etc/plisur/autorite/ac.pub : modifiable' "$T/verifier2.out"
verif verifier_controle_autorite $? "$(grep -E '^OK +openssh +autorité' "$T/verifier1.out" | cut -c1-90)"
