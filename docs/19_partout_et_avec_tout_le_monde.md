# 19 — Partout, et avec tout le monde

22/12/2026, 5 h 15. Questions de Guillaume (5 h 02) : comment savoir que l'interface marche sous Linux et macOS comme
sous Windows ; comment un développeur qui arrive par un `git clone` s'y retrouve ; ce qui se passe sur un système
ancien, ou à l'heure fausse ; et pour qui n'a pas Debian. Avec une décision : **plus de vente, juste coder**
(`decisions.md`, 22/12).

## 1. Ce qu'on trouve vraiment sur les systèmes (mesuré le 22/12)

`banc/systemes.ps1` lance `banc/essais/sonde_systeme.sh` dans l'image officielle de chaque système, et lit la version
d'OpenSSH proposée par sa distribution et celle de sa bibliothèque C. Le serveur Plisur exige OpenSSH ≥ 10.0 (D1). Nos
binaires, compilés dans Debian 13, exigent glibc ≥ 2.39 (lu dans les binaires par `paquet/construire.sh`).

| Système | OpenSSH proposé | glibc | Serveur Plisur en paquet natif |
|---|---|---|---|
| Debian GNU/Linux 11 (bullseye) | 8.4p1 | 2.31 | non : image de conteneur |
| Debian GNU/Linux 12 (bookworm) | 9.2p1 | 2.36 | non : image de conteneur |
| Debian GNU/Linux 13 (trixie) | 10.0p1 | 2.41 | **oui : `.deb` essayé** (14/14) |
| Ubuntu 20.04.6 LTS | 8.2p1 | 2.31 | non : image de conteneur |
| Ubuntu 22.04.5 LTS | 8.9p1 | 2.35 | non : image de conteneur |
| Ubuntu 24.04.5 LTS | 9.6p1 | 2.39 | non : image de conteneur |
| Ubuntu 26.04.1 LTS | 10.2p1 | 2.43 | **oui : `.deb` essayé** (14/14) |
| AlmaLinux 8.10 (Cerulean Leopard) | 8.0p1 | 2.28 | non : image de conteneur |
| AlmaLinux 9.9 (Chartreuse Bobcat) | 9.9p1 | 2.34 | non : image de conteneur (OpenSSH 9.9, glibc trop ancienne) |
| AlmaLinux 10.3 (Mauve Lion) | 9.9p1 | 2.39 | non : image de conteneur (Plisur y fonctionne, essayé ; voir plus bas) |
| Fedora Linux 43 (Container Image) | 10.0p1 | 2.42 | **oui : `.rpm` essayé** (14/14) |
| openSUSE Leap 15.6 | 9.6p1 | 2.38 | non : image de conteneur |
| Alpine Linux v3.25 | 10.6p2 | musl | oui, OpenSSH ≥ 10 |
| Arch Linux | 10.6p2 | 2.44 | oui, OpenSSH ≥ 10 |

Ce que ça dit :

- **Un paquet natif n'est possible que sur 5 systèmes sur 14** : Debian 13, Ubuntu 26.04, Fedora 43, Alpine, Arch.
  Ailleurs, la distribution ne propose pas OpenSSH 10.
- **Partout ailleurs : une image de conteneur** (Debian 13 dedans). L'OpenSSH et la glibc de l'hôte ne comptent plus ;
  il suffit de Docker ou de Podman.
