#!/bin/sh
# Ce qui s'installe ne contient ni clé, ni nom d'essai, ni chemin du poste qui l'a construit (pentest demandé par
# Guillaume le 24/12/2026) :
#   sh publication/verifier_livrables.sh <sources> <livrable ou dossier>...
# <sources> : la racine du dépôt (les noms des essais y sont pris, attribut #[test]) ; chaque livrable : .deb, .rpm,
# .msi, archive .tar.gz/.tar.xz/.zip, image de conteneur (docker save, .tar), programme seul, ou dossier qui en contient.
# Lancé en root dans un conteneur Debian jetable (dpkg-deb, rpm2cpio, cpio, msitools, binutils) ; rien n'est installé
# sur la machine qui le lance. Chaque fichier livré est lu octet par octet, en UTF-8 et en UTF-16 (programmes Windows).
# Code 0 : rien trouvé ; 2 : une clé, un nom d'essai ou un chemin du poste dans un livrable.
set -u
SRC=$1; shift
T=$(mktemp -d)
ecarts=0
note() { printf '%s\n' "$*"; }
ecart() { printf 'ECART    %s\n' "$*"; ecarts=$((ecarts + 1)); }

# Motifs. Clés : une clé entière, pas seulement son en-tête (les bibliothèques gardent les en-têtes pour lire les
# clés) : un en-tête PEM suivi de données en base64, une identité age (« AGE-SECRET-KEY-1 » et 50 caractères au moins),
# un fichier PuTTY. Noms : ceux des essais (#[test]) et des clés d'essai du banc. Chemins : ceux d'un poste de
# développement ou d'une machine de construction qui n'auraient pas été remplacés (--remap-path-prefix) ; un chemin
# remplacé (« /cargo/registry/src/index.crates.io-… ») ne dit rien de la machine et n'est pas un écart.
CLES='-----BEGIN [A-Z ]*PRIVATE KEY----- *[A-Za-z0-9+/]{40}|AGE-SECRET-KEY-(PQ-)?1[0-9A-Z]{50}|PuTTY-User-Key-File-[0-9]: [a-z0-9@.-]+ *Encryption'
grep -rh --include='*.rs' -A3 -E '#\[(tokio::)?test' "$SRC/crates" "$SRC/xtask" 2> /dev/null \
    | grep -oE 'fn [a-z0-9_]+' | cut -d' ' -f2 | grep '_' | sort -u > "$T/noms"
printf '%s\n' essai_alice essai_bob essai_nologin essai_refus hote_ed25519 cles_essai age_essai generer_cles >> "$T/noms"
printf '%s\n' 'C:\Users\' '/home/' '/root/' '/Users/' 'D:\a\' runneradmin WDAGUtilityAccount '/mnt/c/' \
    'Desktop\' '/usr/local/cargo' '/usr/local/rustup' '\.cargo\registry' '.rustup\toolchains' \
    'CARGO~1' '/src/crates' > "$T/chemins"
note "INFO     $(wc -l < "$T/noms") noms d'essais, $(wc -l < "$T/chemins") chemins cherchés, clés : $CLES"

