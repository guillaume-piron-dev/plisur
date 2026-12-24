#!/bin/sh
# Signe une version de Plisur sur le poste de Guillaume (doc 18 § 3), sous WSL : les fichiers construits par
# l'intégration continue sont dans <dossier> (déjà téléchargés, attestations de provenance déjà vérifiées par
# preparer_version.ps1). Écrit, dans ce dossier :
#   SHA256SUMS et SHA256SUMS.asc   les empreintes de chaque fichier, signées ;
#   depot_apt/                     un dépôt apt (pool, Packages, Release, InRelease et Release.gpg signés) ;
#                                  preparer_version.ps1 l'ajoute à la version, le workflow du site le met en ligne ;
#   cle_publique_versions.asc      la clé publique, pour vérifier.
# Rien de secret n'est écrit. La phrase de passe est demandée par GnuPG.
#
# Usage : sh publication/signer_version.sh <dossier> [empreinte de la clé]
set -eu
D=${1:?usage : signer_version.sh <dossier> [empreinte de la clé]}
NOM="Plisur - signature des versions"
CLE=${2:-$(gpg --list-secret-keys --with-colons -- "=$NOM" | awk -F: '/^fpr:/ { print $10; exit }')}
[ -n "$CLE" ] || { echo "aucune clé « $NOM » : sh publication/creer_cle.sh d'abord" >&2; exit 1; }
cd "$D"
[ -n "$(find . -maxdepth 1 -name '*.deb' -print -quit)" ] || { echo "aucun .deb dans $D : est-ce le bon dossier ?" >&2; exit 1; }

# 1. Les empreintes de tout ce qui est publié, signées.
rm -f SHA256SUMS SHA256SUMS.asc
find . -maxdepth 1 -type f ! -name 'SHA256SUMS*' ! -name 'cle_publique_versions.asc' ! -name 'depot_apt.tar.gz' -printf '%f\n' | LC_ALL=C sort \
    | xargs -d '\n' sha256sum -- > SHA256SUMS
gpg --local-user "$CLE" --armor --detach-sign --output SHA256SUMS.asc SHA256SUMS
gpg --armor --export -- "$CLE" > cle_publique_versions.asc

# 2. Le dépôt apt : les .deb, leur index, le Release signé (InRelease, et Release.gpg pour les apt anciens).
rm -rf depot_apt
mkdir -p depot_apt/pool/main depot_apt/dists/stable/main/binary-amd64
cp -- *.deb depot_apt/pool/main/
(cd depot_apt && apt-ftparchive packages pool/main > dists/stable/main/binary-amd64/Packages)
gzip -9n --keep depot_apt/dists/stable/main/binary-amd64/Packages
apt-ftparchive -o APT::FTPArchive::Release::Origin=Plisur -o APT::FTPArchive::Release::Label=Plisur \
    -o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures=amd64 -o APT::FTPArchive::Release::Components=main \
    -o "APT::FTPArchive::Release::Description=Plisur, transfert de fichiers post-quantique" \
    release depot_apt/dists/stable > depot_apt/dists/stable/Release
gpg --local-user "$CLE" --clearsign --output depot_apt/dists/stable/InRelease depot_apt/dists/stable/Release
gpg --local-user "$CLE" --armor --detach-sign --output depot_apt/dists/stable/Release.gpg depot_apt/dists/stable/Release
cp cle_publique_versions.asc depot_apt/plisur.asc

# 3. Vérifié avant de rendre la main.
gpg --verify SHA256SUMS.asc SHA256SUMS
gpg --verify depot_apt/dists/stable/InRelease
sha256sum --check --quiet SHA256SUMS
echo "Signé avec $CLE : SHA256SUMS.asc, depot_apt/ ; tout vérifié."
