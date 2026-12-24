# Image du serveur Plisur (doc 19 § 6) : pour tout Linux qui a Docker ou Podman, quelle que soit sa distribution.
# Construite depuis les sources, sans rien télécharger d'autre que la chaîne Rust, Debian et les crates du Cargo.lock :
#   docker build -f conteneur/Dockerfile -t plisur-serveur .
# Aucune clé dans l'image : les clés d'hôte SSH et la clé des accusés naissent au premier démarrage, dans les volumes
# de chaque serveur (conteneur/lisez_moi.md). Essai de bout en bout : cargo xtask conteneur.

# Images épinglées par empreinte (doc 19 § 7) ; cargo xtask conteneur --dernieres prend les dernières (essai hebdomadaire).
ARG RUST=rust:1.99-slim-trixie@sha256:f6c4a35d21dbb3c89d7a8d056c193e94fc09037f2b58dd858b09c39a47dd02d7
ARG BASE=debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c

FROM ${RUST} AS construction
RUN apt-get update \
 && apt-get install -y --no-install-recommends binutils \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# Mêmes réglages que la construction officielle (xtask, REPRODUCTIBLE) : les chemins de ce conteneur remplacés dans
# les programmes, pour Rust et pour le C d'aws-lc (pentest du 24/12 : « /usr/local/cargo/registry » y restait).
# RUSTFLAGS remplace les rustflags de .cargo/config.toml : le moteur série y est repris.
ENV RUSTFLAGS="--cfg curve25519_dalek_backend=\"serial\" --remap-path-prefix=/src=/plisur --remap-path-prefix=/usr/local/cargo=/cargo" \
    CFLAGS="-ffile-prefix-map=/src=/plisur -ffile-prefix-map=/usr/local/cargo=/cargo"
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/cible \
    CARGO_TARGET_DIR=/cible cargo build --release --locked -p plisur_serveur -p plisur_admin -p plisur_facteur --bins \
 && sh paquet/construire.sh /cible/release /paquet

# Même Debian 13 que le banc, épinglée par empreinte : OpenSSH 10 de Debian, glibc 2.41.
FROM ${BASE}
COPY --from=construction /paquet/ /tmp/paquet/
# Identifiants fixés avant le paquet, qui les garde : les fichiers des volumes (clé des accusés, journal, boîtes)
# appartiennent au facteur et à son groupe par leur numéro, qu'une image reconstruite sur une Debian plus récente doit
# garder.
RUN groupadd --system --gid 997 plisur-comptes \
 && groupadd --system --gid 996 plisur-facteur \
 && useradd --system --uid 996 --gid plisur-facteur --no-create-home --home-dir /nonexistent \
    --shell /usr/sbin/nologin plisur-facteur \
 && apt-get update \
 && apt-get install -y --no-install-recommends openssh-server /tmp/paquet/plisur_*.deb \
 && rm -rf /var/lib/apt/lists/* /tmp/paquet \
 # Les clés créées pendant la construction (OpenSSH, puis le paquet Plisur) seraient les mêmes pour tous : retirées.
 && rm -rf /etc/ssh/ssh_host_* /etc/plisur/facteur /var/lib/plisur/journal
COPY conteneur/demarrage.sh /usr/local/sbin/plisur-conteneur
RUN chmod 0755 /usr/local/sbin/plisur-conteneur
VOLUME ["/etc/ssh", "/etc/plisur", "/srv/plisur", "/var/lib/plisur"]
# Pas d'EXPOSE (trivy DS-0004) : le port se publie au lancement, par -p, et seulement là où on le veut.
# sshd démarre en root pour séparer ses privilèges et passer sous l'UID de chaque compte (doc 04, D1 et D5) ; le
# facteur tourne sous son propre UID. Exception déclarée pour trivy dans .trivyignore.yaml.
# nosemgrep: dockerfile.security.missing-user.missing-user
CMD ["/usr/local/sbin/plisur-conteneur"]
