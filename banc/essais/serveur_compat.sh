#!/bin/sh
# Serveur Plisur des essais de compatibilité (lot 1.8, docs/17_compatibilite_clients.md). Configuration d'OpenSSH
# produite par plisur-admin (échange de clés post-quantique seulement), plisur-sftp enfermé, comptes dupont
# (déposant) et cabinet (destinataire ; sa clé age reste dans ce conteneur). Écrit dans /k ce qu'il faut aux clients
# (clé SSH d'essai de dupont, clé d'hôte, empreinte), puis fait tourner sshd au premier plan. Prérequis en lecture
# seule dans /b : plisur-admin, plisur-sftp, age_essai.
set -eu
A=/usr/local/sbin/plisur-admin
install -m 0755 /b/plisur-admin "$A"
install -D -m 0755 /b/plisur-sftp /usr/libexec/plisur/plisur-sftp
install -m 0755 /b/age_essai /usr/local/bin/age_essai
install -d -m 0700 /root/essai
age_essai cle /root/essai/cabinet_age /root/essai/cabinet_age.pub
ssh-keygen -q -t ed25519 -N '' -f /root/essai/cabinet -C cabinet
rm -f /k/dupont /k/dupont.pub /k/pret
ssh-keygen -q -t ed25519 -N '' -f /root/essai/dupont -C dupont-essai-compat
cp /root/essai/dupont /root/essai/dupont.pub /k/
# Clé d'essai jetable, lisible par l'utilisateur du conteneur client (qui la recopie en 0600 avant de s'en servir).
chmod 0644 /k/dupont /k/dupont.pub
"$A" compte creer cabinet --cle-ssh /root/essai/cabinet.pub --reception --destinataires /root/essai/cabinet_age.pub > /dev/null
"$A" compte creer dupont --cle-ssh /root/essai/dupont.pub > /dev/null
"$A" relation ajouter dupont cabinet > /dev/null
"$A" ssh generer > /etc/ssh/sshd_config
ssh-keygen -A > /dev/null
mkdir -p /run/sshd
/usr/sbin/sshd -t
cut -d' ' -f1,2 /etc/ssh/ssh_host_ed25519_key.pub > /k/cle_hote.pub
ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | cut -d' ' -f2 > /k/empreinte_hote
sshd -T | sed -n 's/^kexalgorithms //p' > /k/kex_serveur
touch /k/pret
exec /usr/sbin/sshd -D -e
