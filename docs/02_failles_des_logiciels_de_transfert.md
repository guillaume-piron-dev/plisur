# 02 — Ce que nous apprennent les failles des logiciels de transfert (2023-2026)

But : partir des attaques réelles, pas d'une liste théorique. Pour chaque faille, la cause racine et la règle de
conception qu'on en tire. Les règles `R-xx` sont reprises dans `06_exigences_de_securite.md`.

## 1. Le constat

Les logiciels de transfert de fichiers d'entreprise (MFT) sont une cible prioritaire : ils sont exposés sur Internet,
ils concentrent des documents sensibles de nombreux clients, et une seule faille permet un vol de masse. Le groupe Clop
a fait de cette méthode une spécialité : Accellion FTA (2020-2021), GoAnywhere (2023), MOVEit (2023), Cleo (2024).
Les années 2025 et 2026 continuent sur le même rythme (CrushFTP, Wing FTP, GoAnywhere, Gladinet, FileZen, ShareFile).

Point commun frappant : **presque aucune de ces failles ne touche le chiffrement**. Elles sont dans le code autour :
interface web, console d'administration, protocole secondaire, traitement automatique des fichiers reçus.

## 2. Les failles, une par une

| Produit, CVE | Année | Cause racine | Règle tirée |
|---|---|---|---|
| MOVEit Transfer, CVE-2023-34362 | 2023 | Injection SQL dans l'application web, sans authentification ; dépôt d'un web shell (`human2.aspx`) puis vol des bases | **R-01** aucune application web exposée ; aucune requête construite par concaténation |
| GoAnywhere MFT, CVE-2023-0669 puis CVE-2025-10035 (CVSS 10) | 2023, 2025 | Désérialisation de données non fiables dans le servlet de licence de la console d'administration ; la seconde exploitée dès le 10/09/2025, avant le correctif | **R-02** aucune désérialisation d'objets à partir de données reçues ; **R-03** pas de console d'administration joignable par le réseau ; licence vérifiée hors ligne |
| Cleo Harmony / VLTrader / LexiCom, CVE-2024-50623 et CVE-2024-55956 | 2024 | Écriture de fichier non contrôlée, puis exécution automatique des fichiers placés dans le dossier `autorun` ; premier correctif insuffisant | **R-04** un fichier reçu n'est jamais exécuté, interprété, décompressé ni prévisualisé par le serveur ; **R-05** les fichiers reçus vivent hors de toute arborescence de configuration, sous un nom choisi par le serveur |
| CrushFTP, CVE-2024-4040 | 2024 | Sortie du système de fichiers virtuel (VFS), lecture de fichiers système sans authentification | **R-06** confinement des chemins par le noyau (descripteurs de répertoire, Landlock), pas par normalisation de chaînes |
| CrushFTP, CVE-2025-31161 / CVE-2025-2825 | 2025 | Contournement d'authentification par une méthode secondaire (en-tête HTTP `AWS4-HMAC`) | **R-07** une seule méthode d'authentification, un seul protocole (SSH) ; aucune méthode « de commodité » |
| CrushFTP, CVE-2025-54309 (CVSS 9.0) | 2025 | Validation AS2 défaillante dans l'interface HTTPS : droits d'administrateur | **R-07** ; **R-08** chaque protocole supplémentaire est une surface d'attaque : v1 sans HTTP, sans AS2, sans FTP en clair |
| Wing FTP Server, CVE-2025-47812 (CVSS 10) | 2025 | Octet nul dans le nom d'utilisateur : injection de code Lua dans les fichiers de session, exécution en root/SYSTEM, y compris via le compte anonyme | **R-09** aucun interpréteur, aucune génération de code ; **R-10** refus des octets nuls et caractères de contrôle dans tout identifiant ou chemin ; **R-11** pas de compte anonyme |
| Gladinet CentreStack / Triofox, CVE-2025-30406 | 2025 | Clé cryptographique (`machineKey`) écrite en dur, identique chez tous les clients : désérialisation et exécution de code | **R-12** aucune clé en dur ; toutes les clés générées à l'installation, propres à chaque serveur |
| Gladinet, CVE-2025-11371 | 2025 | Inclusion de fichier local sans authentification, exploitée sans correctif disponible | **R-06**, **R-01** |
| FileZen, CVE-2026-25108 | 2026 | Injection de commande système | **R-13** jamais de shell ; aucun argument externe passé à un programme |
| Progress ShareFile, CVE-2026-2699 + CVE-2026-2701 | 2026 | Contournement d'authentification vers une page de configuration, puis dépôt d'un fichier malveillant ; en juillet 2026 l'éditeur demande d'éteindre immédiatement les serveurs | **R-03**, **R-04** |
| SFTPGo, CVE-2026-30914, CVE-2026-30915, CVE-2026-49244, CVE-2026-103028 | 2026 | Divergence de normalisation de chemins entre protocoles et VFS ; placeholders de chemins mal assainis ; fuite par un téléchargement ZIP de partage public ; contournement de filtres lors d'une copie | **R-06** ; **R-14** une seule couche d'accès aux fichiers, partagée par toutes les opérations ; pas de partage public ni d'archives générées côté serveur en v1 |
| SFTPGo, CVE-2025-24366 | 2025 | Options de `rsync` fournies par le client et exécutées par le serveur | **R-13** ; **R-15** pas de commandes SSH (`exec`), seulement SFTP |
| Erlang/OTP SSH, CVE-2025-32433 (CVSS 10) | 2025 | Le serveur acceptait des messages de connexion **avant** l'authentification : exécution de code sans identifiant | **R-16** ne pas écrire soi-même la partie du protocole SSH qui précède l'authentification |
| OpenSSH « regreSSHion », CVE-2024-6387 | 2024 | Condition de course dans un gestionnaire de signal de `sshd`, exécution de code root sans authentification (Linux glibc) | **R-17** même OpenSSH peut faillir : mises à jour automatiques, et notre code tourne sans privilège, isolé, pour limiter l'impact |
| Attaque Terrapin, CVE-2023-48795 | 2023 | Troncature de préfixe pendant la négociation SSH | **R-18** échange de clés « strict » obligatoire (OpenSSH ≥ 9.6) |
| russh (Rust) : 11 avis de sécurité publiés à l'été 2026, d'autres CVE depuis (août, septembre 2026) | 2026 | Surtout des dénis de service **avant authentification** : allocations sans limite, paniques sur clé publique invalide, messages de canal acceptés hors contexte | confirme **R-16** : une bibliothèque SSH jeune, même en Rust sûr, reste fragile avant authentification |

