# Plisur

*English: [README.en.md](README.en.md) · [On cherche des relecteurs et des testeurs](#travailler-avec-nous) · une commande pour tout vérifier : `cargo xtask verifier`*

![Plisur : serveur SFTP chiffré, post-quantique, libre. Seul le destinataire peut lire.](communication/gardien/plisur_partage_1280x640.png)

[![Rust](https://github.com/guillaume-piron-dev/plisur/actions/workflows/rust.yml/badge.svg)](../../actions/workflows/rust.yml)
[![Sécurité](https://github.com/guillaume-piron-dev/plisur/actions/workflows/securite.yml/badge.svg)](../../actions/workflows/securite.yml)
[![Banc OpenSSH 10](https://github.com/guillaume-piron-dev/plisur/actions/workflows/banc.yml/badge.svg)](../../actions/workflows/banc.yml)
![Licence AGPL-3.0-or-later](https://img.shields.io/badge/licence-AGPL--3.0--or--later-4B2A7B)

**Un serveur de transfert de fichiers (SFTP) pour les PME et ETI qui échangent des fichiers avec leurs partenaires.
Chaque fichier y est chiffré dès son arrivée, pour son seul destinataire : un serveur piraté ne livre aucun des fichiers
déjà déposés.** Limite : un attaquant qui tient déjà le serveur peut lire les dépôts simples (mode A) qui arrivent pendant
ce temps ; avec le client Plisur (mode B), le fichier part chiffré du poste et ce cas disparaît
([doc 03](docs/03_modele_de_menaces.md) § 4).

> **Statut au 25 décembre 2026 : version stable [0.9.1](../../releases/tag/v0.9.1), sans audit extérieur.** Le serveur,
> l'administration, les clients et les paquets fonctionnent et sont vérifiés sur un vrai OpenSSH 10, mais rien n'est
> encore prêt pour protéger de vrais documents : il manque l'audit externe et un pilote (voir
> [la feuille de route](#ce-qui-est-prévu)). Plisur s'appelait « Coffre » jusqu'au 23/12/2026 ([choix du nom](docs/22_choix_du_nom.md)).

## Travailler avec nous

Plisur est mené par une seule personne et écrit avec un assistant d'IA ([plus bas](#comment-ce-projet-est-fait)) ;
aucun humain extérieur ne l'a encore relu. Avant d'en recommander l'usage, il lui faut des regards extérieurs, et toute
aide compte :

- **relire la sécurité** : l'enfermement de `plisur-sftp` (Landlock, seccomp), le chiffrement au fil de l'eau, la
  configuration d'OpenSSH écrite par `plisur-admin`, le modèle de menaces ([doc 03](docs/03_modele_de_menaces.md)) ;
- **essayer** sur d'autres systèmes et avec d'autres clients SFTP, et dire ce qui casse ;
- **administrer pour de vrai** : si vous gérez des échanges SFTP avec des partenaires (PME, infogérance), vos retours sur
  les guides ([administrateur](docs/guides/guide_administrateur.md), [partenaire](docs/guides/guide_partenaire.md), [destinataire](docs/guides/guide_destinataire.md))
  valent autant que du code ;
- **écrire** : traductions, documentation ;
- **macOS** : le client se construit et ses tests passent sur un Mac de l'intégration continue (22/12/2026), mais
  personne ici n'a de Mac pour essayer l'application elle-même. Les corrections pour macOS se proposent sur la branche
  `macos` ; elles n'arrivent sur `main` qu'une fois essayées sur un Mac.

Comment : les [tickets marqués « aide bienvenue »](../../issues?q=is%3Aopen+label%3A%22aide+bienvenue%22) sont un bon
point de départ ; `cargo xtask verifier` relance tout chez vous, sur Linux, Windows ou macOS
([CONTRIBUTING.md](CONTRIBUTING.md)) ; une faille se signale en privé ([SECURITY.md](SECURITY.md)), jamais par un ticket
public. Les contributions sont ouvertes, sous le DCO (`git commit -s`).

<p align="center"><img src="docs/medias/video_extrait.gif" width="640" alt="Extrait de la vidéo de présentation : des fichiers partent de la constellation des partenaires, entrent dans le fermoir du gardien et en ressortent chiffrés"></p>

## Le problème

Depuis 2023, MOVEit, GoAnywhere et Cleo ont été vidés en masse par des groupes de rançongiciels, chez des milliers
d'entreprises, et CrushFTP et Wing FTP ont eu des failles exploitées sans authentification. À chaque fois, la faille
était dans le code qui entoure le chiffrement (portail web, analyse des requêtes, désérialisation) ; dans les vols en
masse, le serveur piraté **savait lire** les fichiers qu'il gardait, même quand il les chiffrait sur son disque : il en
avait la clé. Le détail des 17 cas étudiés est dans [`docs/02`](docs/02_failles_des_logiciels_de_transfert.md).

## La réponse de Plisur

| Principe | Comment |
|---|---|
| **Une seule porte** | seul OpenSSH ≥ 10 est exposé à Internet ; `plisur-sftp` est le shell de connexion des comptes, sans code réseau à lui. Pas de portail web, pas d'API |
| **Rien en clair sur disque** | chaque fichier est chiffré au fil de la réception vers la clé [age](https://age-encryption.org) post-quantique (ML-KEM-768 + X25519) de son destinataire ; un test vérifie que le clair ne touche jamais le disque |
| **Pas de clé sur le serveur** | le serveur chiffre mais ne peut pas déchiffrer : la clé privée reste chez le destinataire |
| **Post-quantique de bout en bout** | seuls les échanges de clés SSH hybrides post-quantiques sont acceptés (`mlkem768x25519-sha256` en premier), sauf dérogation D9 (désactivée par défaut, compte par compte, sur un port à part) ; les destinataires à clé classique sont refusés |
| **Compatible avec les outils SFTP à jour** | WinSCP 6.5 et plus, OpenSSH 9 et plus (`sftp`, scripts), lftp, rclone 1.76, avec une clé Ed25519 : le partenaire n'installe rien (mode A, dépôt aveugle ; [clients mesurés](docs/17_compatibilite_clients.md)) ; le client Plisur chiffre dès le poste (mode B) |
| **Autocontrôle** | `plisur-admin verifier` compare la configuration réelle d'OpenSSH, les comptes et les droits à ce qu'ils doivent être, et ferme le serveur aux comptes en cas d'écart critique |
| **Code ouvert** | AGPL-3.0-or-later : pas de version payante, pas de fonction réservée |
| **Pas prisonnier de Plisur** | format `age` standard : avec son kit de récupération, le destinataire ouvre ses fichiers avec l'outil `age` de référence, sans le client ni le serveur ([guide § 9](docs/guides/guide_destinataire.md#9-si-plisur-sarrête--ouvrir-vos-fichiers-sans-lui) ; essayé avec age 1.4.0) |

```mermaid
flowchart TD
    P["Partenaire : WinSCP, sftp, rclone ou client Plisur"]
    O["OpenSSH 10, seule partie exposée"]
    S["plisur-sftp : vue virtuelle, règles de dépôt"]
    C["plisur_stockage : chiffrement age post-quantique à la réception"]
    D[("Disque : chiffré uniquement")]
    F["plisur-facteur : remise, accusé signé, journal chaîné"]
    R["Destinataire : seul à détenir la clé"]
    A["plisur-admin : comptes, sshd_config, verifier"]
    P -- "SSH post-quantique (ML-KEM)" --> O
    O -- "shell de connexion" --> S
    S --> C --> D --> F --> R
    A -. "configure et contrôle" .-> O
```

## Ce qui est fait et vérifié

| Brique | Rôle | Preuve |
|---|---|---|
| [`plisur_protocole`](crates/plisur_protocole) | lecture et écriture **bornées** des paquets SFTP v3 | tests de propriété, fuzzing |
| [`plisur_sftp`](crates/plisur_sftp) | cœur du sous-système SFTP : vue virtuelle, règles de dépôt et de lecture, refus du reste | tests unitaires, fuzzing de session |
| [`plisur_stockage`](crates/plisur_stockage) | chiffrement à la réception vers des clés `age` post-quantiques, manifeste séparé, contrôle des fichiers déjà chiffrés | test « le clair ne touche jamais le disque » |
| [`plisur_serveur`](crates/plisur_serveur) | programme `plisur-sftp`, branché sur le stockage chiffré, enfermé par Landlock et seccomp avant la première requête | banc de bout en bout ; accès hors espace refusé par le noyau, `execve` et socket tuent le processus |
| [`plisur_admin`](crates/plisur_admin) | programme `plisur-admin` : comptes, relations, `sshd_config` complet, `verifier`, fermeture et réouverture | 42 vérifications sur un vrai OpenSSH 10 |
| [`plisur_signature`](crates/plisur_signature) | signature hybride Ed25519 + ML-DSA-65, les deux exigées ; seul crate qui touche à ML-DSA (AWS-LC) | tests de signature et de refus |
| [`plisur_client`](crates/plisur_client) | client `plisur` (Windows, Linux ; macOS construit et testé, pas encore essayé à la main) : identité née sur le poste (`age1pq`, signature hybride), cartes de contact, numéro de sécurité, contacts vérifiés ; une clé qui change bloque l'envoi | tests et essai de bout en bout de la ligne de commande |
| [`plisur_facteur`](crates/plisur_facteur) | programme `plisur-facteur` (son propre UID, sans réseau) : remise vers le destinataire, accusé signé, journal chaîné | 43 vérifications avec de vrais UID, dont le cloisonnement par le noyau |
| [`paquet/`](paquet/lisez_moi.md) | paquets `.deb` (Debian, Ubuntu) et `.rpm` (Fedora) : programmes, minuteries systemd durcies (facteur chaque minute, autocontrôle chaque heure), installation sans toucher OpenSSH, retrait sans perte | 51 vérifications sur Debian 13, Ubuntu 26.04 et Fedora 43 propres (`cargo xtask paquets`), 9 sous systemd, 14 sur une vraie machine Debian 13 (`banc/machine.ps1`) |

**En chiffres :** 435 tests automatisés, rejoués à chaque modification · 217 vérifications de bout en bout dans un
conteneur Debian 13 avec OpenSSH 10.0p2, en local et dans l'intégration continue de ce dépôt ([workflow Banc](../../actions/workflows/banc.yml)) · des
milliards d'entrées aléatoires envoyées aux lecteurs (fuzzing, en local : [`fuzz/resultats.md`](fuzz/resultats.md)), aucun plantage · les programmes
du serveur construits par GitHub sont, octet pour octet, ceux reconstruits sur le poste ([`verifier_reproductible.sh`](publication/verifier_reproductible.sh)) · `clippy` en mode strict, `cargo-deny`, gitleaks,
semgrep et trivy à chaque modification.

<p align="center"><img src="docs/medias/banc_sortie_reelle.png" width="860" alt="Extrait de la sortie du banc de test, remis en page : échange de clés ML-KEM, enveloppe post-quantique, aucun fichier en clair sur disque, déchiffrement identique"></p>
<p align="center"><sub>Extrait de la sortie du banc de test (poste de développement, 24/12/2026), remis en page ; journal complet : <a href="../../actions/workflows/banc.yml">workflow Banc</a>.</sub></p>

## Ce qui est prévu

Le détail de chaque lot est dans les [jalons](../../milestones) et les [tickets](../../issues) ; le plan complet est
dans [`docs/08`](docs/08_plan_de_realisation.md).

| Phase | Contenu | État |
|---|---|---|
| 0. Conception | état de l'art, 17 failles étudiées, modèle de menaces, architecture, 32 exigences, conformité CRA, NIS 2, RGPD | ✅ fait |
| 1. Serveur minimal | banc ✅, protocole ✅, stockage chiffré ✅, administration ✅, remise et accusés signés ✅, mode B ✅, diagnostic ✅, enfermement Landlock et seccomp ✅, essais de vrais clients ✅ ([tableau](docs/17_compatibilite_clients.md)), paquets et minuteries du facteur ✅ ; reste : FileZilla, à mesurer à l'écran | ✅ fait (23/12) |
| 2. Client en ligne de commande | clés, contacts vérifiés, envoi, réception, kit de récupération, agent de réception automatique pour les ERP | ✅ fait (22/12) |
| 3. Client Windows | fenêtre utilisable au clavier et au lecteur d'écran, de l'installation au premier fichier sans terminal ✅, écarts restants dans [#14](../../issues/14), glisser-déposer, clés protégées par DPAPI, installeur MSI essayé sur un Windows neuf ✅ ; restent : clés protégées par le TPM, signature de l'installeur (après la première version publique), écarts avec la maquette ([doc 18](docs/18_parcours_de_bout_en_bout.md) § 4) | 🔨 24/12 |
| 4. Durcissement | banc d'attaque rejouant les failles du doc 02 ✅, fuzzing local des lecteurs, chaque nuit ✅, charge et disque plein ✅, sauvegarde et restauration ✅, sonde externe ✅, certificats SSH de courte durée ✅ (option, `plisur-admin autorite`) | ✅ fait (23/12) ; le fuzzing continue chaque nuit |
| 5. Audit externe et pilote | test d'intrusion par un prestataire indépendant, pilote chez trois structures | printemps 2027 |
| Version 0.9, stable, non auditée | paquets et installeurs construits par le dépôt, sommes signées, pour les testeurs ; pas pour de vrais documents | [jalon](../../milestones), visé fin décembre 2026 |
| 6. Première version publique (1.0) | audit passé, versions signées, SBOM, dépôt apt signé | juin 2027 |

## Le produit, côté client

<p align="center"><img src="docs/guides/images/coffre.png" width="860" alt="L'application Plisur sous Windows, « Mon coffre » : deux dossiers, quatre fichiers avec leur date et leur taille, deux éléments choisis"></p>
<p align="center"><sub>Le vrai client Windows, installé à partir du guide seul sur un Windows 11 neuf (Windows Sandbox) : une facture déposée avec WinSCP, reçue et ouverte.</sub></p>

<p align="center"><img src="docs/medias/site_accueil.png" alt="Page d'accueil du site de Plisur"></p>
<p align="center"><sub>Le site : page d'accueil (<a href="site/lisez_moi.md"><code>site/</code></a>, responsive, sans vente), <a href="https://guillaume-piron-dev.github.io/plisur/">en ligne</a> depuis le 24/12/2026.</sub></p>

Depuis la 0.9.1, le client sert aussi **sans serveur** : « Mon coffre » garde des fichiers chiffrés sur
son propre poste ([guide § 2 bis](docs/guides/guide_destinataire.md#2-bis-garder-des-fichiers-pour-vous--mon-coffre)).

Le parcours de bout en bout (site, téléchargement, installation, premier échange, accusés) est décrit dans
[`docs/18`](docs/18_parcours_de_bout_en_bout.md) ; il n'y a pas d'espace client à pirater : rien n'est vendu, les
téléchargements sont publics et signés (version stable : [0.9.1](../../releases/tag/v0.9.1)). La présentation (13 diapositives avec l'oral) et la vidéo de 41 s sont
refaites par les scripts de [`communication/`](communication/lisez_moi.md) ; la marque est dans
[`marque/`](marque/lisez_moi.md), l'illustration du gardien dans [`communication/gardien/`](communication/gardien/lisez_moi.md).

## Essayer

Prérequis (Rust, un compilateur C, fontconfig sous Linux, Docker pour le banc) : voir
[CONTRIBUTING.md](CONTRIBUTING.md).

```sh
cargo xtask verifier    # tout : formatage, clippy, tests, banc
cargo xtask banc        # le banc seul : un conteneur Debian 13 avec OpenSSH 10, sur 127.0.0.1 seulement
```

Sous Windows, `banc\banc.ps1` (construire, demarrer, essayer) fait la même chose pas à pas.

Le banc complet prend une dizaine de minutes. Pour garder un serveur d'essai ouvert et y déposer vous-même des
fichiers, prenez l'image de conteneur : [`conteneur/lisez_moi.md`](conteneur/lisez_moi.md).

En intégration continue, le même banc tourne sous Linux : voir [`.github/workflows/banc.yml`](.github/workflows/banc.yml).

## Documentation

**Pour installer et utiliser** : le [guide de l'administrateur](docs/guides/guide_administrateur.md) (installer, brancher
OpenSSH, comptes, clés, surveillance, sauvegarde, mise à jour), le [guide du partenaire](docs/guides/guide_partenaire.md)
(déposer avec WinSCP ou `sftp`, vérifier l'empreinte du serveur, retirer ses accusés) et le
[guide du destinataire](docs/guides/guide_destinataire.md) (installer le client, garder son kit, recevoir et ouvrir,
envoyer à son tour).

Le dossier de conception est en français, dans l'ordre de lecture :

| Document | Contenu |
|---|---|
| [01 État de l'art 2026](docs/01_etat_de_l_art_2026.md) | protocoles, SSH post-quantique, `age`, produits existants |
| [02 Failles des logiciels de transfert](docs/02_failles_des_logiciels_de_transfert.md) | 17 cas réels (2023-2026), leurs causes, les règles tirées |
| [03 Modèle de menaces](docs/03_modele_de_menaces.md) | ce qu'on protège, contre qui, ce qu'on ne promet pas |
| [04 Architecture](docs/04_architecture.md) | décisions, composants, configuration d'OpenSSH |
| [05 Choix cryptographiques](docs/05_choix_cryptographiques.md) | ML-KEM, `age1pq`, signatures, récupération |
| [06 Exigences de sécurité](docs/06_exigences_de_securite.md) | 32 exigences vérifiables |
| [07 Conformité](docs/07_conformite_cra_nis2_rgpd.md) | Cyber Resilience Act, NIS 2, RGPD |
| [08 Plan de réalisation](docs/08_plan_de_realisation.md) | phases et lots ; ce qui change d'une version à l'autre : [CHANGELOG](CHANGELOG.md) |
| [10 Autocontrôle et zéro confiance](docs/10_autocontrole_et_zero_confiance.md) | contrôles multiples, preuves ancrées hors du serveur |
| [11 Constats du banc](docs/11_constats_banc.md) | ce que le vrai OpenSSH 10 a appris au projet |
| [Décisions](docs/decisions.md) · [Dépendances](docs/dependances.md) · [Sources](docs/sources.md) | le journal des choix et ce sur quoi ils reposent |
| [16 Outils et IA](docs/16_outils_et_ia.md) | scripts, ERP, antivirus, supervision, SIEM, annuaire, IA locale, MCP : ce qui se branche et où |
| [17 Compatibilité des clients](docs/17_compatibilite_clients.md) | 12 clients SFTP essayés sur un vrai serveur Plisur (FileZilla pas encore) : ce qui passe, ce qui est refusé et pourquoi |
| [18 Parcours de bout en bout](docs/18_parcours_de_bout_en_bout.md) | chaque étape de l'administrateur, de l'utilisateur et de la publication : ce qui existe, ce qui le prouve, ce qui manque ; comment s'assurer de l'interface et des installeurs |
| [19 Partout et avec tout le monde](docs/19_partout_et_avec_tout_le_monde.md) | OpenSSH et glibc mesurés sur 14 systèmes ; serveur sans Debian, clients sur systèmes anciens, heure fausse, interface sur trois systèmes, contribuer depuis un `git clone` |
| [20 Failles : recevoir, corriger, avertir, signaler](docs/20_failles_et_signalement.md) | ce que le projet fait d'une faille, du signalement privé au correctif signé et à l'avis de sécurité |
| [21 Dossier pour l'ANSSI et les organismes publics](docs/21_dossier_secteur_public.md) | première cible de sécurité au format CSPN, kit d'homologation, cryptographie pour la déclaration, questions qu'un organisme public posera |
| [Maintenance et reprise](docs/maintenance_et_reprise.md) | reprendre le projet, les clés, l'entretien après publication |

## Sécurité

Merci de **ne pas ouvrir de ticket public** pour une vulnérabilité : la marche à suivre est dans
[`SECURITY.md`](SECURITY.md).

## Licence

Le code est sous [AGPL-3.0-or-later](LICENSE) . Plisur
n'est pas vendu : aucune licence commerciale (décision du 22/12/2026, [`docs/decisions.md`](docs/decisions.md)). Les contributions sont
ouvertes, sous le Developer Certificate of Origin (`git commit -s`, [`CONTRIBUTING.md`](CONTRIBUTING.md)).
Les images du Gardien ([`communication/gardien/`](communication/gardien/lisez_moi.md)) et celles qui en sont tirées viennent d'un tableau de
Guillaume Piron et restent à lui : elles ne sont pas sous AGPL. L'icône de l'application en fait partie : elle circule
librement avec Plisur, sans être modifiée ; une version dérivée prend une autre icône.

## Comment ce projet est fait

Plisur est conçu et écrit avec un assistant d'intelligence artificielle (Claude, d'Anthropic), à qui Guillaume
Piron a confié le projet avec ses règles : la sécurité d'abord, un travail vérifiable, des décisions écrites. Ces
règles sont dans [`CLAUDE.md`](CLAUDE.md) et [`.claude/skills/`](.claude/skills) ; chaque choix est daté dans
[`docs/decisions.md`](docs/decisions.md).

## In English

Plisur is an SFTP file transfer server for small and mid-sized companies exchanging files with their partners.
Only OpenSSH 10 faces the Internet; every file is encrypted, as it arrives, to its recipient's post-quantum `age` key
(ML-KEM-768 + X25519), and the server holds no key able to read it. Status: server, administration, clients and
packages working, tested end to end against a real OpenSSH 10 and fuzzed; not audited, not production-ready. It is
led by a single person and written with an AI assistant (Claude, by Anthropic); no outside human has reviewed it yet. The design documents are in French.

---

© 2026 Guillaume Piron (Untelec), Montpellier.
