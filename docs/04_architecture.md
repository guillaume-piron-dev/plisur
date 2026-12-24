# 04 — Architecture proposée (à valider avant tout code)

Nom : **Plisur** (`plisur-sftp`, `plisur-facteur`, `plisur-admin`, client `plisur`), choisi le 23/12/2026 ([doc 22](22_choix_du_nom.md)) ;
nom de travail jusque-là : « Coffre ».

## 1. Les décisions structurantes

| Code | Décision | Pourquoi (doc 02) | Alternative écartée |
|---|---|---|---|
| D1 | La partie exposée au réseau est **OpenSSH seul** (version de la distribution, ≥ 10.0). Notre code ne s'exécute qu'**après** l'authentification. | Leçon 1 : les failles graves sont avant authentification ; Erlang/OTP et russh montrent qu'un code SSH neuf y est fragile. | Serveur SSH complet en Rust (`russh`) : plus de contrôle, mais surface pré-authentification neuve et encore instable en 2026. |
| D2 | Le serveur **ne stocke jamais un fichier en clair** et ne détient **aucune clé privée** capable de les lire. | Leçon 5 : le serveur finira compromis un jour. | Chiffrement « au repos » avec une clé du serveur : inutile si le serveur est pris. |
| D3 | **SFTP uniquement** en v1 : pas d'HTTP, pas d'interface web, pas de FTP/FTPS, pas d'AS2, pas de commandes SSH, pas de partage public. | Leçon 2. | Portail web : demandé par les clients, mais c'est là que MOVEit, CrushFTP, ShareFile ont cédé. À rediscuter après audit de la v1. |
| D4 | **Administration locale** en ligne de commande (`plisur-admin`), rien d'écoutant sur le réseau. | GoAnywhere, ShareFile. | Console web d'administration. |
| D5 | **Un utilisateur système par compte**, et chaque processus s'enferme lui-même (Landlock + seccomp) avant de lire la moindre donnée du client. | CrushFTP VFS, SFTPGo 2026 : l'isolation par des chaînes de caractères échoue. | Un seul utilisateur système et une isolation applicative. |
| D6 | Rust pour tout notre code, `unsafe` interdit dans nos crates, à deux exceptions nommées : `plisur_dpapi`, seul crate qui appelle Windows (trois blocs `unsafe` justifiés sur place), et `plisur_interface` en `deny`, parce que le code généré par Slint s'annote lui-même `#[allow(unsafe_code)]`. | Élimine les erreurs mémoire ; Guillaume maîtrise Rust. | — |
| D7 | Format de fichier **age** standard, clés hybrides post-quantiques `age1pq`. | Format simple, audité, interopérable (age, rage, typage). | Format maison : à proscrire. |
| D8 à D10 | Ajoutées le 21/12/2026 après le banc : shell de connexion = `plisur-sftp`, post-quantique obligatoire avec accès classique compte par compte, révocation à double verrou. | Constats du doc 11. | — |

## 2. Les deux façons de déposer (la demande : SFTP pour tous **et** bout en bout pour les petites structures)

### Mode A — « Dépôt aveugle » : n'importe quel client SFTP

Pour l'expéditeur qui n'a rien d'autre qu'un client SFTP à jour (WinSCP, OpenSSH, `lftp`, rclone : liste mesurée au doc 17) ou un script.

```
Expéditeur (WinSCP)  ──SSH post-quantique──▶  sshd (OpenSSH)  ──▶  plisur-sftp (son UID, enfermé)
                                                                      │ chiffre au fil de l'eau
                                                                      │ vers les clés age1pq du destinataire
                                                                      ▼
                                                     /srv/plisur/comptes/<expéditeur>/sortie/<id>.age
                                                                      │
                                     plisur-facteur (UID à part, sans réseau) déplace le chiffré,
                                     signe l'accusé de réception, écrit le journal chaîné
                                                                      ▼
                                                     /srv/plisur/comptes/<destinataire>/entree/<id>.age
```

