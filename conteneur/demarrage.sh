#!/bin/sh
# Démarrage du serveur Plisur en conteneur (conteneur/Dockerfile). Au premier démarrage, les clés naissent ici, dans
# les volumes de ce serveur, jamais dans l'image. Puis : OpenSSH, le facteur chaque minute sous son propre UID,
# l'autocontrôle (verifier) chaque heure, les durées de conservation au premier tour puis chaque jour (sans systemd,
# rien d'autre ne les appliquerait). Arrêt propre sur SIGTERM (docker stop).
set -eu
if [ ! -e /etc/ssh/ssh_host_ed25519_key ]; then
    ssh-keygen -q -t ed25519 -N '' -C "plisur $(hostname)" -f /etc/ssh/ssh_host_ed25519_key
    echo "plisur : clé d'hôte SSH créée pour ce serveur"
fi
if [ ! -e /etc/plisur/facteur/cle_accuses ]; then
    plisur-admin facteur preparer
fi
# Un conteneur neuf (image mise à jour, guide de l'administrateur § 11) n'a pas les utilisateurs des comptes :
# /etc/passwd est dans l'image, pas dans un volume. migrer les recrée, chacun avec l'UID de son espace, et met le reste
# au format de cette version, sans rien effacer.
plisur-admin migrer || echo "plisur : migrer n'a pas tout fait (ci-dessus) : docker exec <conteneur> plisur-admin migrer"
install -d -m 0755 /run/sshd /run/plisur
# Pour plisur-admin ssh installer : ici, c'est cette boucle qui lance verifier chaque heure (pas de systemd).
echo "$$" > /run/plisur/demarrage_conteneur
/usr/sbin/sshd -D -e &
SSHD=$!
# Dérogation D9 déclarée (plisur-admin derogation activer) : sa seconde instance, sur son port (à publier aussi).
if [ -e /etc/plisur/derogation.txt ] && [ -e /etc/ssh/sshd_config_plisur_compat ]; then
    /usr/sbin/sshd -e -f /etc/ssh/sshd_config_plisur_compat
    echo "plisur : dérogation D9 active : seconde instance démarrée, SANS post-quantique, comptes plisur-compat seulement"
fi
trap 'kill "$(cat /run/sshd-plisur-compat.pid 2> /dev/null)" 2> /dev/null; kill "$SSHD" 2> /dev/null; wait "$SSHD" 2> /dev/null; exit 0' TERM INT
echo "plisur : OpenSSH démarré, empreinte $(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2)"
echo "plisur : comptes avec « docker exec <conteneur> plisur-admin compte creer … », puis « plisur-admin ssh installer »"
minutes=0
# Au premier tour, comme plisur-conservation.timer (Persistent=true) : un conteneur relancé plus souvent qu'une
# fois par jour l'applique quand même.
jour=1439
while kill -0 "$SSHD" 2> /dev/null; do
    sleep 60 &
    wait $!
    setpriv --reuid=plisur-facteur --regid=plisur-facteur --init-groups \
        /usr/libexec/plisur/plisur-facteur tournee --cle /etc/plisur/facteur/cle_accuses || true
    minutes=$((minutes + 1))
    if [ "$minutes" -ge 60 ]; then
        minutes=0
        plisur-admin verifier || true
    fi
    jour=$((jour + 1))
    if [ "$jour" -ge 1440 ]; then
        jour=0
        (umask 0027 && setpriv --reuid=plisur-facteur --regid=plisur-facteur --init-groups \
            /usr/libexec/plisur/plisur-facteur conservation) || true
    fi
done
echo "plisur : OpenSSH s'est arrêté"
exit 1
