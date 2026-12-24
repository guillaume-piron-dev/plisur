#!/bin/sh
# Crée, une fois, la clé qui signe les versions de Plisur (doc 18 § 3), sur le poste de Guillaume et nulle part
# ailleurs : sous WSL, dans son trousseau GnuPG. La phrase de passe est demandée par GnuPG lui-même, jamais écrite
# ici. La clé publique est écrite dans cle_publique_versions.asc, à publier avec chaque version et sur le site.
#
# Usage : sh publication/creer_cle.sh [nom de la clé]
set -eu
NOM=${1:-Plisur - signature des versions}
if gpg --list-secret-keys --with-colons -- "=$NOM" > /dev/null 2>&1; then
    echo "Une clé « $NOM » existe déjà : rien de créé." >&2
    gpg --list-secret-keys --keyid-format long -- "=$NOM" >&2
    exit 1
fi
# Ed25519, pour signer seulement, deux ans (se prolonge : gpg --quick-set-expire <empreinte> 2y).
gpg --quick-generate-key -- "$NOM" ed25519 sign 2y
EMPREINTE=$(gpg --list-secret-keys --with-colons -- "=$NOM" | awk -F: '/^fpr:/ { print $10; exit }')
ICI=$(cd "$(dirname "$0")" && pwd)
gpg --armor --export -- "$EMPREINTE" > "$ICI/cle_publique_versions.asc"
echo
echo "Clé créée. Empreinte : $EMPREINTE"
echo "Clé publique : $ICI/cle_publique_versions.asc (à publier : dépôt, site, annonce de version)."
echo "Certificat de révocation, créé par GnuPG : ~/.gnupg/openpgp-revocs.d/$EMPREINTE.rev"
echo "Sauvegarde : copier la clé secrète sur un support hors ligne (gpg --armor --export-secret-keys $EMPREINTE),"
echo "et le certificat de révocation ailleurs encore. Sans elle, plus de version signée de cette clé."