- Le clair n'existe qu'en mémoire, par blocs de 64 Kio, le temps d'être chiffré. Il n'est jamais écrit sur disque.
- Le nom d'origine, la taille, l'empreinte SHA-256 du clair, le compte déposant et l'heure sont placés dans un
  **manifeste chiffré** séparé, écrit à la fin du dépôt (l'empreinte n'est connue qu'une fois tout le fichier reçu, et
  WinSCP dépose sous un nom temporaire `.filepart` qu'il renomme ensuite) : sur le disque, seuls des identifiants
  aléatoires sont visibles.
- Les comptes « déposants » sont **en écriture seule** : un identifiant volé ne permet de rien lire.
- Limite assumée (M-06) : un attaquant maître du serveur **pendant** un dépôt peut lire ce dépôt.

### Mode B — « Plisur » : chiffré de bout en bout avec le client Plisur

Pour les échanges entre utilisateurs du client Plisur (cabinet et ses clients équipés, deux cabinets entre eux).

- Le client chiffre l'enveloppe **sur le poste de l'expéditeur**, la signe, puis l'envoie par SFTP dans `/plisur/`.
  Il a sa propre pile SSH (`russh`) : échange `mlkem768x25519-sha256` seulement, clé d'hôte épinglée par son empreinte
  (donnée par l'administrateur, jamais acceptée « à la première vue »).
- Chaque morceau est **remis au `CLOSE`** : le client envoie `fsync@openssh.com` avant de fermer, et `plisur-sftp` ne
  répond « OK » qu'une fois le dépôt remis, manifeste écrit (réalisé le 22/12). Sans cette demande, un dépôt complet
  attend le dépôt suivant ou la fin de session (pour le renommage des clients comme WinSCP) : il n'existe alors que
  dans la mémoire de la session, et un serveur qui tombe à ce moment le perdrait alors que le client le croit parti.
- `plisur-sftp` vérifie seulement la forme (en-tête age valide, destinataires post-quantiques uniquement, taille) et
  stocke tel quel. Le serveur ne voit jamais le clair, même pendant le dépôt.
- Le client du destinataire vérifie la signature, déchiffre, et marque les fichiers comme venant d'Internet
  (Mark-of-the-Web) pour que Windows, Office et l'antivirus les traitent avec prudence.

### Retrait des fichiers reçus

- Le destinataire (en pratique le cabinet, équipé du client Plisur) télécharge ses `.age`, les déchiffre localement,
  vérifie enveloppe, signature ou accusé, puis confirme ; le serveur efface alors les chiffrés (ou les garde selon une
  durée de conservation choisie). **Réalisé le 22/12** : `plisur recevoir` télécharge `/recus`, ouvre les envois signés
  (mode B) et les dépôts mode A d'après le manifeste du serveur, range ce qui est ouvert, puis l'efface par `REMOVE`
  (permis au destinataire dans `/recus`, jamais sur un fichier en cours de lecture ; les accusés ne s'effacent pas).
  Un dépôt arrivé par la dérogation D9 est signalé à l'ouverture.
- Pour une machine ou un script : `sftp get` puis `age -d` (ou `plisur ouvrir`) sur la machine qui détient la clé.
- Pour renvoyer un document à quelqu'un qui n'a pas de clé : un **lecteur Plisur gratuit** (réception et
  déchiffrement seulement) ; en dernier recours, une phrase de passe age transmise par téléphone.

## 3. Les composants

| Composant | Rôle | Droits | Surface |
|---|---|---|---|
| `sshd` (OpenSSH, distribution) | réseau, échange de clés, authentification | privilèges séparés par OpenSSH | seul port ouvert |
| `plisur-sftp` | sous-système SFTP forcé (`ForceCommand`), vue virtuelle, chiffrement à la volée, contrôles de forme | UID du compte, Landlock limité à son espace, seccomp (ni `execve`, ni socket réseau) | messages SFTP **d'un utilisateur déjà authentifié** |
| `plisur-facteur` | déplace les chiffrés des boîtes de sortie vers les boîtes d'entrée, signe les accusés, tient le journal chaîné | UID dédié, service systemd durci (`PrivateNetwork=yes`, `ProtectSystem=strict`, `NoNewPrivileges=yes`), clé de signature dans `systemd-creds` / TPM | fichiers chiffrés déposés (lecture de l'en-tête seulement) |
| `plisur-admin` | comptes, relations « qui peut écrire à qui », quotas, génération et **vérification** de la configuration d'OpenSSH, rotation de la clé de signature, export du journal | root, en local | aucune réseau |
| client `plisur` (Windows d'abord) | clés, contacts vérifiés, envoi, réception, kit de récupération | utilisateur | connexion SSH sortante (`russh` côté client), fichiers locaux |
| `plisur-interface` (phase 3) | le client à l'écran, sur la même bibliothèque que `plisur` : création de l'identité ; onglets Envoyer (contact vérifié seulement), Reçus (historique, détail, bandeau D9), Accusés, Contacts (numéro de sécurité, vérification) | utilisateur, sur son poste (Windows, Linux, macOS) | fenêtre locale ; connexion SSH sortante par la bibliothèque |
| `plisur-agent` (EXG-29) | réception automatique vers le dossier d'un logiciel (ERP, GED) : télécharge, vérifie, ouvre sur la machine, efface sur le serveur, dépose chaque fichier d'un coup ; antivirus local en option | utilisateur du service, sur la machine du destinataire (la clé n'en sort jamais) | connexion SSH sortante, dossier de destination, commande antivirus lancée sans shell |
| lecteur `plisur` gratuit | réception et déchiffrement seulement | utilisateur | idem |

## 4. Configuration d'OpenSSH générée par `plisur-admin`

Fichier écrit et testé au lot 1.7 (`crates/plisur_admin/src/ssh.rs`, `plisur-admin ssh generer`). C'est un
`/etc/ssh/sshd_config` **complet**, pas un ajout dans `sshd_config.d/` : rien d'autre n'entre dans la configuration
(le `Subsystem sftp /usr/lib/openssh/sftp-server` de Debian ferait refuser les dépôts par `plisur-sftp`, qui exige
`internal-sftp`), et `plisur-admin verifier` compare `sshd -T` à ce seul fichier. Sortie par défaut :

```
# /etc/ssh/sshd_config généré par plisur-admin (docs/04 § 4) : ne pas modifier à la main, régénérer.
# plisur-admin verifier compare la configuration effective (sshd -T) à ce fichier.
Port 22
HostKey /etc/ssh/ssh_host_ed25519_key

KexAlgorithms mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com
Ciphers aes256-gcm@openssh.com
HostKeyAlgorithms ssh-ed25519
PubkeyAcceptedAlgorithms ssh-ed25519,sk-ssh-ed25519@openssh.com

PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
UsePAM no
AllowGroups plisur-comptes
AuthorizedKeysFile none
PermitUserEnvironment no
DisableForwarding yes
PermitTTY no
PrintMotd no
MaxAuthTries 3
LoginGraceTime 30
LogLevel VERBOSE
Subsystem sftp internal-sftp

# Comptes Plisur (D8) : plisur-sftp est leur shell et leur seule commande.
Match Group plisur-comptes
    AuthenticationMethods publickey
    AuthorizedKeysFile /etc/plisur/cles/%u
    ForceCommand /usr/libexec/plisur/plisur-sftp
    PermitUserRC no
    PermitTunnel no
```

- `--groupe-admin <groupe>` ajoute ce groupe à `AllowGroups` et un bloc `Match Group` où ses membres ont un shell,
  par clé seulement (`.ssh/authorized_keys`). Sans lui, le serveur s'administre à la console.
- Les comptes de `/etc/plisur/revoques.txt` reçoivent `Match User … RefuseConnection yes` avant tout autre bloc (D10).
- Vérifié par `sshd -t` et `sshd -T` d'OpenSSH 10.0p2 (Debian 13) dans `banc/essais/essai_plisur_admin.sh`, joué par
  le workflow « Banc ».
- `KexAlgorithms` n'est pas réglable par compte dans OpenSSH. La dérogation pour un client sans post-quantique passe
  donc par une **seconde instance** de `sshd` sur un autre port, réservée au groupe `plisur-compat`, qui accepte en plus
  `curve25519-sha256`. **Réalisé le 22/12 (#44)** : `plisur-admin derogation activer --port <n>` écrit sa
  configuration (`/etc/ssh/sshd_config_plisur_compat` : mêmes réglages, fermeture et révocations comprises, post-quantique
  proposé d'abord, `SetEnv PLISUR_TRANSPORT=classique`, bannière d'avertissement) et démarre l'unité
  `plisur-sshd-compat.service`, livrée désactivée ; `plisur-admin compte compat <compte> oui|non` ouvre ou ferme l'accès
  d'un compte. Chaque dépôt arrivé par là est marqué « transport classique » : au journal (`remise-classique`, couvert
  par l'empreinte), dans l'accusé signé et dans le manifeste chiffré. `verifier` signale la dérogation active et passe
  en critique si l'instance laisse entrer d'autres comptes, accepte autre chose ou reste ouverte pendant une fermeture.
- `plisur-admin verifier` relit la configuration effective (`sshd -T`) et refuse de démarrer si une règle a dérivé.

## 5. Arborescence sur le serveur

```
/etc/plisur/
    conservation.txt            durées de conservation en jours : fichiers = 30, traces = 365 (ticket #38)
    cles/<compte>               clés SSH publiques autorisées (root:<compte> 0640)
    comptes/<compte>.txt        profil : reception = oui|non, plisur = oui|non, taille_max_depot = <octets>
    destinataires/<compte>.txt  clés age1pq publiques du compte (pour le chiffrement à la réception)
    relations/<compte>.txt      à qui ce compte peut écrire (un destinataire par ligne)
/srv/plisur/comptes/<compte>/   <compte>:plisur-facteur 0710 : seul le facteur y entre, aucun autre compte
    sortie/<destinataire>/      2770 (setgid) : chiffrés en attente de remise, 0640 au groupe du facteur ;
                                préparée par `plisur-admin relation ajouter`
    entree/                     2770 : chiffrés reçus, écrits par le facteur en 0644
    accuses/                    2770 : accusés signés, écrits par le facteur en 0644
/etc/plisur/facteur/            cle_accuses (plisur-facteur, 0400), cle_accuses.pub (0644)
/var/lib/plisur/journal/        plisur-facteur 0750 : journal.txt, chaîné (lecture : root, écriture : plisur-facteur) ;
                                après un retrait par la conservation, première ligne `ancre <numéro> <empreinte>`
```

## 6. Ce que voit l'utilisateur SFTP

```
/envoyer/<destinataire>/   écriture seule : tout fichier déposé ici est chiffré pour <destinataire> (mode A)
/plisur/<destinataire>/    écriture seule : fichiers déjà chiffrés par le client Plisur (mode B)
/recus/                    lecture : vos fichiers reçus (.age) — absent pour un compte « déposant »
/accuses/                  lecture : vos accusés de réception signés
```

Pas de renommage arbitraire, pas de lien symbolique, pas de `chmod`, pas de navigation hors de cette vue.

## 7. Plates-formes

- Serveur : Linux (une distribution avec OpenSSH ≥ 10.0, Debian 13 par exemple, à confirmer), en machine virtuelle
  chez un hébergeur français ou sur un petit serveur dans les locaux. Windows Server plus tard, peut-être jamais.
- Client : Windows 10/11 d'abord (Rust + Slint, que l'auteur pratique déjà), puis macOS et Linux ; une version en
  ligne de commande dès la première itération pour les tests.

## 8. Pourquoi pas plus simple ?

- **« OpenSSH + chroot + chiffrement de disque »** : protège un disque volé, pas un serveur compromis (D2).
- **« SFTPGo bien configuré »** : excellent produit, mais il voit les fichiers en clair, et sa richesse (web, WebDAV,
  partages) est la surface qu'on veut éviter.
- **« Tout en Rust avec russh »** : séduisant, mais on mettrait notre code neuf à l'endroit le plus attaqué (D1).
  Option à réévaluer dans deux ou trois ans selon la maturité de `russh`.
