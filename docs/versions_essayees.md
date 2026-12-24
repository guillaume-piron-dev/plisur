# Versions essayées

Produit par le banc (doc 19 § 7) : chaque essai de bout en bout écrit l'environnement où il a tourné, et
`cargo xtask versions` reporte ici la dernière mesure de chacun. Ne pas modifier à la main. Ce tableau est livré dans
`plisur-admin` : `verifier` compare le serveur à ces lignes et signale, en avertissement, ce qui n'a jamais été
essayé (distribution, OpenSSH, glibc, niveau de Landlock). Le noyau est noté, pas comparé : c'est le niveau de
Landlock qui compte.

Le noyau des essais en conteneur est celui de la machine qui les lance (Windows 11 avec WSL 2, ou l'intégration
continue) ; la ligne `machine` est une vraie machine virtuelle (Hyper-V, `banc/machine.ps1`).

| Contexte | Distribution | Noyau | OpenSSH | glibc | Landlock | Essayé le |
|---|---|---|---|---|---|---|
| banc | debian 13 | 6.18.58.1-microsoft-standard-WSL2 | 10.0p2 | 2.41 | complet | 2026-12-22 |
| conteneur | debian 13 | 6.18.58.1-microsoft-standard-WSL2 | 10.0p2 | 2.41 | complet | 2026-12-22 |
| machine | debian 13 | 6.12.122+deb13-cloud-amd64 | 10.0p2 | 2.41 | complet | 2026-12-22 |
| machine | fedora 44 | 6.19.10-300.fc44.x86_64 | 10.2p1 | 2.43 | complet | 2026-12-22 |
| paquet | debian 13 | 6.18.58.1-microsoft-standard-WSL2 | 10.0p2 | 2.41 | complet | 2026-12-22 |
| paquet | fedora 43 | 6.18.58.1-microsoft-standard-WSL2 | 10.0p2 | 2.42 | complet | 2026-12-22 |
| paquet | ubuntu 26.04 | 6.18.58.1-microsoft-standard-WSL2 | 10.2p1 | 2.43 | complet | 2026-12-22 |