## 3. Les cinq leçons

1. **La surface d'attaque, c'est tout ce qui parle au réseau avant l'authentification.** MOVEit, GoAnywhere, Wing FTP,
   CrushFTP, Erlang : toutes exploitables sans compte. Il faut la réduire au strict minimum et la confier au code le
   plus éprouvé qui existe (OpenSSH), pas à du code neuf.
2. **Chaque protocole ou méthode « en plus » a coûté cher** : HTTP, AS2, AWS4-HMAC, rsync, partages publics, ZIP.
   La v1 ne fait que SFTP.
3. **Un fichier reçu est une donnée hostile** : ne jamais l'exécuter, l'interpréter, le décompresser ou le prévisualiser
   sur le serveur (Cleo, ShareFile).
4. **Les chemins se confinent par le noyau, pas par des chaînes** (CrushFTP VFS, SFTPGo 2026).
5. **Le serveur sera un jour compromis** (regreSSHion le montre même pour OpenSSH). La seule défense qui tient alors :
   que le serveur ne détienne **ni les fichiers en clair ni les clés pour les lire**. C'est l'idée centrale du projet.

## 4. Rejouées au banc (22/12/2026)

`banc/essais/essai_attaques.sh`, lancé par `cargo xtask banc` contre un vrai serveur (OpenSSH, `plisur-sftp`,
`plisur-facteur`), une vérification par règle :

| Vérification | Rejoue | Ce que le banc constate |
|---|---|---|
| `r01_seul_ssh_ecoute` | MOVEit, GoAnywhere, CrushFTP (AS2), ShareFile | facteur et autocontrôle lancés, seul le port de SSH écoute |
| `r06_lecture_hors_vue_refusee` | CrushFTP CVE-2024-4040, Gladinet CVE-2025-11371, SFTPGo 2026 | 8 chemins (`/etc/passwd`, `..`, `//`, `..%2f`, `..\`, `/proc/self/environ`) refusés |
| `r03_ecriture_hors_zone_refusee` | Cleo CVE-2024-50623 | 7 écritures hors d'une boîte autorisée refusées, rien sur le disque |
| `r06_ni_lien_ni_renommage` | évasions du système de fichiers virtuel | lien, lien dur, dossier, renommage, droits, suppression refusés |
| `r13_nom_piege_jamais_interprete` | FileZen CVE-2026-25108, Cleo `autorun`, Wing FTP | `$(touch …)`, `;…;`, accents graves : remis comme données, rien d'exécuté, aucun de ces noms sur le disque |
| `r03_aucun_depot_executable` | Cleo `autorun` | aucun fichier exécutable sous `/srv/plisur` |
| `r15_ni_rsync_ni_scp_ni_redirection` | SFTPGo CVE-2025-24366 | `rsync --server`, `scp -O` et `ssh -W` refusés |
| `r12_aucune_cle_dans_les_programmes` | Gladinet CVE-2025-30406 | ni la clé des accusés ni la clé d'hôte, nées à l'installation, ne sont dans les programmes |
| `r16_ssh_d_openssh` | Erlang/OTP SSH CVE-2025-32433 | le SSH qui répond est celui d'OpenSSH |
| `r18_kex_strict` | Terrapin CVE-2023-48795 | échange de clés strict annoncé |
| `r07_seule_la_cle` | CrushFTP CVE-2025-31161, CVE-2025-2825 | le serveur n'annonce que `publickey` |
| `r09_compte_piege_refuse` | Wing FTP CVE-2025-47812 | 5 noms de compte piégés refusés, rien d'écrit comme code |

regreSSHion (R-17) est suivi par `plisur-admin verifier` (version minimale d'OpenSSH) ; les dénis de service de russh
(R-19) concernent le client et sont couverts par le fuzzing local (`fuzz/`).

Sources : `sources.md`, section « Failles ».
