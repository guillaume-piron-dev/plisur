#!/bin/sh
# Construit le paquet RPM de Plisur (paquet/rpm/plisur.spec) dans un système de la famille Fedora (rpmbuild).
# Usage : sh paquet/construire_rpm.sh <dossier des binaires> <dossier de sortie> [version]
set -eu
ICI=$(cd "$(dirname "$0")" && pwd)
BIN=$1
SORTIE=$2
VERSION=${3:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$ICI/../crates/plisur_admin/Cargo.toml" | head -n 1)}
# Une version candidate (0.9.0-rc1) passe avant la version finale : « ~ » pour dpkg et rpm.
VERSION=$(echo "$VERSION" | sed 's/-rc/~rc/')
for f in plisur-admin plisur-sftp plisur-facteur; do
    [ -x "$BIN/$f" ] || { echo "manque $BIN/$f (compiler en release d'abord)" >&2; exit 1; }
done
command -v rpmbuild > /dev/null || dnf install -y -q rpm-build > /dev/null
A=$(mktemp -d)
mkdir -p "$A/SOURCES" "$A/SPECS"
cp "$BIN/plisur-admin" "$BIN/plisur-sftp" "$BIN/plisur-facteur" "$ICI"/systemd/plisur-* "$ICI/../LICENSE" "$A/SOURCES/"
cp "$ICI/rpm/plisur.spec" "$A/SPECS/"
rpmbuild -bb --quiet --define "_topdir $A" --define "version_plisur $VERSION" "$A/SPECS/plisur.spec"
mkdir -p "$SORTIE"
R=$(ls "$A"/RPMS/x86_64/plisur-*.rpm | head -n 1)
cp "$R" "$SORTIE/"
(cd "$SORTIE" && sha256sum "$(basename "$R")" > "$(basename "$R").sha256")
echo "$SORTIE/$(basename "$R")"
