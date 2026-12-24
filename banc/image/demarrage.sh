#!/bin/sh
# Démarrage du banc Plisur (lot 1.1), en root dans le conteneur.
set -eu
CLES=/banc/cles   # banc/cles_essai, monté en lecture seule

install -d -m 0755 /run/sshd /etc/plisur /etc/plisur/cles

# Clé d'hôte fournie par banc.ps1 : les clients l'épinglent (StrictHostKeyChecking yes), pas de « accept-new ».
install -m 0600 -o root -g root "$CLES/hote_ed25519" /etc/ssh/ssh_host_ed25519_key
install -m 0644 -o root -g root "$CLES/hote_ed25519.pub" /etc/ssh/ssh_host_ed25519_key.pub

# Clés publiques recopiées en root:root 0644 : StrictModes refuserait les droits du montage Windows.
for u in essai_alice essai_bob essai_refus essai_nologin; do
    install -m 0644 -o root -g root "$CLES/$u.pub" "/etc/plisur/cles/$u"
done

if [ -x /usr/libexec/plisur/plisur-sftp ]; then
    COMMANDE=/usr/libexec/plisur/plisur-sftp
    CHROOT="ChrootDirectory none"
else
    COMMANDE="internal-sftp -l VERBOSE"
    CHROOT="ChrootDirectory /srv/banc/%u"
fi
sed -e "s#@COMMANDE@#$COMMANDE#" -e "s#@CHROOT@#$CHROOT#" \
    /usr/local/share/plisur-banc/sshd_config.modele > /etc/ssh/sshd_config
chmod 0644 /etc/ssh/sshd_config

/usr/sbin/sshd -t
echo "banc: $(sshd -V 2>&1 | head -n 1)"
echo "banc: clé d'hôte $(ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub)"
echo "banc: commande forcée « $COMMANDE »"
exec /usr/sbin/sshd -D -e
