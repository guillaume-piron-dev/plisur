# Les clients Linux (plisur-interface, plisur, plisur-agent, plisur-mcp) compilés sur AlmaLinux 8, qui a la glibc
# 2.28 et reste suivie jusqu'en 2029 : ils tournent tels quels sur toute distribution d'une glibc 2.28 ou plus récente
# (doc 18 § 3).
# Compilés sous WSL (Ubuntu 24.04), ils demandaient la glibc 2.39. Debian 11, d'abord essayée, n'est plus suivie : une
# partie de ses mises à jour de sécurité a déjà quitté les miroirs (404 le 23/12).
# La chaîne Rust vient de l'image officielle (ses programmes ne demandent que la glibc 2.17) ; le compilateur C, les
# en-têtes et fontconfig, d'AlmaLinux 8. Aucun script d'installation téléchargé.
#   docker build -f publication/client_graphique.Dockerfile -o type=local,dest=<dossier> .
# Sortie : les trois programmes, et besoins.txt (glibc la plus récente demandée, bibliothèques liées).

ARG RUST=rust:1.99-slim-trixie@sha256:f6c4a35d21dbb3c89d7a8d056c193e94fc09037f2b58dd858b09c39a47dd02d7
ARG BASE=almalinux:8@sha256:768bedc30fe0a536adb0a65d2eddb7caad364e514fbddd0ae9e026975f590342

FROM ${RUST} AS rust

FROM ${BASE} AS construction
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN dnf install -y -q --setopt=install_weak_deps=False gcc pkgconf-pkg-config fontconfig-devel binutils \
 && dnf clean all
WORKDIR /src
COPY . .
# Quatre tâches par défaut (machines de GitHub) ; sur le poste : --build-arg CARGO_BUILD_JOBS=12 (CLAUDE.md).
ARG CARGO_BUILD_JOBS=4
# Construction reproductible (REPRODUCTIBLE dans xtask/src/main.rs) : les chemins de ce conteneur restent hors des
# programmes livrés. RUSTFLAGS remplace les rustflags de .cargo/config.toml : le moteur série y est repris.
ENV RUSTFLAGS="--cfg curve25519_dalek_backend=\"serial\" --remap-path-prefix=/src=/plisur --remap-path-prefix=/usr/local/cargo=/cargo" \
    CFLAGS="-ffile-prefix-map=/src=/plisur -ffile-prefix-map=/usr/local/cargo=/cargo"
# Cache de compilation à part : celui de conteneur/Dockerfile (même chemin /cible) a été compilé pour une glibc plus
# récente, et ses scripts de construction ne tournent pas ici.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=plisur-clients-alma8,target=/cible \
    CARGO_TARGET_DIR=/cible cargo build --release --locked -p plisur_interface -p plisur_client --bins \
 && mkdir /sortie \
 && cp /cible/release/plisur-interface /cible/release/plisur /cible/release/plisur-agent /cible/release/plisur-mcp /sortie/ \
 && for f in /sortie/plisur*; do \
      echo "$(basename "$f") : glibc $(objdump -T "$f" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -n 1)" \
        "; liée à $(readelf -d "$f" | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p' | tr '\n' ' ')"; \
    done > /sortie/besoins.txt

FROM scratch
COPY --from=construction /sortie/ /
# Image jamais lancée (seulement exportée par -o type=local) ; un utilisateur sans droits quand même (trivy DS-0002).
USER 65534:65534