- **AlmaLinux 9 et 10 (donc RHEL) ont OpenSSH 9.9.** Essayé comme serveur le 22/12 sur AlmaLinux 10
  (`banc/essais/essai_openssh_9_9.sh`) : Plisur y fonctionne. La configuration passe `sshd -t`, le dépôt se fait en
  `mlkem768x25519-sha256`, et la fermeture après un échec critique refuse bien les connexions : `RefuseConnection`
  existe depuis la 9.9, pas depuis la 10.0 comme je l'avais écrit (constat C12). **D1 reste pourtant à 10.0** : depuis
  la 10.0, l'authentification, seule partie exposée avant toute preuve d'identité, tourne dans un binaire à part
  (`sshd-auth`, présent sous Fedora 43, absent d'AlmaLinux 10, vérifié). C'est exactement la surface que D1 veut
  réduire. Sur AlmaLinux et RHEL, l'image de conteneur apporte cette séparation ; un `.rpm` pour eux le jour où ils
  passent à OpenSSH 10 (le même `.rpm`).
- **Le noyau reste toujours celui de l'hôte, même en conteneur.** Landlock est entré dans Linux 5.13 : un noyau plus
  ancien (Debian 11 : 5.10) ne l'a pas. Plisur y refuse toute session (`Refus::Enfermement`). **Tranché le 22/12** :
  refus annoncé, par un essai réel, dès `ssh installer` et à chaque `verifier` (constat C10) ; pas de mode dégradé
  (seccomp seul) pour l'instant : un outil de sécurité ne baisse pas sa garde sans bruit.
- **Les versions publiées seront compilées dans le système le plus ancien qu'on veut servir**, ou en statique, et non
  plus sous Ubuntu 24.04.

## 2. Les clients sur un système ancien

- **Le client Plisur a sa propre pile SSH** (`russh`, qui gère `mlkem768x25519-sha256`) : il ne dépend pas de
  l'OpenSSH du système. Sous Linux, compilé en statique (musl), il ne dépend pas non plus de la glibc. **Prouvé le
  22/12** (`cargo xtask conteneur`) : le même binaire statique, sur Debian 11, Ubuntu 20.04, AlmaLinux 8.10 et
  Alpine 3.23, envoie en mode B au serveur Plisur en conteneur, avec l'échange `mlkem768x25519-sha256` ; bureau, sur
  Alpine, reçoit les quatre envois, vérifie les signatures et retrouve les fichiers à l'identique.
- **Sans installer Plisur, avec l'OpenSSH du système** (`ssh -Q kex`, mesuré) : Debian 12 (9.2) et Debian 13 proposent
  `sntrup761x25519-sha512` ; Ubuntu 24.04 (9.6) ne le propose que sous son ancien nom,
  `sntrup761x25519-sha512@openssh.com`. Le serveur annonce les deux noms (`crates/plisur_admin/src/ssh.rs`). **Prouvé
  par un vrai dépôt le 22/12** (`cargo xtask conteneur`) : le client OpenSSH 9.2 de Debian 12 dépose en
  `sntrup761x25519-sha512`, le 9.6 d'Ubuntu 24.04 en `sntrup761x25519-sha512@openssh.com`, tous deux en
  post-quantique, sur le serveur de l'image. L'OpenSSH livré avec Windows (9.5) n'a aucun échange post-quantique
  (doc 17) : sous Windows, il faut le client Plisur ou WinSCP.
- **Windows 10** : à essayer dans une machine Windows 10, si une image est disponible.

## 3. Un système à l'heure fausse

**Fait le 22/12** (ticket #35). Règle : on ne refuse rien à cause de l'heure, sauf là où l'heure fait la sécurité ;
une heure fausse est dite, avec l'écart mesuré et ce qu'il faut faire.

| Ce qui lit l'heure | Si l'heure est fausse | Ce que fait Plisur |
|---|---|---|
| Accusés signés (`remis_le`) et journal chaîné (heure de chaque remise) | la preuve porte une date fausse ; l'ordre des remises reste garanti par la chaîne, pas par l'heure | `verifier` le dit chaque heure (contrôle `horloge`), jamais critique |
| Dépôts (`depose_le`, dans le manifeste chiffré) | date fausse | idem |
| Dates des fichiers vues par SFTP | affichage seulement | rien |
| Sauvegardes de configuration (`sshd_config.au_<date>`) | nom seulement | rien |
| OpenSSH | clés sans certificat : rien ne dépend de l'heure | rien ; le jour où des certificats SSH de courte durée arrivent, l'heure fera la sécurité : refus avec l'écart mesuré |
| Client Plisur (23/12) | — | les versions signées n'auront pas de date d'expiration : un poste à l'heure fausse pourra toujours vérifier une mise à jour |

Le contrôle `horloge` (`crates/plisur_admin/src/horloge.rs`) dit :

- une heure antérieure à la sortie du programme (1er décembre 2026 pour cette version) : fausse à coup sûr ;
- une heure antérieure de plus de deux minutes à la dernière remise du journal : l'heure a reculé, avec l'écart et le
  maillon ;
- les reculs de l'heure entre deux remises du journal (la chaîne reste intacte ; `plisur-admin journal verifier` les
  compte aussi) ;
- la synchronisation : chrony, avec l'écart (toléré jusqu'à 1 s), ou `timedatectl` ; ni l'un ni l'autre (un
  conteneur) : dit tel quel, l'heure étant celle de l'hôte.

