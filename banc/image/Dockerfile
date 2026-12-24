# Banc de test Plisur, lot 1.1 (docs/08). faketime : essai d'une horloge fausse (ticket #35), sur les seuls
# programmes lancés par l'essai, jamais sur l'heure du conteneur. Debian trixie figée par empreinte (image du 18/12/2026) :
# OpenSSH 1:10.0p1 de Debian, le minimum exigé par docs/04 (échange de clés ML-KEM, RefuseConnection).
# cargo xtask passe la même image (BASE), ou la dernière Debian 13 avec --dernieres (essai hebdomadaire, doc 19 § 7).
ARG BASE=debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c
FROM ${BASE}

RUN apt-get update \
 && apt-get install -y --no-install-recommends openssh-server openssh-client iproute2 procps faketime nftables iputils-ping \
 && rm -rf /var/lib/apt/lists/* /etc/ssh/ssh_host_* /etc/ssh/sshd_config.d \
 && groupadd --system plisur-comptes \
 && groupadd --system plisur-facteur \
 && useradd --system --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin --gid plisur-facteur plisur-facteur \
 # Comptes d'essai. Mot de passe « * » : aucun mot de passe possible, mais compte non verrouillé
 # (avec UsePAM no, sshd refuse les comptes verrouillés « ! » même par clé).
 && useradd --no-create-home --home-dir /nonexistent --shell /bin/sh --gid plisur-comptes essai_alice \
 && useradd --no-create-home --home-dir /nonexistent --shell /bin/sh --gid plisur-comptes essai_bob \
 && useradd --no-create-home --home-dir /nonexistent --shell /bin/sh --gid plisur-comptes essai_refus \
 && useradd --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin --gid plisur-comptes essai_nologin \
 && for u in essai_alice essai_bob essai_refus essai_nologin; do usermod -p '*' "$u"; done \
 # Racines chroot d'internal-sftp : la racine appartient à root (exigé par sshd), le dépôt au compte.
 && for u in essai_alice essai_refus; do \
        install -d -m 0755 -o root -g root "/srv/banc/$u"; \
        install -d -m 0700 -o "$u" -g plisur-comptes "/srv/banc/$u/depot"; \
    done

COPY sshd_config.modele /usr/local/share/plisur-banc/sshd_config.modele
COPY demarrage.sh /usr/local/sbin/plisur-banc-demarrage
RUN chmod 0755 /usr/local/sbin/plisur-banc-demarrage

# sshd démarre en root, comme prévu par OpenSSH : il sépare ses privilèges puis passe sous l'UID de chaque compte
# (doc 04, D1 et D5). Le conteneur n'a que les capacités listées dans banc.ps1, avec no-new-privileges. Exception
# déclarée aussi pour trivy dans .trivyignore.yaml. Pas d'EXPOSE : banc.ps1 publie le port sur 127.0.0.1 seulement.
# nosemgrep: dockerfile.security.missing-user.missing-user
CMD ["/usr/local/sbin/plisur-banc-demarrage"]
