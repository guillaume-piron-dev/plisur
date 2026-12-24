#!/bin/sh
# Graines de la cible « enveloppe_age » (fuzz/fuzz_targets/enveloppe_age.rs), précédées de l'octet qui choisit : 0 une
# enveloppe telle quelle, 1 un clair à chiffrer puis rouvrir, 2 une vraie enveloppe à altérer (position, façon, octets),
# 3 une entrée répétée au-delà des bornes de l'en-tête (l'octet suivant : longueur du motif). Les vraies enveloppes sont
# chiffrées par la cible, pour une identité créée au lancement : aucune clé ici.
# Usage : sh fuzz/graines_enveloppe_age.sh ; écrit dans fuzz/corpus/enveloppe_age (ignoré par git), sans toucher aux
# autres entrées déjà là.
set -eu
cd "$(dirname "$0")/.."
SORTIE=fuzz/corpus/enveloppe_age
mkdir -p "$SORTIE"
graine() { # graine <nom> <format de printf> : l'octet qui choisit est au début du format
  # shellcheck disable=SC2059
  printf "$2" > "$SORTIE/graine_$1"
}
MAC=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
CORPS=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
graine en_tete "\\000age-encryption.org/v1\\n-> X25519 $CORPS\\n$CORPS\\n--- $MAC\\n0123456789abcdefcontenu"
graine corps_vide "\\000age-encryption.org/v1\\n-> x\\n\\n--- $MAC\\n0123456789abcdef"
graine pq "\\000age-encryption.org/v1\\n-> mlkem768x25519 $CORPS\\n$CORPS\\n--- $MAC\\n0123456789abcdef"
graine autre_version "\\000age-encryption.org/v2\\n-> x\\n--- $MAC\\n"
graine pas_age '\000bonjour\n--- pas age\n'
graine clair_vide '\001\000'
graine clair_court '\001\000bonjour'
graine clair_deux_blocs '\001\001bonjour'
graine intacte '\002\000\000\001'
graine remplacee '\002\060\000\000A!'
graine inseree '\002\377\377\001queue'
graine coupee '\002\100\000\002'
graine trop_de_lignes '\003\012age-encryption.org/v1\n-> x\nAAAA\n'
graine ligne_trop_longue '\003\001age-encryption.org/v1\n-> xA'
graine contenu_long "\\003\\001age-encryption.org/v1\\n-> x\\n\\n--- $MAC\\n0123456789abcdefA"
echo "graines_enveloppe_age : $(find "$SORTIE" -name 'graine_*' | wc -l) graines dans $SORTIE"
