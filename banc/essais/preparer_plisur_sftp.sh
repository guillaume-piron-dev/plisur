#!/bin/sh
# Banc avec plisur-sftp (workflow « Banc ») : crée, dans le conteneur serveur et en root, ce que plisur-admin
# créera en production. « dupont » est un compte déposant qui écrit à « cabinet ».
set -eu
CLES=/banc/cles
SHELL_PLISUR=/usr/libexec/plisur/plisur-sftp
install -d -m 0755 -o root -g root /srv/plisur/comptes
for u in dupont cabinet; do
    id "$u" >/dev/null 2>&1 || useradd --no-create-home --home-dir /nonexistent --shell "$SHELL_PLISUR" \
        --gid plisur-comptes "$u"
    usermod -p '*' "$u"
    install -m 0644 -o root -g root "$CLES/$u.pub" "/etc/plisur/cles/$u"
done
install -d -m 0755 -o root -g root /etc/plisur/comptes /etc/plisur/relations /etc/plisur/destinataires
# Les espaces, et la boîte de dupont vers cabinet que pose « plisur-admin relation ajouter » : plisur-sftp ne crée plus
# de dossier (Landlock, relecture du 23/12, M2). Créés par root, puis donnés du plus profond au plus haut : sans
# CAP_DAC_OVERRIDE, root n'entre plus dans un dossier qu'il a donné (constat C7). Conteneur neuf à chaque banc.
mkdir -p /srv/plisur/comptes/dupont/sortie/cabinet /srv/plisur/comptes/cabinet
for d in dupont/sortie/cabinet dupont/sortie dupont cabinet; do
    chmod 0700 "/srv/plisur/comptes/$d"
    chown "${d%%/*}:plisur-comptes" "/srv/plisur/comptes/$d"
done
printf 'reception = non\nplisur = non\ntaille_max_depot = 1048576\n' > /etc/plisur/comptes/dupont.txt
printf 'reception = oui\nplisur = oui\ntaille_max_depot = 1048576\n' > /etc/plisur/comptes/cabinet.txt
printf 'cabinet\n' > /etc/plisur/relations/dupont.txt
install -m 0644 -o root -g root "$CLES/cabinet_age.pub" /etc/plisur/destinataires/cabinet.txt
chmod 0644 /etc/plisur/comptes/*.txt /etc/plisur/relations/*.txt
echo "banc: comptes Plisur prêts ($(getent passwd dupont | cut -d: -f7))"
