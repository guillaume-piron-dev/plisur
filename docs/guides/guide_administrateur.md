# Guide de l'administrateur : installer et faire tourner un serveur Plisur

Pour la personne qui installe le serveur et s'en occupe ensuite. Chaque commande de ce guide a été essayée sur une
machine propre ou au banc (références entre crochets) ; ce qui ne l'a pas été est dit. Le 23/12, ses commandes
(installer, brancher OpenSSH, comptes, import, certificats, surveiller, journal, sauvegarde, dérogation) ont été
suivies mot pour mot sur une Debian 13 neuve, chacune lue dans ce fichier même (les clés du destinataire y sont créées
par l'outil d'essai ; la commande du § 6 est essayée par le banc du client, sa forme Windows par l'essai Windows
Sandbox) ; les téléchargements (§ 2) ont été vérifiés le 25/12 sur les fichiers de la 0.9.0-rc2.
[essai : Debian 13 neuve, paquet publié, 13 vérifications sur 13]

> **Statut** : avant tout audit. Rien n'est encore prêt pour protéger de vrais documents : il manque l'audit externe et un
> pilote (README, « Ce qui est prévu »).

Le principe, en une phrase : OpenSSH est la seule porte ; chaque fichier déposé est chiffré dès son arrivée pour son
destinataire, et le serveur n'a aucune clé qui le déchiffre. Vous administrez des comptes, des relations (qui peut
déposer pour qui) et une clé, celle qui signe les accusés de réception.

## 1. Ce qu'il faut

