#!/bin/sh
# Construction reproductible (EXG-21, M-12) : deux constructions indépendantes des programmes Linux de Plisur doivent
# donner les mêmes octets.
#
#   sh publication/verifier_reproductible.sh [<commit> [<dossier des programmes publiés>]]
#
# Depuis la racine du dépôt ; par défaut HEAD. Avec un dossier, les programmes qu'il contient (ceux d'une version
# publiée, ou du volume des programmes du banc) sont comparés aussi à la construction refaite.
#
# Les deux constructions partent de la même image Rust épinglée par empreinte (celle du banc, lue dans
# xtask/src/main.rs), chacune dans un conteneur neuf, sans réseau partagé ni cache commun : autre chemin des sources,
# autre dossier de dépendances, autre utilisateur, autre moment. Rien n'est monté depuis le poste : les sources entrent
# par `git archive` (le commit donné, jamais le dossier de travail), les empreintes sortent par la sortie standard.
# Seuls `git` et `docker` sont nécessaires (Linux, macOS, WSL, ou Git Bash sous Windows).
#
# Ce qui rend la construction reproductible, et que la publication doit reprendre tel quel :
# - les chemins de construction remplacés dans les binaires (`--remap-path-prefix` pour Rust, `-ffile-prefix-map`
#   pour le C d'aws-lc), sinon chaque chemin de sources s'y retrouve ;
# - SOURCE_DATE_EPOCH à la date du commit ;
# - le drapeau du moteur série de curve25519-dalek, repris dans RUSTFLAGS (qui remplace les rustflags de
#   .cargo/config.toml, voir ce fichier).
#
# Code de sortie : 0 si les empreintes sont identiques, 1 sinon, 2 si la vérification n'a pas pu se faire.
set -eu
export MSYS_NO_PATHCONV=1 # Git Bash : ne pas réécrire les chemins du conteneur en chemins Windows.

COMMIT=${1:-HEAD}
PUBLIES=${2:-}
IMAGE=$(sed -n 's/^ *"\(rust:[^"]*@sha256:[0-9a-f]\{64\}\)";$/\1/p' xtask/src/main.rs | head -n 1)
[ -n "$IMAGE" ] || { echo "image Rust épinglée introuvable dans xtask/src/main.rs" >&2; exit 2; }
EPOCH=$(git log -1 --format=%ct "$COMMIT") || { echo "commit introuvable : $COMMIT" >&2; exit 2; }
PROGRAMMES="plisur-sftp plisur-admin plisur-facteur plisur plisur-agent plisur-mcp"
JOBS=${CARGO_BUILD_JOBS:-12}

# $1 : dossier de travail dans le conteneur ; $2 : utilisateur. Écrit les empreintes « sha256  nom » sur la sortie.
construire() {
  git archive --format=tar "$COMMIT" | docker run --rm -i --network bridge --user "$2" \
    -e SOURCE_DATE_EPOCH="$EPOCH" -e CARGO_BUILD_JOBS="$JOBS" -e D="$1" -e PROGRAMMES="$PROGRAMMES" \
    "$IMAGE" sh -c '
      set -eu
      mkdir -p "$D/sources" && cd "$D/sources" && tar -x
      export CARGO_HOME="$D/cargo" CARGO_TARGET_DIR="$D/cible" HOME="$D"
      export RUSTFLAGS="--cfg curve25519_dalek_backend=\"serial\" --remap-path-prefix=$D/sources=/plisur --remap-path-prefix=$CARGO_HOME=/cargo"
      export CFLAGS="-ffile-prefix-map=$D/sources=/plisur -ffile-prefix-map=$CARGO_HOME=/cargo"
      # Exactement la commande de la construction officielle (xtask, programmes_linux) : un exemple de plus peut
      # changer les fonctions retenues des dépendances, donc les octets.
      cargo build -q --release --locked -p plisur_serveur -p plisur_admin -p plisur_facteur -p plisur_client --bins \
        --example age_essai >&2
      cd "$CARGO_TARGET_DIR/release" && sha256sum $PROGRAMMES
    '
}

echo "image : $IMAGE" >&2
echo "commit : $(git rev-parse "$COMMIT") (SOURCE_DATE_EPOCH=$EPOCH)" >&2
echo "== construction 1 (root, /construction/a)" >&2
UN=$(construire /construction/a 0:0)
echo "== construction 2 (utilisateur 1000, /tmp/un/autre/chemin)" >&2
DEUX=$(construire /tmp/un/autre/chemin 1000:1000)
echo "$UN"
code=0
if [ "$UN" = "$DEUX" ]; then
  echo "identiques : les $(echo "$UN" | wc -l | tr -d ' ') programmes ont les mêmes empreintes dans les deux constructions"
else
  echo "DIFFÉRENTS :"
  echo "$UN" > /tmp/plisur_repro_1.txt
  echo "$DEUX" > /tmp/plisur_repro_2.txt
  diff /tmp/plisur_repro_1.txt /tmp/plisur_repro_2.txt || true
  code=1
fi
if [ -n "$PUBLIES" ]; then
  # Seulement ceux qui sont dans le dossier : le paquet d'une version ne porte que les trois programmes du serveur (les
  # clients Linux livrés sont compilés à part, sur AlmaLinux 8).
  PRESENTS=""
  for p in $PROGRAMMES; do [ -f "$PUBLIES/$p" ] && PRESENTS="$PRESENTS $p"; done
  [ -n "$PRESENTS" ] || { echo "aucun programme de Plisur dans $PUBLIES" >&2; exit 2; }
  ATTENDUS=$(for p in $PRESENTS; do echo "$UN" | grep "  $p\$"; done)
  # Le sha256sum de Git pour Windows marque d'une étoile un fichier lu en binaire (« empreinte *nom ») : retirée,
  # pour comparer au format de la construction (« empreinte  nom »).
  # shellcheck disable=SC2086
  ILS=$(cd "$PUBLIES" && sha256sum $PRESENTS | sed 's/ \*/  /')
  if [ "$ILS" = "$ATTENDUS" ]; then
    echo "programmes de $PUBLIES ($(echo "$PRESENTS" | wc -w | tr -d ' ')) : identiques à la construction refaite"
  else
    echo "programmes de $PUBLIES : DIFFÉRENTS de la construction refaite :"
    echo "$ILS"
    code=1
  fi
fi
exit $code