Essayé au banc (`essai_plisur_facteur.sh` § 12, avec libfaketime pour les seuls programmes de l'essai) : une remise
sous une horloge en avance d'un an, puis une sous une horloge en retard d'un an. Les deux sont remises, le journal et
les accusés restent intacts, `verifier` signale le recul puis l'heure antérieure, rien n'est critique. 8 tests
unitaires (`horloge`, `facteur`).

## 4. L'interface sous Windows, Linux et macOS : comment on le sait

| Plateforme | Tests d'écran automatiques | Utilisée à l'écran, en vrai | Machine propre |
|---|---|---|---|
| Windows 11 | intégration continue (Windows) | poste de Guillaume | Hyper-V |
| Windows 10 | intégration continue (Windows) | — | Hyper-V, si une image est disponible |
| Linux (X11, Wayland) | intégration continue (Linux) | poste de Guillaume, par WSLg (présent : 1.0.79) | Hyper-V : un Linux de bureau sous Wayland |
| macOS | intégration continue (macOS) | **personne : pas de Mac ici** | — |

Ce qui n'est pas vu est écrit tel quel dans la vitrine, par exemple : « macOS : compilé et testé automatiquement, jamais
utilisé à l'écran par l'équipe ».

## 5. Un développeur qui arrive par un `git clone`

Constat du 22/12 au matin, avant ce travail (vérifié) : `CONTRIBUTING.md` fait 13 lignes et refuse les contributions en attendant un CLA ; le banc se
lance par des scripts PowerShell, impossibles à lancer sous Linux ou macOS sans PowerShell ; la documentation de
conception est en français, sans page « par où commencer ».

**Fait le 22/12 à 6 h 40** ; le devcontainer à 9 h 45 (`.devcontainer/`, essayé avec la CLI devcontainers depuis
Windows : environnement créé, puis `cargo xtask verifier` vert, banc 84 sur 84 dans le conteneur). Trouvé en le
faisant : le dépôt ne compilait pas du tout sous Windows (Landlock et seccomp) ; les crates du serveur sont désormais marquées Linux seulement. Essai du
nouveau venu : clone neuf dans un conteneur Linux vierge, puis sous Windows, en suivant `CONTRIBUTING.md` seul :
« tout est vert » les deux fois, banc à 77 sur 77 sous Windows.

Ce qui était prévu (22/12, 9 h 43) :

1. **Une commande, la même partout** : `cargo xtask verifier` (format, clippy, tests, cargo-deny ; banc si Docker est
   là, sinon dit « sauté »). Rien d'autre à installer que Rust.
2. **`CONTRIBUTING.md` en français et en anglais** : prérequis par système, cloner, vérifier, carte du code, écrire un
   premier test, règles (pas d'`unsafe`, pas de dépendance sans `docs/dependances.md`, commits signés, DCO).
3. **`README.en.md`** et un guide du développeur (`docs/developpement.md`).
4. **Un devcontainer** : environnement prêt dans VS Code ou Codespaces.
5. **Le DCO au lieu du CLA** : plus de vente, donc plus de double licence à protéger.
6. **La preuve** : essai du nouveau venu, dans un conteneur neuf puis sur un Windows neuf, en suivant le guide seul ;
   ensuite, l'intégration continue le refait par la même commande : Linux à chaque push, Windows et macOS à la demande
   tant que le dépôt est privé (workflows prêts dans `revues/brouillons/modeles_github/workflows/`, à copier dans
   `.github` par Guillaume).

## 6. Pour qui n'a pas Debian

| Où | Comment | État |
|---|---|---|
| Debian 13, Ubuntu 26.04 | `.deb` | **fait** : essayé sur les deux le 22/12 ; 17 vérifications chacun le 24/12 (empreintes des binaires, EXG-26) |
| Fedora 43 | `.rpm` (`paquet/rpm/`) | **fait** : essayé le 22/12 ; 17 vérifications le 24/12 |
| AlmaLinux et RHEL 9 et 10, Debian 12, Ubuntu 24.04, openSUSE 15.6 (OpenSSH 9.x) | image de conteneur : D1 reste à 10.0 (§ 1) | fait |
| Alpine, Arch | archive statique | 26/12, 7 h 43 |
| Tout autre Linux, un NAS avec Docker | image de conteneur (`conteneur/`) : essai de bout en bout 22/22 (dont l'identité née réseau coupé, la conservation et la mise à jour de l'image : conteneur neuf sur les mêmes volumes, constat C20), client statique compris ; Podman sur une Fedora 44 réelle, SELinux strict, 14/14 (23/12) | **fait** le 22/12 |
| Windows ou macOS comme serveur | pas de serveur natif (Landlock et seccomp n'existent que sous Linux) : machine virtuelle Linux, WSL2 ou conteneur | dit tel quel |

Une commande le prouve : `cargo xtask paquets` construit le `.deb` et le `.rpm` à partir des mêmes programmes, puis
les installe et les essaie sur Debian 13, Ubuntu 26.04 et Fedora 43 propres (51 vérifications : installation, droits,
unités systemd, `ssh installer`, dépôt réel, tournée du facteur, déclencheur d'une mise à jour d'OpenSSH, refus
d'un système trop ancien, réinstallation, retrait sans perte).

Deux écarts entre distributions, trouvés en les essayant (constat C12) : le service OpenSSH s'appelle `ssh` sous
Debian et Ubuntu, `sshd` sous Fedora (`plisur-admin` recharge celui qui existe) ; `dnf` coupe la sortie des scripts
du paquet à 80 colonnes (messages du `.rpm` en lignes courtes).

SELinux en mode strict (Fedora, RHEL) ne s'essaie pas dans un conteneur : il l'a été sur une vraie Fedora 44
(machine virtuelle neuve, `banc/machine.ps1`, 24/12), avec Podman et avec un port déclaré par `semanage`. L'image de conteneur ne dépend que du noyau de l'hôte (essai
sans Landlock fait) : elle est essayée ici sur le noyau de WSL2 ; sur un hôte Fedora ou Ubuntu réel, le 25/12 aussi.

## 7. Jeux de versions : une mise à jour, ou un système jamais mis à jour

Question de Guillaume (22/12, 5 h 25) : une simple mise à jour, ou un système jamais mis à jour, peut casser un système
qui marchait. Réponse prévue (22/12, 23 h 43) :

1. **Une matrice des versions essayées**, produite par le banc et non écrite à la main : système, noyau, OpenSSH,
   glibc, Docker ou Podman, images de machines virtuelles, avec la date de l'essai. Chaque version publiée dit sur
   quel jeu elle a été essayée.
2. **Des images épinglées par empreinte** (comme l'image Debian 13 du banc) ; l'image de conteneur du serveur est
   reconstruite chaque semaine avec les correctifs de sécurité, puis réessayée avant d'être publiée.
3. **Un nouvel essai chaque semaine sur les dernières images** de chaque système de la matrice : une mise à jour qui
   casse Plisur se voit avant les utilisateurs.
4. **Sur la machine** : `verifier` relit déjà chaque heure la configuration effective d'OpenSSH et ferme le service si
   elle devient dangereuse. Il signalera aussi un environnement hors des versions essayées (OpenSSH, noyau et niveau
   de Landlock, glibc, distribution), en avertissement, avec l'écart exact. Un déclencheur dpkg relancera `verifier`
   dès qu'une mise à jour touche OpenSSH, sans attendre l'heure suivante.
5. **Un système trop ancien** : l'installation refuse, avec un message clair, sous les minimums (OpenSSH, Landlock),
   au lieu d'installer un service qui refusera ensuite toutes les connexions.

**Réalisé le 22/12** :

- **Matrice** : `plisur-admin environnement` mesure distribution, noyau, OpenSSH, glibc et niveau de Landlock (par
  l'essai d'enfermement). Chaque essai de bout en bout l'écrit (lignes `ENV`) : banc, image du serveur, paquets sur
  les trois systèmes, machine virtuelle. `cargo xtask versions` en tire `docs/versions_essayees.md`, livré dans
  `plisur-admin`. Le tableau garde la dernière mesure de chaque essai, avec sa date.
- **Images épinglées** : toutes les images des essais sont épinglées par empreinte (Rust, Debian 12 et 13, Ubuntu
  24.04 et 26.04, Fedora 43), y compris dans `banc/image` et `conteneur/Dockerfile` (arguments `BASE` et `RUST`).
- **Chaque semaine** : `--dernieres` fait prendre à `banc`, `conteneur` et `paquets` la dernière image de chaque
  étiquette ; le workflow Paquets l'utilise pour son essai du lundi (brouillon, à copier dans `.github`). Quand
  l'essai est vert, les empreintes sont mises à jour à la main, dans un commit.
- **Sur la machine** : `verifier` compare le serveur au tableau (contrôle `versions`). Ce qui n'a jamais été essayé
  est signalé en avertissement, avec l'écart exact (« OpenSSH 10.3p1 jamais essayé (essayés : 10.0, 10.2) »). Le
  noyau est noté sans être comparé : ce qui compte est le niveau de Landlock, comparé lui, et les essais en
  conteneur tournent sur le noyau de la machine qui les lance. Un déclencheur relance `verifier` dès qu'une
  mise à jour touche OpenSSH : `interest-noawait /usr/sbin/sshd` pour dpkg, `%triggerin -- openssh-server` pour
  rpm. Il ne fait rien tant que Plisur n'est pas branché sur OpenSSH.
- **Trop ancien** : le paquet refuse de s'installer sous le noyau 5.13, ou si le système dit Landlock inactif
  (`/sys/kernel/security/lsm`), avec la marche à suivre ; OpenSSH 10 reste exigé par les dépendances. Essayé en
  simulant un noyau plus ancien (`PLISUR_NOYAU`, qui ne peut que vieillir le noyau, jamais le rajeunir).

## Sources

- `russh` et ses échanges de clés : https://docs.rs/crate/russh/latest
- Notes de version d'OpenSSH 9.9 (RefuseConnection, mlkem768x25519-sha256) : https://www.openssh.com/txt/release-9.9
- Mesures brutes : `banc/resultats/systemes/` (hors dépôt), à refaire avec `banc/systemes.ps1`