# Un livrable, déballé dans $2 ; la liste de ses fichiers dans $2.liste.
deballer() {
    mkdir -p "$2"
    case "$1" in
        *.deb) dpkg-deb -x "$1" "$2" && dpkg-deb -c "$1" | awk '{print $NF}' > "$2.liste" ;;
        *.rpm) (cd "$2" && rpm2cpio "$1" | cpio -idm --quiet) && rpm2cpio "$1" | cpio -t --quiet > "$2.liste" ;;
        *.msi) msiextract -C "$2" "$1" > "$2.liste" ;;
        *.tar.gz | *.tgz | *.tar.xz) tar -xf "$1" -C "$2" && tar -tf "$1" > "$2.liste" ;;
        *.zip) unzip -q "$1" -d "$2" && unzip -Z1 "$1" > "$2.liste" ;;
        *.tar)
            # Image de conteneur (docker save) : chaque couche, et l'historique de construction.
            mkdir -p "$2/brut" && tar -xf "$1" -C "$2/brut"
            for c in $(find "$2/brut" -name '*.tar' -o -name 'layer.tar' | sort -u) "$2"/brut/blobs/sha256/*; do
                [ -f "$c" ] && tar -tf "$c" > /dev/null 2>&1 && tar -xf "$c" -C "$2" 2> /dev/null && tar -tf "$c" >> "$2.liste"
            done
            find "$2/brut" -name '*.json' -exec cat {} + > "$2.historique" 2> /dev/null
            rm -rf "$2/brut" ;;
        *) cp "$1" "$2/" && basename "$1" > "$2.liste" ;;
    esac
}

# Les fichiers d'une image de conteneur : ceux de Plisur, lus en entier ; les autres, seulement cherchés pour des clés
# privées hors des dossiers du système qui en décrivent le format (documentation, bibliothèques).
fichiers_a_lire() {
    if [ -f "$1.historique" ]; then
        find "$1" -type f \( -path '*plisur*' -o -path '*/usr/local/sbin/*' \)
    else
        find "$1" -type f
    fi
}

examiner() {
    nom=$1; d=$2
    note "== $nom : $(wc -l < "$d.liste") entrée(s)"
    grep -inE '(essai|fixture|/tests?/|\.pem$|\.ppk$|id_ed25519|known_hosts|cles?_|_key$)' "$d.liste" \
        | grep -vE '/usr/share/doc/|cle_accuses\.pub' | sed 's/^/  /' > "$T/noms_fichiers"
    if [ -s "$T/noms_fichiers" ]; then ecart "$nom : fichiers au nom d'essai ou de clé :"; cat "$T/noms_fichiers"; fi
    fichiers_a_lire "$d" | while IFS= read -r f; do
        # Une clé tient sur plusieurs lignes : le fichier mis sur une seule, caractères non imprimables en espaces.
        { tr -c '[:print:]' ' ' < "$f" | grep -o -E -e "$CLES"; strings -a -el -n 8 "$f" | tr '\n' ' ' | grep -o -E -e "$CLES"; } \
            | cut -c1-40 | sort | uniq -c > "$T/k"
        { grep -a -o -w -F -f "$T/noms" "$f"; strings -a -el -n 6 "$f" | grep -o -w -F -f "$T/noms"; } | sort | uniq -c > "$T/n"
        # « /org/a11y/atspi/accessible/root » : une adresse de l'accessibilité de Linux (AT-SPI), pas un dossier personnel.
        { LC_ALL=C sed 's#/org/a11y/atspi/accessible/root##g' "$f" | grep -a -o -F -f "$T/chemins"; strings -a -el -n 6 "$f" | grep -o -F -f "$T/chemins"; } | sort | uniq -c > "$T/c"
        rel=${f#"$d"/}
        [ -s "$T/k" ] && printf 'ECART    %s : %s : clé privée : %s\n' "$nom" "$rel" "$(tr -s ' ' < "$T/k" | tr '\n' ';')"
        [ -s "$T/n" ] && printf 'ECART    %s : %s : nom d'"'"'essai : %s\n' "$nom" "$rel" "$(tr -s ' ' < "$T/n" | tr '\n' ';' | cut -c1-400)"
        [ -s "$T/c" ] && printf 'ECART    %s : %s : chemin de construction : %s\n' "$nom" "$rel" "$(tr -s ' ' < "$T/c" | tr '\n' ';')"
    done > "$T/trouve"
    cat "$T/trouve"
    ecarts=$((ecarts + $(grep -c '^ECART' "$T/trouve")))
    if [ -f "$d.historique" ]; then
        grep -o -E -e "$CLES" "$d.historique" > "$T/h1"; grep -o -F -f "$T/chemins" "$d.historique" > "$T/h2"
        if [ -s "$T/h1" ] || [ -s "$T/h2" ]; then ecart "$nom : historique de construction : $(sort -u "$T/h1" "$T/h2" | tr '\n' ';')"; fi
        # Clés privées hors de Plisur, ailleurs que dans la documentation et les bibliothèques du système.
        grep -rlE -- '-----BEGIN (OPENSSH |RSA |EC )?PRIVATE KEY-----' "$d/etc" "$d/root" "$d/home" "$d/srv" "$d/var" \
            "$d/tmp" "$d/usr/local" 2> /dev/null | sed "s|^$d||" > "$T/pk"
        if [ -s "$T/pk" ]; then ecart "$nom : clés privées dans l'image : $(tr '\n' ' ' < "$T/pk")"; fi
    fi
}

n=0
for l in "$@"; do
    if [ -d "$l" ]; then liste=$(find "$l" -type f | sort); else liste=$l; fi
    [ -e "$l" ] || { ecart "$l : absent"; continue; }
    for f in $liste; do
        n=$((n + 1))
        deballer "$f" "$T/l$n" 2> "$T/l$n.err" || { ecart "$(basename "$f") : illisible ($(head -c 200 "$T/l$n.err"))"; continue; }
        if [ ! -s "$T/l$n.liste" ]; then ecart "$(basename "$f") : vide, rien de lu"; continue; fi
        examiner "$(basename "$f")" "$T/l$n"
    done
done
note "BILAN    $n livrable(s), $ecarts écart(s)"
[ "$ecarts" = 0 ] || exit 2
