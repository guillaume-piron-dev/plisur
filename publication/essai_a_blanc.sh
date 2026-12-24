#!/bin/sh
# Essai à blanc de la signature d'une version (#22), sans la clé de Guillaume.
#
#   sh publication/essai_a_blanc.sh <dossier des fichiers d'une version> [<dossier où copier le dépôt apt signé>]
#
# Une clé jetable, dans un GNUPGHOME temporaire effacé à la fin, signe une copie des fichiers avec signer_version.sh tel
# quel. Puis tout est vérifié comme le ferait quelqu'un qui télécharge, avec la clé publique seule : SHA256SUMS.asc et
# InRelease par gpgv, les empreintes, et la vérification du workflow du site (pages.yml : signature valide de
# l'empreinte attendue). Deux falsifications doivent être refusées : un octet changé dans un paquet, un octet changé
# dans InRelease. Le dossier donné n'est pas modifié. Le dépôt apt signé peut être copié pour un essai d'installation
# par apt (publication/lisez_moi.md).
set -eu
SRC=${1:?usage : essai_a_blanc.sh <dossier de la version> [<dossier du dépôt apt>]}
COPIE=${2:-}
ICI=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
export GNUPGHOME="$T/gnupg"
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-gen-key "Plisur - signature des versions" ed25519 sign 1d
EMPREINTE=$(gpg --list-secret-keys --with-colons | awk -F: '/^fpr:/ { print $10; exit }')
echo "clé jetable : $EMPREINTE (effacée à la fin)"
mkdir "$T/version"
for f in "$SRC"/*.deb "$SRC"/*.rpm; do [ -f "$f" ] && cp -- "$f" "$T/version/"; done

echo "== signer_version.sh"
sh "$ICI/signer_version.sh" "$T/version" "$EMPREINTE"

echo "== comme quelqu'un qui télécharge : la clé publique seule"
gpg --dearmor < "$T/version/cle_publique_versions.asc" > "$T/cle.gpg"
gpgv --quiet --keyring "$T/cle.gpg" "$T/version/SHA256SUMS.asc" "$T/version/SHA256SUMS"
gpgv --quiet --keyring "$T/cle.gpg" "$T/version/depot_apt/dists/stable/InRelease"
(cd "$T/version" && sha256sum --check --quiet SHA256SUMS)
echo "OK SHA256SUMS.asc, InRelease et empreintes"

echo "== comme le workflow du site (pages.yml)"
mkdir -m 700 "$T/site"
GNUPGHOME="$T/site" gpg --batch --quiet --import "$T/version/depot_apt/plisur.asc"
etat=$(GNUPGHOME="$T/site" gpg --batch --status-fd 1 --verify "$T/version/depot_apt/dists/stable/InRelease" 2> /dev/null || true)
echo "$etat" | grep -q "VALIDSIG.*$EMPREINTE"
echo "OK InRelease signé par l'empreinte attendue"

echo "== falsifications"
cp -r "$T/version" "$T/faux"
P=$(find "$T/faux" -maxdepth 1 -name '*.deb' | head -n 1)
printf 'x' | dd of="$P" bs=1 seek=100 conv=notrunc 2> /dev/null
if (cd "$T/faux" && sha256sum --check --quiet SHA256SUMS > /dev/null 2>&1); then
    echo "ÉCHEC : un paquet modifié passe la vérification des empreintes" >&2
    exit 1
fi
echo "OK paquet modifié d'un octet : refusé par SHA256SUMS"
sed -i 's/^Origin: Plisur$/Origin: Plisuz/' "$T/faux/depot_apt/dists/stable/InRelease"
if gpgv --quiet --keyring "$T/cle.gpg" "$T/faux/depot_apt/dists/stable/InRelease" 2> /dev/null; then
    echo "ÉCHEC : un InRelease modifié passe gpgv" >&2
    exit 1
fi
echo "OK InRelease modifié : refusé par gpgv"

if [ -n "$COPIE" ]; then
    rm -rf "$COPIE/depot_apt"
    mkdir -p "$COPIE"
    cp -r "$T/version/depot_apt" "$COPIE/"
    echo "dépôt apt signé copié dans $COPIE/depot_apt"
fi
echo "essai à blanc : tout vérifié"
