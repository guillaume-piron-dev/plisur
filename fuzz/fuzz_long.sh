#!/bin/sh
# Fuzzing long en local (WSL), sans minutes GitHub : les cibles en parallèle, chacune en mode fork.
# Usage : sh fuzz/fuzz_long.sh [durée en secondes, défaut 57600] [processus par cible, défaut 3]
# Priorité minimale (nice 19) : sur le poste de Guillaume, 1 processus par cible (CLAUDE.md, charge du poste).
# Cibles : variable CIBLES (défaut « paquet session lecteurs ») ; le rapport prend alors leur nom en suffixe.
# Dictionnaire : fuzz/<cible>.dict s'il existe ; graines de « lecteurs » : sh fuzz/graines_lecteurs.sh d'abord.
# « enveloppe_age » (sh fuzz/graines_enveloppe_age.sh d'abord) : une entrée de plus de 10 secondes est une faute, le
# temps de lecture fait partie de ce qu'elle vérifie (libFuzzer attend 20 minutes par défaut).
# Rapport : fuzz/artifacts/nuit_AAAA_MM_JJ/ (ignoré par git) ; un plantage laisse crash-* dans fuzz/artifacts/<cible>/.
set -eu
DUREE=${1:-57600}
FORK=${2:-3}
NIGHTLY=nightly-2026-12-14
# Moteur série de curve25519-dalek, comme Plisur livré (#16) : cargo-fuzz remplace les drapeaux de .cargo/config.toml
# par les siens, mais garde la variable RUSTFLAGS qu'il trouve.
RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cfg curve25519_dalek_backend=\"serial\""
export RUSTFLAGS
cd "$(dirname "$0")/.."
CIBLE_DIR=${CARGO_TARGET_DIR:-$HOME/cibles/plisur_fuzz}
if [ -n "${CIBLES:-}" ]; then
  RAPPORT=fuzz/artifacts/nuit_$(date +%Y_%m_%d)_$(echo "$CIBLES" | tr ' ' '_')
else
  CIBLES="paquet session lecteurs"
  RAPPORT=fuzz/artifacts/nuit_$(date +%Y_%m_%d)
fi
mkdir -p "$RAPPORT"
{ echo "debut $(date -Iseconds) duree=${DUREE}s fork=${FORK}"; } > "$RAPPORT/etat.txt"
CARGO_BUILD_JOBS=12 nice -n 19 cargo +"$NIGHTLY" fuzz build --target-dir "$CIBLE_DIR" > "$RAPPORT/construction.log" 2>&1
for cible in $CIBLES; do
  mkdir -p "fuzz/corpus/$cible"
  DICT=""
  [ -f "fuzz/$cible.dict" ] && DICT="-dict=fuzz/$cible.dict"
  TEMPS=""
  [ "$cible" = enveloppe_age ] && TEMPS="-timeout=10"
  nice -n 19 cargo +"$NIGHTLY" fuzz run --target-dir "$CIBLE_DIR" "$cible" "fuzz/corpus/$cible" -- $DICT $TEMPS \
    -max_total_time="$DUREE" -fork="$FORK" -rss_limit_mb=2048 -print_final_stats=1 \
    > "$RAPPORT/$cible.log" 2>&1 &
done
wait || true
for cible in $CIBLES; do
  n=$(ls "fuzz/artifacts/$cible" 2>/dev/null | grep -cE '^(crash|timeout|oom)-' || true)
  echo "$cible plantages=$n" >> "$RAPPORT/etat.txt"
done
echo "fin $(date -Iseconds)" >> "$RAPPORT/etat.txt"