| Quoi | Pourquoi |
|---|---|
| Un Linux au noyau 5.13 ou plus récent, Landlock actif (`grep -o landlock /sys/kernel/security/lsm`) | chaque session est enfermée par Landlock et seccomp ; sans Landlock, l'installation est refusée, avec la raison |
| OpenSSH 10.0 ou plus récent | Debian 13, Ubuntu 26.04 et Fedora 43 l'ont : paquets `.deb` et `.rpm`. Ailleurs (AlmaLinux et RHEL 9 et 10 livrent OpenSSH 9.9) : l'image de conteneur, qui a OpenSSH 10 dedans |
| Une console sur la machine (celle de l'hyperviseur ou de l'hébergeur) pendant l'installation | `plisur-admin ssh installer` remplace toute la configuration d'OpenSSH ; si quelque chose cloche, c'est par là qu'on revient |
| Pour administrer à distance : un client SSH post-quantique et une clé **Ed25519** | le serveur n'accepte que les échanges de clés post-quantiques et les clés Ed25519 (RSA et ECDSA refusées). Linux et macOS : OpenSSH 9.0 ou plus récent. Windows : l'OpenSSH 10 de Microsoft publié sur GitHub (PowerShell/Win32-OpenSSH), PuTTY 0.83 ou plus récent, ou WinSCP 6.5 ou plus récent ; **pas** l'OpenSSH livré avec Windows (9.5, sans post-quantique) [constat C13] |
| Un port ouvert aux partenaires (22 par défaut) | rien d'autre : pas de portail web, pas d'API |
| `/srv/plisur` sur une partition à part, d'au moins trois fois votre plus gros fichier | la remise recopie un fichier avant de l'effacer : un dépôt de 10 Gio demande 20 Gio libres. Plisur garde 1 Gio libre (un vingtième d'une petite partition) et refuse un dépôt avant de remplir le disque ; chaque compte a un plafond (§ 6) |
| Swap chiffrée ou absente, vidages mémoire désactivés (`kernel.core_pattern`, systemd-coredump) | un dépôt simple (mode A) passe en clair dans la mémoire de `plisur-sftp` le temps d'être chiffré : sans cela, un fragment peut finir sur disque |

`plisur-admin environnement` compare la machine aux versions déjà essayées (distribution, OpenSSH, glibc, niveau de
Landlock ; tableau à jour dans [`docs/versions_essayees.md`](../versions_essayees.md)) et signale ce qui ne l'a jamais
été. Ce n'est pas un refus, c'est un avertissement : vous savez alors que vous êtes le premier.

Sous un noyau antérieur à 6.12, Landlock n'est que **partiel** : `verifier` l'avertit et les sessions restent
permises, mais Landlock ne refuse plus l'envoi de signaux et les sockets abstraites vers d'autres processus (et, avant
6.7, ni l'écoute ni la connexion TCP) ; seccomp reste posé. Debian 13 a le 6.12.

## 2. Télécharger et vérifier

Sur la page « Télécharger » du site ou celle des versions du dépôt :

```sh
gpg --show-keys cle_publique_versions.asc          # empreinte à comparer à celle de la page « Télécharger »
gpg --import cle_publique_versions.asc
gpg --verify SHA256SUMS.asc SHA256SUMS              # doit dire « Bonne signature »
sha256sum --check --ignore-missing SHA256SUMS       # « OK » pour chaque fichier téléchargé
gh attestation verify <fichier> -R <dépôt>          # facultatif : construit par le dépôt, sur GitHub
```

Sur une installation minimale, installez d'abord les outils : `sudo apt install curl gnupg`. Sous Windows (le client),
`gpg` vient de Gpg4win, et l'empreinte d'un fichier se calcule par `Get-FileHash .\Plisur-…-x64.msi -Algorithm
SHA256` (à comparer à sa ligne de `SHA256SUMS`) ; sous macOS, `shasum -a 256 -c --ignore-missing SHA256SUMS`.

Sous Debian et Ubuntu, le dépôt apt signé fait ces vérifications à chaque mise à jour (commandes sur la page
« Télécharger »).

### Ou construire les paquets soi-même

Sur un poste de travail, pas sur le serveur : il faut Rust (<https://rustup.rs>), `git`, un compilateur C (`gcc` ou
`clang` ; MSVC sous Windows) et Docker en marche. Le poste peut être sous Linux, Windows ou macOS : les programmes
sont compilés et essayés dans des conteneurs. Comptez une dizaine de Go de disque et une bonne connexion.

```sh
git clone https://github.com/guillaume-piron-dev/plisur
cd plisur
cargo xtask paquets        # construit, installe et essaie les paquets sur Debian 13, Ubuntu 26.04 et Fedora 43
```

À la fin, les paquets et leurs empreintes (`SHA256SUMS`) sont dans `target/paquets/` ; le chemin est affiché.
Copiez-les sur le serveur et vérifiez la copie, dans le dossier où vous les avez mis :

```sh
scp target/paquets/* admin@serveur.example.fr:         # depuis le poste
sha256sum --check SHA256SUMS                           # sur le serveur : « OK » pour chaque fichier
```

Ces paquets ne sont pas signés : `SHA256SUMS` prouve ici que la copie est fidèle, pas d'où elle vient.

## 3. Installer

### Paquet (Debian 13, Ubuntu 26.04, Fedora 43)

```sh
sudo apt install ./plisur_<version>_amd64.deb             # Debian, Ubuntu (ou par le dépôt apt)
sudo dnf install ./plisur-<version>-1.fc43.x86_64.rpm     # Fedora
```

Le paquet crée les groupes `plisur-comptes` et `plisur-facteur`, l'utilisateur système `plisur-facteur`, les dossiers
(`/etc/plisur`, `/srv/plisur/comptes`, `/var/lib/plisur`), la clé des accusés, et lance le facteur chaque minute et
les durées de conservation chaque jour. **Il ne touche pas à OpenSSH** : c'est l'étape 4. Il refuse de s'installer
sous un noyau trop ancien ou sans Landlock, plutôt que d'installer un service qui refuserait toutes les sessions.
[paquets : 51 vérifications sur 51, sur trois systèmes propres ; 14 sur 14 sur une vraie machine Debian 13]

### Conteneur (tout autre Linux avec Docker ou Podman)

La commande complète, avec ses dix capacités et ses quatre volumes, est dans
[`conteneur/lisez_moi.md`](../../conteneur/lisez_moi.md). Les clés naissent au premier démarrage, dans les volumes ;
les volumes sont le serveur : ce sont eux qu'on sauvegarde. Les commandes de ce guide s'y lancent par
`docker exec plisur plisur-admin …`. [Podman 5.8 sur Fedora 44, SELinux strict : 14 vérifications sur 14]

Les fichiers que lisent ces commandes (`--cle-ssh`, `--destinataires`, `compte importer`, `autorite installer`)
doivent être **dans** le conteneur : `docker cp dupont.pub plisur:/tmp/dupont.pub`, puis
`docker exec plisur plisur-admin compte creer dupont --cle-ssh /tmp/dupont.pub`. [essayé tel quel le 24/12, image du
serveur de main]

## 4. Brancher OpenSSH

Avant tout, les administrateurs. Le serveur refusera ensuite toute connexion par mot de passe et toute clé qui n'est
pas Ed25519. Choisissez le groupe des administrateurs (`sudo` sous Debian et Ubuntu, `wheel` sous Fedora, ou un groupe à
vous) et, pour chacun de ses membres :

- sa clé publique Ed25519 dans `~/.ssh/authorized_keys` (`ssh-keygen -t ed25519` sur son poste) ;
- un mot de passe actif, ou `*` s'il se connecte par clé seule : `sudo usermod -p '*' <nom>`. OpenSSH tourne sans PAM
  (`UsePAM no`) et refuse alors un compte verrouillé (`!`), même avec la bonne clé [constat C14].

Gardez d'abord une copie de la configuration actuelle d'OpenSSH : `ssh installer` la remplace sans en garder
(§ 13) :

```sh
sudo cp -p /etc/ssh/sshd_config /etc/ssh/sshd_config.avant_plisur
```

**Fedora (SELinux)** : OpenSSH ne peut écouter sur un autre port que 22 qu'une fois ce port déclaré,
`sudo semanage port -a -t ssh_port_t -p tcp <n>` (paquet `policycoreutils-python-utils`). [essayé le 24/12 sur une
Fedora 44 neuve, SELinux strict : `semanage`, puis `ssh installer --port 2222`, et la dérogation du § 12 sur 2223
déclarée de même ; dépôts par les deux ports, retour au 22 par `--port 22`, aucun refus de SELinux ;
`banc/essais/essai_machine_fedora_port.sh`, 8 vérifications sur 8]

Puis, depuis la console :

```sh
sudo plisur-admin ssh generer --groupe-admin sudo     # affiche la configuration, sans rien changer
sudo plisur-admin ssh installer --groupe-admin sudo   # --port <n> si OpenSSH ne doit pas écouter sur 22
```

Le port choisi reste celui des `ssh installer` suivants (et de `fermer`, `rouvrir`) : pour revenir au 22, relancez
avec `--port 22`.

`ssh installer` essaie d'abord l'enfermement (refus si Landlock manque), vérifie qu'au moins un membre du groupe n'a
pas un mot de passe verrouillé (sinon refus, rien n'est changé), écrit `/etc/ssh/sshd_config`, le fait valider par
`sshd -t`, recharge OpenSSH, puis active l'autocontrôle horaire. Il ne lit pas les clés : vérifiez vous-même que chaque
administrateur a une clé **Ed25519** dans `~/.ssh/authorized_keys`. Root ne peut plus se connecter par SSH
(`PermitRootLogin no`) : si vous administrez en root aujourd'hui, créez d'abord un utilisateur du groupe
d'administration. **Sans `--groupe-admin`, aucun administrateur ne peut plus se
connecter par SSH** : seuls les comptes Plisur le peuvent, et la console reste le seul accès.

L'ANSSI recommande d'administrer hors du port public (doc 06). Avec `--groupe-admin`, les administrateurs entrent par
le même port que les partenaires : limitez au pare-feu les adresses qui peuvent s'y connecter pour administrer, ou
administrez par la console, un VPN ou un réseau séparé.

Avant de fermer la console : ouvrez une **nouvelle** session SSH d'administrateur depuis votre poste et vérifiez
qu'elle aboutit. [banc d'administration, 42 vérifications sur 42 ; reconnexion vérifiée sur chaque machine propre]

En conteneur, il n'y a pas d'administrateur SSH : `docker exec plisur plisur-admin ssh installer`.

## 5. L'empreinte du serveur, à donner à chacun

```sh
ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub     # SHA256:…  (en conteneur : docker logs plisur)
```

Chaque partenaire et chaque utilisateur doit la recevoir **par un autre chemin que la connexion elle-même** : de vive
voix, par courrier, dans le courriel signé qui lui donne son compte. À la première connexion, son logiciel l'affiche ;
il compare. Le client Plisur l'exige dès le départ et ne l'accepte jamais « à la première vue » :

```sh
plisur serveur choisir <hôte> <port> <compte> SHA256:…
```

Si cette empreinte change un jour (serveur réinstallé sans restaurer sa sauvegarde, § 10), tous les clients refusent
de se connecter, et c'est voulu : prévenez-les avant, et donnez la nouvelle.

## 6. Comptes et relations

Un compte, c'est une personne ou un logiciel qui se connecte, avec sa clé SSH Ed25519. Deux sortes :

| Compte | Création | Ce qu'il voit en SFTP |
|---|---|---|
| **déposant** (un partenaire qui vous envoie des fichiers) | `sudo plisur-admin compte creer dupont --cle-ssh dupont.pub` | `/envoyer/<destinataire>/` en écriture seule ; `/accuses/` |
| **destinataire** (qui reçoit) | `sudo plisur-admin compte creer cabinet --cle-ssh cabinet_ssh.pub --reception --destinataires cabinet_age.pub` | en plus : `/recus/`, ses fichiers chiffrés |

Options : `--plisur` est **obligatoire** pour un utilisateur du client Plisur qui **envoie** (`plisur envoyer`) : ses
envois, déjà chiffrés et signés sur son poste, arrivent dans `/plisur/<destinataire>/` (mode B), dossier que seul un
compte `--plisur` voit ; n'oubliez pas sa relation vers chaque destinataire. `--quota <octets>` (50 Gio par défaut)
plafonne ce qui attend, à l'envoi comme à la réception ; il se change ensuite par `plisur-admin compte quota <nom>
<octets>`, et `compte lister` dit où chacun en est. Un destinataire dont la boîte est pleine ne perd rien : les dépôts
attendent chez le déposant et partent dès qu'il a retiré ses fichiers. Un déposant au plafond est refusé ; WinSCP et le
client Plisur disent pourquoi, `sftp` d'OpenSSH affiche seulement « Failure ». `verifier` vous avertit à 80 %. `--taille-max <octets>` limite un dépôt
(10 Gio par défaut).

**Les clés d'un destinataire.** Le fichier `--destinataires` contient ses **deux** clés de réception, une par ligne :
celle de son identité et celle de son kit de récupération. Le plus simple : dans sa fenêtre Plisur, Échanger, onglet **Serveur**,
« Enregistrer mes clés » (ou `plisur identite exporter <dossier>`) écrit les deux fichiers à vous remettre. Assurez-vous
qu'ils viennent bien de lui : qui les remplacerait recevrait ses fichiers. À la main, il trouve ses clés de réception sur
sa carte de contact (`plisur identite carte`, lignes `age:` et `recuperation:`) :

```sh
# sur le poste du destinataire, qui vous remet le fichier (il ne contient que des clés publiques)
plisur identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > cabinet_age.pub
plisur identite cle-ssh > cabinet_ssh.pub
```

Sous Windows, ni `grep` ni `cut`, et le `>` de Windows PowerShell 5.1 écrit de l'UTF-16, que `plisur-admin` refuse.
Sur le poste du destinataire, dans PowerShell :

```powershell
plisur identite carte | Where-Object { $_ -match '^(age|recuperation): ' } |
  ForEach-Object { ($_ -split ' ', 2)[1] } | Set-Content -Encoding ascii cabinet_age.pub
plisur identite cle-ssh | Set-Content -Encoding ascii cabinet_ssh.pub
```

[essayées telles quelles le 24/12 dans Windows Sandbox, Windows PowerShell 5.1, `plisur` trouvé par le PATH que pose
l'installation : fichiers en ASCII, acceptés par `compte creer`, puis réception et ouverture du premier fichier]

Avec la seule ligne `age:`, tout irait bien jusqu'au jour où il perd son poste : son kit de récupération ne pourrait
pas rouvrir les fichiers reçus par dépôt simple (mode A), qui n'auraient pas été chiffrés pour lui. [banc : client,
17 vérifications sur 17]

**Les relations** disent qui peut déposer pour qui :

```sh
sudo plisur-admin relation ajouter dupont cabinet     # dupont peut déposer pour cabinet
sudo plisur-admin relation lister dupont
sudo plisur-admin relation retirer dupont cabinet
sudo plisur-admin compte lister
```

Ce que vous remettez à un partenaire : l'adresse du serveur, le port, son nom de compte, l'empreinte du § 5, et le
[guide du partenaire](guide_partenaire.md).

À qui se sert du **client Plisur**, remettez plutôt un seul fichier, qui contient tout cela et la clé des accusés (§ 7) :

```sh
sudo plisur-admin compte connexion cabinet --adresse sftp.example.fr > connexion_cabinet.txt
```

Le port est celui de la configuration ; `--port <n>` donne celui que vos utilisateurs joignent, s'il diffère (conteneur,
redirection). Rien n'y est secret, mais qui le changerait en route pourrait y mettre son propre serveur : dites donc
**l'empreinte de vive voix ou sur papier** (la commande la rappelle), le client la fait comparer avant d'enregistrer.
[banc : client, `fichier_de_connexion`]

**Révoquer un compte** (partenaire qui part, clé perdue ou volée) :

```sh
sudo plisur-admin compte revoquer dupont    # refusé dès la connexion suivante, sessions ouvertes coupées
sudo plisur-admin compte retablir dupont    # l'inverse
```

Rien n'est effacé : ses dépôts déjà remis restent chez leurs destinataires, ses accusés restent sur le serveur.
`relation retirer` ne fait qu'empêcher de nouveaux dépôts vers un destinataire : le compte se connecte encore et lit
`/accuses` et `/recus`. [banc : plisur-admin, révocation, 2 vérifications]

**Changer les clés d'un compte** (poste perdu, poste neuf, clé remplacée) :

```sh
sudo plisur-admin compte cle-ssh cabinet cabinet_ssh.pub              # l'ancienne clé est refusée, ses sessions coupées
sudo plisur-admin compte destinataires cabinet cabinet_age.pub        # clés de réception des dépôts suivants
sudo plisur-admin compte cle-ssh cabinet winscp.pub --ajouter         # une clé de plus, les autres restent
```

Rien ne s'écrit si une clé est refusée. Si le compte avait été révoqué, rétablissez-le ensuite. Les dépôts qui
attendent déjà ne s'ouvrent qu'avec les anciennes clés de réception : le destinataire les relève avec son kit de
récupération. Un compte à certificats seulement (« Certificats de courte durée », plus bas) n'a pas de clé SSH à changer. `--ajouter`
sert au destinataire qui relève aussi `/recus` avec WinSCP (guide du destinataire § 9). [banc : plisur-admin, clés
remplacées, 2 vérifications] Un compte
a au plus 32 clés de réception : au-delà, ses dépôts sont refusés, car l'en-tête chiffré dépasserait ce que le client
accepte d'ouvrir (64 Kio).

### Importer les comptes depuis l'annuaire

Pour créer de nombreux comptes d'un coup, exportez-les de l'annuaire (Active Directory, LDAP) ou d'un tableur dans un
fichier CSV. Le serveur ne se branche jamais sur l'annuaire : il lit ce fichier une fois.

```text
"nom";"cle_ssh";"reception";"destinataires"
"dupont";"ssh-ed25519 AAAAC3Nz… poste de dupont";"non";""
"cabinet";"ssh-ed25519 AAAAC3Nz…";"oui";"age1pq1… age1pq1…"
```

Séparateur `;` ou `,`, guillemets facultatifs (c'est le format d'`Export-Csv -Delimiter ';'` sous PowerShell).
Colonnes : `nom` (obligatoire, en minuscules), `cle_ssh`, `certificat` (`oui` : compte à certificats seulement, sans
`cle_ssh`), `reception`, `destinataires` (les deux clés de réception, séparées par une espace), `plisur`, `taille_max`
(en octets). Toute autre colonne est refusée : retirez du fichier ce que l'annuaire exporte en plus.

```sh
sudo plisur-admin compte importer comptes.csv --essai   # contrôle tout, ne crée rien
sudo plisur-admin compte importer comptes.csv
```

Chaque ligne passe les contrôles de `compte creer` avant que le premier compte ne soit créé : une seule ligne refusée,
et rien n'est créé (toutes les lignes fautives sont listées). Un compte qui existe déjà est laissé tel quel : relancer
l'import après avoir ajouté des lignes ne crée que les nouveaux. Les relations restent à ajouter (`relation ajouter`).
[banc : plisur-admin, import, 3 vérifications]

Depuis Active Directory, si les clés SSH y sont rangées dans un attribut (ici `sshPublicKey`, ajouté au schéma ; le nom
dépend de votre annuaire), sur un poste qui a les outils RSAT :

```powershell
Get-ADGroupMember "Partenaires Plisur" | Get-ADUser -Properties sshPublicKey |
  Select-Object @{n='nom';e={$_.SamAccountName.ToLower() -replace '[^a-z0-9_-]','_'}}, @{n='cle_ssh';e={$_.sshPublicKey}} |
  Export-Csv comptes.csv -Delimiter ';' -NoTypeInformation -Encoding UTF8
```

Un nom de compte fait 2 à 32 caractères, commence par une minuscule, puis n'a que des minuscules, chiffres, `_` et
`-` (d'où le remplacement de `jean.dupont` par `jean_dupont`). Sont réservés : `admin`, `support`, `administrateur`,
les noms système et tout nom qui commence par `plisur` ; le nom ne doit pas déjà exister comme utilisateur du serveur.
`sshPublicKey` peut porter plusieurs clés : l'export ci-dessus garderait alors le nom du type au lieu de la clé ;
prenez la première avec `@{n='cle_ssh';e={$_.sshPublicKey | Select-Object -First 1}}`. Pas encore essayé contre un vrai annuaire ; un fichier de cette forme (guillemets, `;`, marque UTF-8)
l'a été.

### Certificats de courte durée (option)

Pour qu'une clé volée ne serve que quelques heures, une autorité du cabinet signe les clés des comptes pour une durée
courte. Sa clé privée reste hors ligne (un poste débranché, une clé matérielle) ; le serveur n'en connaît que la partie
publique, et elle ne vaut que pour les comptes Plisur, pas pour les administrateurs.

```sh
ssh-keygen -t ed25519 -f ac_cabinet                  # une fois, sur le poste de l'autorité ; ac_cabinet reste hors ligne
sudo plisur-admin autorite installer ac_cabinet.pub  # sur le serveur : OpenSSH reconfiguré, validé, rechargé
ssh-keygen -s ac_cabinet -I dupont@poste -n dupont -V +8h dupont.pub    # à chaque demande : dupont-cert.pub
```

Le certificat porte le nom du compte (`-n`) : émis pour un autre compte, il est refusé ; expiré, refusé ; signé par une
autre autorité, refusé. Le partenaire le pose à côté de sa clé (`dupont-cert.pub` près de `dupont`) : OpenSSH le
présente de lui-même. Une clé donnée à la création du compte (`--cle-ssh`) reste acceptée sans limite de durée :
pour qu'un compte n'entre que par certificat, créez-le avec `--certificat` au lieu de `--cle-ssh`
(`sudo plisur-admin compte creer dupont --certificat`, refusé tant qu'aucune autorité n'est installée). Il n'a alors
aucune clé posée, et une clé volée ne sert que jusqu'à l'expiration de son certificat.

Une clé perdue ou volée se révoque : `sudo plisur-admin autorite revoquer dupont.pub` (la clé, pas le certificat). Elle
est refusée dès la connexion suivante, même avec un certificat encore valide, sans recharger OpenSSH.
`plisur-admin autorite voir` montre l'autorité et le nombre de clés révoquées ; `plisur-admin verifier` contrôle les
deux fichiers et leur dossier : absents ou modifiables par un autre que root, c'est critique (OpenSSH refuserait toute
clé, ou une autre autorité pourrait être posée). [banc : autorité, 12 vérifications sur 12]

L'horloge du serveur décide de ce qui est expiré : `plisur-admin verifier` contrôle aussi l'heure et sa synchronisation
(§ 8) ; une horloge déréglée refuse des certificats valides ou en accepte d'expirés. Changer d'autorité (clé privée
perdue ou soupçonnée) : générer une nouvelle paire et relancer `autorite installer` avec la nouvelle partie publique ;
tous les certificats déjà émis cessent aussitôt de valoir. `/etc/plisur/autorite` fait partie de la sauvegarde ; après
une restauration sur un serveur neuf, le `ssh installer` du § 10 remet l'autorité dans la configuration d'OpenSSH.

## 7. La clé des accusés

Pour chaque fichier remis, le facteur signe un accusé de réception, rangé dans `/accuses/` du déposant : qui a
déposé, pour qui, quand, la taille et l'empreinte du fichier chiffré, le maillon du journal qui l'inscrit ; jamais le
nom du fichier ni son contenu. La clé qui signe est née à l'installation, sur le serveur, et
n'en sort que dans `secrets.tar`, l'archive des secrets de la sauvegarde (§ 10) (signature hybride Ed25519 +
ML-DSA-65).

- **Sa partie publique**, à donner aux utilisateurs du client Plisur pour qu'ils vérifient leurs accusés :
  `/etc/plisur/facteur/cle_accuses.pub` (une ligne `plisur-accuses-hybride:…`). Chez eux :
  `plisur serveur cle-accuses cle_accuses.pub`, puis `plisur accuses`. Le client affiche alors un identifiant de la
  clé : comparez-le, de vive voix, à celui que donne `sudo plisur-admin facteur preparer` (la ligne « identifiant »),
  qui garde la clé existante.
- **Vérifier un accusé** qu'on vous présente : `plisur-admin accuse verifier <fichier>`.
- **La changer** (chaque année, ou au moindre doute) : `sudo plisur-admin facteur rotation`. Les anciennes parties
  publiques sont gardées dans `/etc/plisur/facteur/anciennes/` : les accusés déjà rendus restent vérifiables. Donnez
  la nouvelle partie publique aux utilisateurs du client, avec le fichier de l'ancienne
  (`/etc/plisur/facteur/anciennes/`) : il dit le dernier maillon qu'elle a pu signer, et leur client
  (`plisur serveur cle-accuses`, pour chaque fichier) refuse alors un accusé plus récent à son nom. [banc du facteur : rotation, accusé d'avant vérifié]

## 8. Surveiller

`plisur-admin verifier` tourne au démarrage puis chaque heure (en conteneur, la première fois au bout d'une heure :
lancez-le à la main après `ssh installer`, `docker exec plisur plisur-admin verifier`) : il relit la configuration effective d'OpenSSH
(`sshd -T`), les comptes, les droits, l'enfermement, et les compare à ce qu'ils doivent être. Au moindre écart
critique, il **ferme le service aux comptes** (les administrateurs entrent toujours) et le dit.

Il compare aussi les binaires de Plisur aux empreintes que le paquet a posées (`/usr/share/plisur/empreintes.sha256`) :
un binaire modifié, même d'un octet, est critique. Ce contrôle dit qu'un binaire n'a pas changé depuis l'installation
du paquet ; il ne protège pas d'un administrateur qui réécrirait ensemble le binaire et le manifeste. Pour cela,
comparez les programmes à ceux de la version publiée, reconstruits à l'identique (`publication/verifier_reproductible.sh`).
Installé hors paquet (conteneur, compilation à la main), il n'y a pas de manifeste : `verifier` l'avertit.
[banc : paquets, un octet changé dans le facteur, vu sur Debian 13, Ubuntu 26.04 et Fedora 43]

```sh
sudo plisur-admin verifier --sans-fermer    # contrôle seul, ne ferme rien ; --json pour un outil, --syslog pour le journal système
sudo plisur-admin verifier                  # contrôle et, au moindre écart critique, fermeture (après ssh installer seulement)
sudo plisur-admin verifier --alerter        # journal système, et courriel à root s'il y a une messagerie locale ; une fois par situation et par jour
sudo plisur-admin rouvrir                   # après avoir corrigé la cause d'une fermeture
sudo plisur-admin diagnostic                # état complet, sans aucun secret : à joindre à une demande d'aide
```

## 9. Le journal

Chaque remise est inscrite dans un journal chaîné (`/var/lib/plisur/journal/`) : retirer ou modifier une ligne casse
la chaîne.

```sh
sudo plisur-admin journal verifier                    # la chaîne est intacte
sudo plisur-admin journal exporter --depuis <n>       # lignes JSON pour un SIEM, sans nom ni empreinte de fichier
```

Root peut réécrire tout le journal en recalculant sa chaîne : seule une copie gardée ailleurs le montre. Chaque heure,
`plisur-journal-copie.timer` envoie au journal système les maillons pas encore envoyés
(`plisur-admin journal exporter --syslog`, ni nom ni empreinte de fichier). En conteneur, ils sortent dans
`docker logs`, en JSON. Faites-les suivre vers une autre machine
par votre relais syslog ou l'agent de votre SIEM ; avec rsyslog (`apt install rsyslog`), une ligne dans
`/etc/rsyslog.d/plisur.conf`, où `@@` veut dire TCP :

```text
:programname, isequal, "plisur-journal" @@journaux.example.fr:514
```

Pour comparer, récupérez dans un fichier les lignes gardées là-bas, puis :

```sh
sudo plisur-admin journal verifier --copie copie.txt   # une empreinte qui diffère : journal réécrit à partir de ce maillon
```

Durées de conservation, dans `/etc/plisur/conservation.txt` (en jours ; 0 : jamais effacé ; fichier absent : ces
valeurs) :

```text
# fichiers : un fichier remis mais jamais retiré par son destinataire
fichiers = 30
# traces : les maillons du journal, et l'accusé de chacun (la CNIL recommande de six mois à un an)
traces = 365
```

Si l'heure du serveur a sauté de plus de sept jours depuis la dernière passe, ou a reculé, la conservation n'efface
rien cette fois-là et le dit (`AVIS`) : une horloge fausse ferait passer des fichiers récents pour périmés. Si le saut
est normal (serveur resté éteint), la passe du lendemain reprend.

Un commentaire se met sur sa propre ligne : un `#` en fin de ligne est refusé, et rien n'est alors effacé
(`plisur-admin verifier` le signale).

Le courriel ne part que si une messagerie locale fournit `/usr/sbin/sendmail` (Postfix, msmtp…), et il reste dans la
boîte de root sauf si vous la redirigez vers une vraie adresse (`/etc/aliases`). Les installations minimales de Debian
et de Fedora n'en ont pas : surveillez alors le journal système (`--syslog`, gravité `crit`) ou branchez `--json` sur
votre supervision.

Le service `plisur-verifier` tourne **sans réseau** : un programme qui livre lui-même le message au loin (msmtp, ssmtp)
y échoue, même s'il marche à la main. Il faut une messagerie qui met en file et livre par son propre service (Postfix,
Exim). [raisonné d'après l'unité systemd (`PrivateNetwork=yes`), pas encore essayé avec Postfix] Vérifiez en provoquant
une alerte, ou fiez-vous au journal système, qui marche partout.

## 10. Sauvegarder, restaurer

```sh
sudo plisur-admin sauvegarde /chemin/vers/un/dossier/neuf
```

Elle écrit `donnees.tar` (configuration, comptes, fichiers en attente, accusés, journal : aucun contenu de fichier
lisible sans les clés des destinataires ; les métadonnées, elles, le sont : comptes, relations, et dans le journal
qui a envoyé à qui, quand, quelle taille ; et il contient les clés de réception et les clés SSH autorisées, que
personne ne doit pouvoir retoucher), `secrets.tar` (la clé des accusés et les clés d'hôte SSH) et
`empreintes.txt`. **Rangez `secrets.tar` à part, chiffré, jamais avec `donnees.tar`** : qui le vole peut se faire
passer pour votre serveur. Par exemple `gpg --symmetric --cipher-algo AES256 secrets.tar` (une phrase de passe vous est
demandée), puis `shred -u secrets.tar` pour effacer l'original. [essayé le 24/12, GnuPG 2.4.7 de Debian 13, la phrase
passée par un fichier au lieu du clavier : chiffré en AES-256, original effacé, déchiffré identique (empreinte de
`empreintes.txt`), une mauvaise phrase refusée]

Sur un serveur neuf, après l'installation du paquet (§ 3) et **avant** de créer le moindre compte :

```sh
sudo plisur-admin restaurer /chemin/de/la/sauvegarde
sudo plisur-admin ssh installer --groupe-admin sudo
```

**Les empreintes ne protègent que d'une archive abîmée, pas d'une archive retouchée** : `empreintes.txt` est rangé à
côté, et qui modifie `donnees.tar` peut le refaire. Celui qui pourrait écrire sur le support de sauvegarde pourrait
ainsi remplacer les clés de réception d'un compte, et faire chiffrer pour lui les dépôts suivants. Chiffrez donc
**aussi** `donnees.tar` (`gpg --symmetric`, comme ci-dessus : à l'ouverture, gpg refuse une archive retouchée), ou
gardez une copie de `empreintes.txt` hors du support, à comparer avant de restaurer.

`restaurer` vérifie avant de rien changer (empreintes, contenu des archives : ni lien, ni `..`, ni setuid, ni fichier
modifiable par tous), recrée les utilisateurs des
comptes, puis remet données, clé des accusés et clés d'hôte : les clients reconnaissent le serveur, les accusés d'avant
se vérifient, les dépôts en attente sont remis. La clé des accusés que le paquet vient de créer, jamais utilisée, est
remplacée par celle de la sauvegarde ; un serveur qui a déjà des comptes ou un journal est refusé. La configuration
d'OpenSSH ne se restaure pas : elle se régénère (`ssh installer`). [banc : sauvegarde, 9 vérifications sur 9]

Copie distante du journal (§ 9) : `/var/lib/plisur/journal_envoye` n'est pas dans la sauvegarde, et `restaurer`
refuse une machine où il existe déjà (la copie a été alimentée depuis elle). Après une restauration, le prochain envoi
repart du premier maillon gardé, par lots de 5 000 : la copie reçoit des lignes en double, identiques, que
`journal verifier --copie` accepte. `restaurer` note aussi une **marque de restauration** (tête du journal restauré,
heure de la restauration) que ce premier envoi porte à la copie avant les maillons.

Si la sauvegarde est plus ancienne que la copie, celle-ci contient des maillons inscrits depuis, perdus avec la
restauration, et les remises suivantes reprennent leurs numéros avec d'autres empreintes. `--copie` reste alors en
CRITIQUE et dit la restauration déclarée, avec son heure : une marque seule ne prouve rien, car celui qui réécrirait
le journal pourrait en envoyer une. Si c'est bien vous qui avez restauré à cette heure-là, confirmez-le :

```sh
sudo plisur-admin journal verifier --copie copie.jsonl --restauration <heure donnée par la ligne CRITIQUE>
```

La copie est alors comparée en deux époques : avant la marque, jusqu'à la tête restaurée ; après, en entier. Les
maillons reçus après la sauvegarde sont dits perdus (AVERT, avec leurs numéros) : ce sont les remises à reconstituer
d'après les accusés que les déposants ont reçus. Si la tête restaurée n'est pas celle que la copie avait reçue, la
sauvegarde a été modifiée : CRITIQUE. Une seule restauration est prise en charge par copie : après une seconde,
ouvrez une nouvelle copie distante et gardez l'ancienne comme pièce. [banc : sauvegarde, 2 vérifications]

En conteneur : sauvegardez les quatre volumes, ou ajoutez au lancement un dossier monté
(`-v /srv/sauvegardes/plisur:/sauvegarde`) et lancez `docker exec plisur plisur-admin sauvegarde /sauvegarde/<date>`.
[essayé tel quel le 24/12 : `donnees.tar`, `secrets.tar` et `empreintes.txt` écrits dans le dossier de l'hôte]

## 11. Mettre à jour

- **Paquet** : `sudo apt upgrade` ou `sudo dnf upgrade`. Le paquet lance `plisur-admin migrer`, qui met les comptes au
  format de la nouvelle version sans rien effacer ; à lancer à la main après une installation faite autrement.
- **Conteneur** : reconstruisez l'image (`docker build`, [`conteneur/lisez_moi.md`](../../conteneur/lisez_moi.md)),
  arrêtez et retirez l'ancien conteneur (`docker stop plisur && docker rm plisur`), relancez la même commande
  `docker run` avec **les mêmes volumes** (clés, comptes et journal sont gardés). À chaque démarrage, l'image lance
  `plisur-admin migrer` : le nouveau conteneur n'a pas les utilisateurs des comptes (`/etc/passwd` est dans l'image,
  pas dans un volume), `migrer` les recrée, chacun avec l'UID que garde son espace, puis met le reste au format de la
  nouvelle version. Lisez son bilan dans `docker logs plisur` : une ligne « À FAIRE » est à régler avant d'annoncer le
  serveur à vos partenaires. [`cargo xtask conteneur` : conteneur neuf sur les mêmes volumes, mêmes UID, mêmes clés,
  `verifier` sans critique, dépôt accepté ; avant ce correctif, essayé à la main le 24/12, le conteneur neuf refusait
  tous les comptes : constat C20]
- Après une mise à jour d'OpenSSH par le système, `verifier` tourne aussitôt.
- Activez les mises à jour de sécurité automatiques du système : `unattended-upgrades` sous Debian et Ubuntu,
  `dnf-automatic` sous Fedora.

## 12. Un partenaire dont le logiciel n'a pas le post-quantique

Préférez lui faire changer de logiciel (le [guide du partenaire](guide_partenaire.md) dit lesquels conviennent). En
dernier recours, la dérogation D9, désactivée par défaut, ouvre une seconde instance d'OpenSSH sur un port à part, qui
accepte aussi l'échange classique, pour les seuls comptes autorisés :

```sh
sudo plisur-admin derogation activer --port 2222
sudo plisur-admin compte compat dupont oui
sudo plisur-admin derogation desactiver        # dès qu'il n'en a plus besoin
```

Ses dépôts sont marqués « transport classique » au journal, dans l'accusé et dans le manifeste, et une bannière le
prévient avant la connexion. [banc : dérogation, 10 vérifications sur 10]

## 13. Retirer Plisur

`sudo apt remove plisur` (ou `purge`), `sudo dnf remove plisur` : les minuteries s'arrêtent, **rien n'est effacé**
(comptes, clés, journal, fichiers déposés), ni les utilisateurs. Effacer reste votre décision. La configuration
d'OpenSSH écrite par `ssh installer` reste en place : remettez la vôtre (`/etc/ssh/sshd_config.avant_plisur`, § 4)
et rechargez OpenSSH avant de retirer le paquet.

## 14. Quand ça ne va pas

| Ce que vous voyez | Ce qu'il faut faire |
|---|---|
| `ssh installer` : « installation refusée : aucun membre du groupe … ne pourrait se reconnecter » | § 4 : clé dans `authorized_keys` et `usermod -p '*' <nom>` |
| Un partenaire : « no matching key exchange method found » | son logiciel n'a pas le post-quantique : guide du partenaire, § 1 ; en dernier recours § 12 |
| Un partenaire : « Permission denied (publickey) » | sa clé n'est pas Ed25519, ou ce n'est pas celle du compte (`/etc/plisur/cles/<compte>`) |
| Les comptes ne se connectent plus, les administrateurs si | `verifier` a fermé le service : `sudo plisur-admin verifier` dit pourquoi ; corriger, puis `rouvrir` |
| `CRITIQUE integrite … modifié` | un binaire de Plisur a changé depuis l'installation : ne rouvrez pas ; cherchez qui l'a modifié (journal système), réinstallez le paquet de la version publiée après avoir vérifié sa signature (§ 2) (`apt install --reinstall plisur`, `dnf reinstall plisur`), puis `verifier` et `rouvrir` |
| `REPARE …` dans la sortie du facteur, ou un avertissement `journal` de `verifier` sur une dernière ligne coupée | une coupure (courant, disque plein) a interrompu une écriture : la tournée suivante met la ligne coupée de côté et refait l'inscription. Rien à faire, sauf libérer de la place si le disque était plein |
| En conteneur, une ligne `ALERTE plisur : …` dans `docker logs` | la ligne au-dessus dit pourquoi ; `docker exec plisur plisur-admin verifier --sans-fermer` pour l'état complet |
| `restaurer` : « serveur pas neuf » | des comptes, un journal ou d'anciennes clés des accusés existent : restaurez sur un serveur neuf |
| Un partenaire : « Too many authentication failures » | son agent SSH propose d'autres clés avant la bonne : `-o IdentitiesOnly=yes` (guide du partenaire, § 6) |
| Un compte à certificats est refusé alors que sa clé est la bonne | certificat expiré, émis pour un autre compte, ou clé révoquée : § 6, « Certificats de courte durée » |
| Un compte seul est refusé dès la connexion | il est révoqué (`compte revoquer`) : `sudo plisur-admin compte retablir <nom>` s'il doit revenir |
| La connexion s'ouvre, mais les transferts se figent au milieu | un lien du chemin réduit la MTU et filtre l'ICMP : réglez le MSS sur le routeur, par exemple `nft add rule inet filter forward tcp flags syn tcp option maxseg size set rt mtu` [règle acceptée par nftables 1.1.3, Debian 13 ; son effet sur un vrai lien à MTU réduite : pas encore essayé] |

Une faille à signaler : [`SECURITY.md`](../../SECURITY.md), jamais dans un ticket public.
