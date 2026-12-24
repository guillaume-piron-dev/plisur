#!/bin/sh
# Graines de la cible « lecteurs » : un exemple valide de chaque format, précédé de l'octet qui choisit le lecteur
# (voir fuzz/fuzz_targets/lecteurs.rs). Carte, kit, état d'envoi et ligne de l'historique viennent du vrai client
# (identités d'essai dans un dossier temporaire) ; les autres sont écrits à la main.
# Usage : sh fuzz/graines_lecteurs.sh [binaire plisur] ; sans binaire, il est construit. Écrit dans
# fuzz/corpus/lecteurs (ignoré par git), sans toucher aux graines déjà là.
set -eu
cd "$(dirname "$0")/.."
SORTIE=fuzz/corpus/lecteurs
mkdir -p "$SORTIE"
T=$(mktemp -d)
PLISUR=${1:-}
if [ -z "$PLISUR" ]; then
  cargo build -q -p plisur_client --bin plisur
  PLISUR=${CARGO_TARGET_DIR:-target}/debug/plisur
fi

graine() { # graine <octet> <nom> : l'entrée standard, précédée de l'octet
  printf "\\$(printf '%03o' "$1")" > "$SORTIE/graine_$2"
  cat >> "$SORTIE/graine_$2"

}
c() { "$PLISUR" --dossier "$@"; }

c "$T/a" identite creer --nom essai > /dev/null
c "$T/b" identite creer --nom dest > /dev/null
c "$T/a" identite carte | graine 3 carte
graine 4 kit < "$T/a/kit_de_recuperation.txt"
graine 9 secret_en_clair < "$T/a/identite.txt"
# Contact vérifié, envoi dans un dossier, ouverture : un état d'envoi et une ligne d'historique réels.
c "$T/b" identite carte > "$T/carte_dest.txt"
c "$T/a" contact ajouter "$T/carte_dest.txt" > /dev/null
numero=$(c "$T/a" contact numero dest | tr -cd '0-9')
c "$T/a" contact verifier dest "$numero" > /dev/null
# Le destinataire doit connaître l'expéditeur pour vérifier sa signature.
c "$T/a" identite carte > "$T/carte_essai.txt"
c "$T/b" contact ajouter "$T/carte_essai.txt" > /dev/null
numero=$(c "$T/b" contact numero essai | tr -cd '0-9')
c "$T/b" contact verifier essai "$numero" > /dev/null
printf 'bonjour\n' > "$T/bonjour.txt"
mkdir -p "$T/boite" "$T/recus"
if c "$T/a" envoyer dest "$T/bonjour.txt" --vers-dossier "$T/boite" > /dev/null; then
  for f in $(grep -rl '^plisur-envoi-etat v1$' "$T/a" 2>/dev/null); do graine 5 etat_envoi < "$f"; done
  c "$T/b" ouvrir --depuis "$T/boite" --vers "$T/recus" > /dev/null || echo "graines_lecteurs : ouverture refusée"
fi
# L'historique n'est tenu que par la réception depuis le serveur (plisur recevoir) : écrit à la main.
printf '%s' 'plisur-recu v1 1766400000 B PQ 8 0123456789abcdef0123456789abcdef ZXNzYWk L2hvbWUvZXNzYWkvRG9jdW1lbnRzL0NvZmZyZSAtIHJlw6d1cy9iaWxhbiAyMDI2LnBkZg' | graine 7 ligne_historique
printf '%s\n%s\n' 'plisur-recu v1 1766400000 B PQ 8 0123456789abcdef0123456789abcdef ZXNzYWk L2hvbWUvZXNzYWkvRG9jdW1lbnRzL0NvZmZyZSAtIHJlw6d1cy9iaWxhbiAyMDI2LnBkZg' 'plisur-recu v1 1766400000 A D9 8 0123456789abcdef0123456789abcdef ZXNzYWk L2hvbWUvZXNzYWkvRG9jdW1lbnRzL0NvZmZyZSAtIHJlw6d1cy9iaWxhbiAyMDI2LnBkZg' | graine 8 historique

graine 0 entete <<'F'
plisur-morceau v1
envoi: 0123456789abcdef0123456789abcdef
numero: 1
total: 2
taille: 5

bonjo
F
sig_ed=$(head -c 64 /dev/zero | base64 -w0 | tr '+/' '-_' | tr -d '=')
sig_ml=$(head -c 3309 /dev/zero | base64 -w0 | tr '+/' '-_' | tr -d '=')
graine 1 manifeste <<F
plisur-envoi v1
envoi: 0123456789abcdef0123456789abcdef
de: essai
pour: dest
nom: bilan 2026.pdf
taille: 8
sha256: 0000000000000000000000000000000000000000000000000000000000000000
taille_morceau: 4194304
morceaux: 1
morceau: 0000000000000000000000000000000000000000000000000000000000000000
cree_le: 1766400000
signature-ed25519: $sig_ed
signature-mldsa65: $sig_ml
F
graine 2 manifeste_serveur <<'F'
plisur-manifeste v1
mode: A
nom: bilan 2026.pdf
taille: 8
sha256: 0000000000000000000000000000000000000000000000000000000000000000
deposant: dupont
destinataire: cabinet
depose_le: 1766400000
modifie_le: 1766300000
transport: classique
F
# Empreinte calculée, pas écrite : une suite fixe de lettres ressemble à une clé pour les détecteurs de secrets.
empreinte="SHA256:$(head -c 32 /dev/zero | base64 | tr -d '=')"
graine 6 serveur <<F
plisur-serveur v1
hote: plisur.exemple.fr
port: 2222
compte: cabinet
empreinte: $empreinte
F
graine 9 secret_protege <<'F'
plisur-dpapi v1
AQIDBA==
F
printf 'bilan 2026.pdf' | graine 10 nom
echo "graines_lecteurs : $(ls "$SORTIE" | grep -c "^graine_") graines dans $SORTIE (dossier d'essai : $T, à jeter)"
