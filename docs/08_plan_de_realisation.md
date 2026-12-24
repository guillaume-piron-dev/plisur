# 08 — Plan de réalisation

Principe : **peu de fonctions, toutes réelles, toutes testées**. Aucune fonction
simulée, aucun bouton qui affiche « actif » sans rien faire. Une phase n'est terminée que lorsque ses tests passent
et que ses exigences (doc 06) sont vérifiées. L'état de chaque phase est tenu à un seul endroit : le tableau du
[README](../README.md#ce-qui-est-prévu).

## Phase 0 — Conception

- [x] État de l'art, analyse des failles, modèle de menaces, architecture, crypto, exigences, conformité (docs 01 à 07).
- [x] Décisions du doc 09 (21/12/2026) ; restent à Guillaume : nom (choisi le 23/12 : Plisur), budget d'audit.
- [x] Dépôt privé de travail, licence AGPL-3.0-or-later, `SECURITY.md`, `CONTRIBUTING.md`.

## Phase 1 — Serveur minimal qui marche vraiment

Objectif : un dépôt par WinSCP arrive chiffré chez le destinataire, et rien d'autre n'est possible.

| Lot | Contenu | Fini quand |
|---|---|---|
| 1.1 | Banc de test : conteneur Debian avec OpenSSH ≥ 10.0, script de démarrage, comptes de test (**fait le 21/12** : `banc/banc.ps1`, 13 vérifications, 0 échec, constats dans le doc 11) | `sftp` se connecte en post-quantique (`ssh -vv` le montre) |
| 1.2 | `plisur-sftp` : lecteur de paquets SFTP v3 borné (**fait le 21/12** : crate `plisur_protocole`, 10 tests dont 3 tests de propriété à 2 000 cas, `clippy` strict propre) ; **cœur de session fait le 21/12** : crate `plisur_sftp`, 20 tests dont une propriété à 2 000 cas (aucune suite de requêtes ne panique ni ne perd un dépôt) ; **programme `plisur-sftp` fait le 21/12** : crate `plisur_serveur`, shell de connexion (D8) qui refuse shell, commande distante, root et compte inconnu avant de lire un octet du client, profil du compte lu dans `comptes/<compte>.txt`, session branchée sur le stockage chiffré ; **banc en CI le 21/12** (workflow « Banc », OpenSSH 10 de Debian, 16 vérifications de bout en bout : dépôt chiffré, déchiffrement identique par le destinataire, clair introuvable sur tout le disque du serveur, shell et commandes refusés) ; **cibles de fuzzing le 21/12** (`fuzz/`, `paquet` et `session`, workflow « Fuzzing », 3 minutes par cible à chaque modification) ; reste la nuit complète sans plantage — vue virtuelle (`/envoyer`, `/plisur`, `/recus`, `/accuses`), refus de tout le reste | tests unitaires + cible de fuzzing qui tourne une nuit sans plantage ; **fuzzing long du 21 au 22/12 : 16 h par cible, aucun plantage** |
| 1.3 | Enfermement : utilisateur par compte, Landlock, seccomp, refus de démarrer en root (**fait le 21/12** : module `enfermement` de `plisur_serveur`, posé après la lecture du profil et avant la première requête ; Landlock ABI 6 : l'espace du compte en lecture et écriture sans exécution, `/etc/plisur` en lecture, rien d'autre, ni TCP, ni signaux, ni sockets abstraites hors du processus ; seccomp en deux filtres empilés : garde (autre architecture ou appel x32 : le processus meurt) et liste de refus compilée par `seccompiler` (exécution, toute socket, autres processus, identité, montages, modules, `io_uring`…) ; sans l'un des deux, pas de session ; 9 tests dont 3 dans un processus réellement enfermé (`execve`, socket TCP et socket locale tuées par `SIGSYS`) ; banc : `enfermement_session` sur une vraie session d'OpenSSH 10, et les 77 vérifications repassent avec l'enfermement) | EXG-02, EXG-05 vérifiées par tests |
| 1.4 | Mode A : chiffrement en flux vers les clés `age1pq` du destinataire, enveloppe, noms aléatoires (**stockage fait le 21/12** : crate `plisur_stockage`, mode A chiffré au fil de l'eau avec manifeste séparé, mode B vérifié en flux, test « le clair ne touche jamais le disque », dépôt SFTP complet jusqu'au disque ; branché dans `plisur-sftp` le 21/12) | EXG-07, EXG-08, EXG-10, EXG-15 |
| 1.5 | Mode B : contrôle de forme des fichiers déjà chiffrés, refus des destinataires classiques (**fait le 21/12** : contrôle en flux au lot 1.4 ; prouvé de bout en bout dans le banc : fichier chiffré sur le poste pour la clé post-quantique remis tel quel et déchiffré, fichier age sans destinataire post-quantique refusé) | EXG-14 |
| 1.6 | `plisur-facteur` : remise, accusés signés, journal chaîné (**fait le 21/12** : crate `plisur_facteur`, tournée reprenable après une coupure à chaque étape, fichiers ouverts sans suivre les liens, accusé Ed25519 qui cite son maillon, journal vérifié en entier avant toute écriture ; `plisur-admin facteur preparer`, `journal verifier` (chaîne puis chaque accusé rapproché de son maillon), `accuse verifier` ; boîtes des comptes au groupe `plisur-facteur` (espace 0710, boîtes 2770) ; 20 tests ; banc : 19 vérifications sur un vrai OpenSSH 10 avec de vrais UID, dont le cloisonnement par le noyau et une retouche du journal qui arrête le facteur ; minuterie systemd **faite le 22/12** avec le paquet Debian : service durci, exposition 0,4 sur 10, essayé sous systemd) | EXG-17 |
| 1.7 | `plisur-admin` : création de compte, relations, génération de la configuration d'OpenSSH, autocontrôle `verifier` (doc 10 § 4) avec fermeture par `RefuseConnection` (confirmée dans un bloc `Match` sur OpenSSH 10.0, constat C3) (**comptes, relations et configuration faits le 21/12** : crate `plisur_admin`, `compte creer\|lister`, `relation ajouter\|retirer\|lister`, `ssh generer` ; 11 tests ; essai réel dans le banc, 20 vérifications sur 20 : vrais `useradd`, `sshd -t` et `sshd -T` d'OpenSSH 10.0p2, dépôt SFTP par un compte créé par `plisur-admin` et déchiffré par le destinataire ; joué par le workflow « Banc » ; **`verifier` fait le 21/12** : contrôles 1, 2, 3, 5 et 8 du doc 10 § 4, fermeture par `RefuseConnection` en cas d'échec critique, `rouvrir`, `ssh installer` ; 18 tests ; banc porté à 30 vérifications, dont un mot de passe réactivé qui ferme le service et une dérive de configuration vue par `sshd -T`) | EXG-03, EXG-04, EXG-13, EXG-25, EXG-26, EXG-28 |
| 1.8 | Tests d'intégration avec de vrais clients : `sftp` d'OpenSSH, WinSCP, FileZilla (statut post-quantique à mesurer), `lftp` (**fait le 21/12** : `banc/compat.ps1`, vrai serveur Plisur configuré par `plisur-admin`, chaque dépôt déchiffré et comparé à l'original ; 11 clients : OpenSSH 10 de Debian, `lftp` 4.9.2, WinSCP 6.7.2 par défaut, OpenSSH 10.4 de Microsoft et rclone 1.76.1 passent ; OpenSSH 9.5 livré avec Windows, rclone 1.60 de Debian, curl/libssh2, paramiko et asyncssh sans liboqs refusés à l'échange de clés ; FileZilla non mesuré, son site refusant le téléchargement automatisé ; tableau au doc 17) | tableau de compatibilité publié dans le dossier |
| 1.9 | Diagnostic pour le support (une licence a été écrite le 21/12 puis retirée le 22/12 : Plisur ne se vend pas) : `plisur-admin diagnostic` sans donnée sensible (**fait le 21/12** : versions, licence, bulletin, comptes, facteur, refus d'OpenSSH comptés ; noms de comptes remplacés par compte-1… ; test unitaire et banc « aucun secret ») | test : licence modifiée refusée ; diagnostic sans clé ni nom de fichier |

À vérifier en début de phase : Landlock disponible dans le noyau WSL2 et dans le conteneur ; sinon banc sur une
petite machine virtuelle Linux. **Vérifié le 21/12** : noyau WSL2 6.18 (`CONFIG_LSM` commence par `landlock`) et conteneur
Docker du banc (le profil seccomp par défaut de Docker laisse passer les appels Landlock).

Docker Desktop sous Windows (constaté le 23/12) : après quelques minutes sans usage, son mode d'économie arrête le
moteur ; `docker` lancé depuis Windows le réveille (le banc appelle `docker.exe` côté Windows, et `cargo xtask` depuis
Windows passe). Dans une distribution WSL que Docker Desktop n'a pas reliée (son réglage « WSL integration »),
`docker` ne trouve pas `/var/run/docker.sock`, ou répond « Input/output error » si ses outils sont montés mais le
moteur à l'arrêt : `cargo xtask` le dit alors en clair et s'arrête avant tout travail, en donnant les deux façons d'en
sortir (relier la distribution, ou lancer `cargo xtask` depuis Windows).

## Phase 2 — Client en ligne de commande

`plisur cles creer` (devenu `plisur identite creer`), `plisur contact ajouter / verifier`, `plisur envoyer`,
`plisur recevoir`, `plisur ouvrir`, `plisur recuperation` (devenu `plisur kit verifier` et `plisur recevoir --kit`), et
`plisur-agent` (réception automatique pour les échanges entre entreprises : déchiffre sur place
et dépose dans le dossier que lit l'ERP, EXG-29). SSH côté client avec `russh` (avis de sécurité suivis), empreinte du serveur épinglée.
Fini quand : un aller-retour complet mode B fonctionne entre deux postes, et le kit de récupération déchiffre un
fichier après suppression de la clé principale.

## Phase 3 — Client Windows (Slint)

Glisser-déposer, contacts avec vérification guidée, réception avec Mark-of-the-Web, clés protégées par DPAPI/TPM,
installeur signé. Réception seule possible, sans compte d'envoi. Tests sur un poste Windows neuf.

## Phase 4 — Durcissement et auto-audit

- Passage dans un outil d'audit local (`audit_repo.py` de l'auteur : gitleaks, semgrep, trivy, grype, osv-scanner, syft,
  cargo-audit) ; `cargo-deny`, `cargo-vet`, `clippy` strict.
- Banc d'attaque inspiré du banc You Decide : rejouer les motifs des CVE du doc 02 (traversées, octets nuls, noms
  géants, liens symboliques, courses, paquets malformés, déni de service) et vérifier que chacun échoue.
- Fuzzing longue durée de tous les lecteurs (SFTP, enveloppe, en-tête age, configuration).
- `SECURITY.md`, `security.txt`, procédure de signalement CRA.
- Sonde externe (doc 10 § 5, EXG-27) et certificats SSH de courte durée (EXG-24).

## Phase 5 — Audit externe et pilote

- Audit de code et test d'intrusion par un prestataire indépendant (idéalement qualifié PASSI ou reconnu dans
  l'écosystème Rust). Coût à chiffrer : plusieurs milliers d'euros.
- Pilote avec deux ou trois petites structures volontaires (cabinet comptable, avocat), sur quelques semaines.

## Phase 6 — Première version publique

Versions signées, SBOM, documentation d'installation, durée de support annoncée. Dépôt apt signé sur le poste de l'auteur (aucune clé de signature sur GitHub, décision du 22/12), puis publié ; client Windows signé (Authenticode, SignPath Foundation).

## Ce que je peux faire en autonomie, et ce qui demande Guillaume

| En autonomie | Demande Guillaume |
|---|---|
| phases 1 à 4 sur son poste (banc local, aucun envoi réseau) | décisions du doc 09, création du dépôt Git et tout `push` |
| tests, fuzzing, documentation | tests sur un vrai poste Windows de client, choix des pilotes |
| préparation de l'audit externe (périmètre, documents) | budget et choix du prestataire, contrats |
