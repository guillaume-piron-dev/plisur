# Publier une version

Aucune clé sur GitHub (doc 18 § 3) : l'intégration continue construit et atteste la provenance des fichiers, sans clé
(attestation Sigstore liée au workflow) ; la signature, elle, se fait sur le poste de Guillaume, avec une clé qui n'en
sort jamais.

## Une fois : la clé

Sous WSL, depuis le dépôt :

```sh
sh publication/creer_cle.sh
```

GnuPG demande une phrase de passe (choisie par Guillaume, jamais écrite nulle part ailleurs). La clé : Ed25519, pour
signer seulement, valable deux ans (`gpg --quick-set-expire <empreinte> 2y` pour prolonger). Le script écrit la clé
publique dans `publication/cle_publique_versions.asc` (à verser au dépôt et sur le site) et rappelle les deux
sauvegardes à faire à la main : la clé secrète sur un support hors ligne, le certificat de révocation ailleurs encore.

Créée le 25/12/2026 par Guillaume, valable jusqu'au 24/12/2028. Empreinte :

```text
921D 4E87 944E 3319 8F36  850C C75C FC75 F80F 95AE
```

## À chaque version

1. Mettre la même version dans les crates (`crates/*/Cargo.toml`, `Cargo.lock`) et dans `CHANGELOG.md`, puis pousser
   l'étiquette (`git tag v0.1.0`, puis `git push origin v0.1.0` ; une version candidate finit par `-rc1`) : `publication.yml` construit tout, atteste
   la provenance de chaque fichier et crée la version en **brouillon** : `.deb` et `.rpm` (essayés sur Debian 13,
   Ubuntu 26.04 et Fedora 43), image du serveur (essayée avec des clients OpenSSH 9.2 à 10), clients Linux compilés
   sur AlmaLinux 8 (`client_graphique.Dockerfile` : glibc 2.28 suffit), client statique (musl), MSI, nomenclature SPDX.
   Pas de client macOS tant que personne ne l'a essayé sur un vrai Mac. Lancé à la main, sans étiquette, le workflow
   construit et contrôle tout sans rien publier : c'est la répétition générale.
2. Sur le poste, une commande (PowerShell, depuis le dépôt) :

   ```powershell
   powershell -ExecutionPolicy Bypass -File publication\preparer_version.ps1 -Version v0.1.0
   ```

   Elle télécharge les fichiers du brouillon, vérifie l'attestation de chacun (construit par ce dépôt, par
   `publication.yml`, sur GitHub : sinon rien n'est signé), les signe sous WSL (`signer_version.sh` : `SHA256SUMS` et
   `SHA256SUMS.asc`, dépôt apt signé dans `depot_apt/`), puis ajoute la signature et la clé publique au brouillon.
3. Publier le brouillon sur GitHub. Le workflow du site (`pages.yml`, `site/lisez_moi.md`) pose alors le dépôt apt
   en ligne, après avoir vérifié qu'il est signé par la clé des versions.

## Ce que vérifie un utilisateur

```sh
gpg --import cle_publique_versions.asc      # empreinte à comparer avec celle publiée sur le site
gpg --verify SHA256SUMS.asc SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
gh attestation verify plisur_0.1.0_amd64.deb -R <propriétaire>/<dépôt>
```

Avec apt : la clé dans `/etc/apt/keyrings/plisur.asc`, puis
`deb [signed-by=/etc/apt/keyrings/plisur.asc] https://<site>/depot_apt stable main`.

Essayé le 23/12 avec une clé jetable : signature et vérification de `SHA256SUMS`, puis le dépôt apt lu par l'apt de
Debian 13 (vérification par `sqv`) : `apt-get update` et `apt-get download plisur` passent ; un `InRelease` retouché
est refusé (« Message has been manipulated »). Les clients Linux compilés sur AlmaLinux 8 ne demandent que la glibc
2.28 ; sur AlmaLinux 8, Ubuntu 20.04 et Debian 12, toutes leurs bibliothèques sont trouvées et `plisur` crée une
identité et sa carte ; sous Wayland (Fedora 44), la fenêtre s'ouvre et crée l'identité au clavier.

Répétition complète le 23/12, sur le poste, sans GitHub : `cargo xtask conteneur` (22/22 depuis le 24/12), fichiers rassemblés comme
le fait `publication.yml` (`.deb`, `.rpm`, client statique, archive des clients Linux, image du serveur), signés par
`signer_version.sh` avec une clé jetable, puis le dépôt apt relu par l'apt de Debian 13 sans réseau.

## Vérifier qu'une version se reconstruit à l'identique (EXG-21)

Depuis le dépôt, avec `git` et `docker` (Linux, macOS, WSL, ou Git Bash sous Windows) :

```sh
sh publication/verifier_reproductible.sh v0.1.0 <dossier des programmes Linux de la version>
```

