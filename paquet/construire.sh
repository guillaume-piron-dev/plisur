#!/bin/sh
# Construit le paquet Debian de Plisur (voir paquet/lisez_moi.md).
# Usage : sh paquet/construire.sh <dossier des binaires> <dossier de sortie> [version]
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
LIBC=$(for f in plisur-admin plisur-sftp plisur-facteur; do objdump -T "$BIN/$f"; done \
    | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -V | tail -n 1)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
R="$T/plisur"
install -D -m 0755 "$BIN/plisur-admin" "$R/usr/sbin/plisur-admin"
install -D -m 0755 "$BIN/plisur-sftp" "$R/usr/libexec/plisur/plisur-sftp"
install -D -m 0755 "$BIN/plisur-facteur" "$R/usr/libexec/plisur/plisur-facteur"
for u in "$ICI"/systemd/*; do
    install -D -m 0644 "$u" "$R/usr/lib/systemd/system/$(basename "$u")"
done
install -D -m 0644 "$ICI/debian/copyright" "$R/usr/share/doc/plisur/copyright"
# Empreintes des binaires installés (EXG-26, doc 10 § 4) : plisur-admin verifier les compare à chaque passage.
install -d -m 0755 "$R/usr/share/plisur"
(cd "$R" && sha256sum usr/sbin/plisur-admin usr/libexec/plisur/plisur-sftp usr/libexec/plisur/plisur-facteur \
    | sed 's#  #  /#') > "$R/usr/share/plisur/empreintes.sha256"
chmod 0644 "$R/usr/share/plisur/empreintes.sha256"
install -d -m 0755 "$R/DEBIAN"
for s in preinst postinst prerm postrm; do
    install -m 0755 "$ICI/debian/$s" "$R/DEBIAN/$s"
done
TAILLE=$(du -sk "$R/usr" | cut -f 1)
# Déclencheur : une mise à jour d'OpenSSH (/usr/sbin/sshd) relance l'autocontrôle (doc 19 § 7). Pas de commentaire
# dans ce fichier : dpkg le refuse (« too-long line »).
install -m 0644 "$ICI/debian/triggers" "$R/DEBIAN/triggers"
sed -e "s/@VERSION@/$VERSION/" -e "s/@LIBC@/$LIBC/" -e "s/@TAILLE@/$TAILLE/" "$ICI/debian/control.modele" > "$R/DEBIAN/control"
(cd "$R" && find usr -type f -exec md5sum {} + | sort -k 2) > "$R/DEBIAN/md5sums"
chmod 0644 "$R/DEBIAN/control" "$R/DEBIAN/md5sums" "$R/DEBIAN/triggers"
mkdir -p "$SORTIE"
D="$SORTIE/plisur_${VERSION}_amd64.deb"
dpkg-deb --root-owner-group -Zxz --build "$R" "$D" > /dev/null
(cd "$SORTIE" && sha256sum "$(basename "$D")" > "$(basename "$D").sha256")
echo "$D (glibc >= $LIBC)"