Le script refait deux fois la construction des programmes Linux du commit donné, dans deux conteneurs neufs de
l'image Rust épinglée (celle du banc), à deux chemins et sous deux utilisateurs différents. Il compare les empreintes
des deux constructions entre elles, puis à celles des programmes du dossier donné. Pour une version, ce dossier est
celui des trois programmes du serveur, sortis du paquet (`dpkg-deb -x plisur_<version>_amd64.deb x`, puis `plisur-sftp`,
`plisur-facteur` et `plisur-admin` copiés ensemble) ; les clients Linux, compilés sur AlmaLinux 8, n'y sont pas. Les sources entrent par
`git archive`, et rien n'est monté depuis le poste.

La construction officielle (`cargo xtask paquets`, dans le conteneur sous Windows et macOS, ou sous Linux avec
`PLISUR_CONTENEUR=1`) prend les mêmes réglages :
- les chemins de construction sont remplacés dans les binaires ;
- `SOURCE_DATE_EPOCH` vaut la date du commit ;
- la commande de construction est exactement la même : un exemple compilé en plus change les fonctions retenues
  des dépendances, donc les octets (mesuré le 24/12/2026).

Un octet différent veut dire que le programme publié ne vient pas de ce commit ainsi construit.

Essayé le 24/12/2026 sur les fichiers de la répétition générale : le `.deb` construit par GitHub et la construction
refaite deux fois sur le poste donnent les mêmes `plisur-sftp`, `plisur-admin` et `plisur-facteur`.

## Ni clé, ni nom d'essai, ni chemin du poste dans ce qui s'installe

```sh
sh publication/verifier_livrables.sh <racine du dépôt> <livrable ou dossier>...
```

À lancer en root dans un conteneur Debian jetable (`dpkg-dev`, `rpm2cpio`, `cpio`, `msitools`, `binutils`, `unzip`,
`xz-utils`) ; `preparer_version.ps1` le fait, dans Docker, avant de signer, et refuse de signer s'il trouve quelque
chose. Chaque livrable est déballé (`.deb`, `.rpm`, MSI, archives, image de conteneur sauvée par `docker save`) et
chaque fichier lu octet par octet, en UTF-8 et en UTF-16 (programmes Windows) :
- la liste des fichiers : aucun nom d'essai ni de clé ;
- une clé privée entière (en-tête PEM suivi de ses données, identité age, fichier PuTTY), pas seulement un en-tête,
  que les bibliothèques gardent pour lire les clés ;
- les noms des essais, pris dans les sources (fonctions marquées `#[test]`), et ceux des clés d'essai du banc ;
- les chemins d'un poste ou d'un conteneur de construction (dossier personnel, cache de Cargo, sources) ;
- pour une image de conteneur, son historique de construction, et toute clé privée hors des fichiers de Plisur.

Essayé le 24/12/2026 sur tout ce qui s'installe, construit sur le poste (chaînes 136 à 143) : aucune clé privée, aucune
clé d'essai, aucun nom d'essai dans le `.deb`, le `.rpm`, les six programmes Linux, le client statique, le MSI et
l'image du serveur ; une installation neuve du `.deb` ne pose que la clé du facteur, créée à l'installation. Trouvés
et corrigés en chemin : le nom de l'utilisateur du poste dans les programmes Windows (cache de Cargo, bibliothèque
standard citée sous la chaîne installée, sources C d'aws-lc ; `installeur/windows/construire.ps1` les remplace
désormais), `/usr/local/cargo` dans l'image du serveur et dans le client statique (mêmes réglages que la construction
officielle), et un essai qui portait le nom d'un fichier cité par `plisur-admin` (renommé). Un témoin, une clé
d'essai glissée parmi les livrables, est bien trouvé.

## Essai à blanc, sans la clé

```sh
sh publication/essai_a_blanc.sh <dossier avec un .deb et un .rpm> [<dossier où copier le dépôt apt signé>]
```

Une clé jetable, dans un dossier GnuPG temporaire effacé à la fin, signe une copie des fichiers avec
`signer_version.sh` tel quel. Puis tout est vérifié comme le ferait quelqu'un qui télécharge, avec la clé publique
seule :
- `SHA256SUMS.asc` et `InRelease`, par `gpgv` ;
- les empreintes ;
- le contrôle du workflow du site.

Deux falsifications sont refusées : un octet changé dans un paquet, et une ligne changée dans `InRelease`. Le dépôt
apt copié s'installe ensuite par apt dans un conteneur Debian 13 (`signed-by` avec `plisur.asc`). Sans la clé, apt
refuse le dépôt. Essai du 24/12/2026 : tout vérifié, `apt-get install --simulate plisur` trouve la version 0.1.0 du
dépôt signé.

Ce qui ne peut pas s'essayer avant la publication : le téléchargement depuis GitHub et la vérification des
attestations de provenance (`preparer_version.ps1`, étapes 1, 2 et 4). Les attestations demandent un dépôt public ;
ces étapes tournent le jour de la première version.