# Relecture des textes publics de Coffre (agent d'IA séparé)

Relecteur : agent séparé, sans accès au travail antérieur. Date : 23/12/2026. Dépôt lu en lecture seule, dans
l'état `cbf770c` ; aucun fichier du dépôt n'a été modifié, aucun accès au réseau.

**Périmètre relu** : `README.md`, `README.en.md`, `SECURITY.md`, `CONTRIBUTING.md`, `docs/guides/guide_administrateur.md`,
`docs/guides/guide_partenaire.md`, `site/pages/*.html` et `_clients.inc`, `docs/18_parcours_de_bout_en_bout.md`,
`docs/06_exigences_de_securite.md`, `docs/17_compatibilite_clients.md`.

**Méthode** : chaque commande et chaque promesse confrontées au code (`crates/coffre_admin/src/main.rs`,
`crates/coffre_client/src/main.rs` et les modules appelés), aux essais du banc (`banc/essais/*.sh`, `xtask/src/main.rs`),
aux unités systemd, aux scripts des paquets et du conteneur, et au modèle de menaces (doc 03). Le banc n'a pas été
relancé (pas de réseau pour les dépendances). Un seul essai a été lancé : une copie exacte du lecteur de
`conservation.txt` (`/tmp/essai_conservation/main.rs`), qui confirme le constat F2.

**Classement** : **Faux** (un lecteur serait trompé), **Flou** (il serait bloqué ou mal guidé), **Mineur**.

## Bilan

| Catégorie | Nombre |
|---|---|
| Faux | 15 |
| Flou | 15 |
| Mineur | 20 |
| **Total** | **50** |

Les cinq plus importants :

1. **F1** : « même piraté, le serveur n'a rien à livrer », « un administrateur, un pirate ou un hébergeur n'y peuvent
   rien », « pas même vous » : c'est faux pendant un dépôt en mode A et face à un root qui change les clés de réception.
   Le doc 03 le dit, mais pas le README, le site, la FAQ ni le guide du partenaire.
2. **L4** : `coffre-admin verifier` lancé avant `ssh installer` ferme le service et réécrit `sshd_config` sans groupe
   d'administration, ce qui coupe l'accès SSH des administrateurs. En conteneur, le `verifier` horaire ferme le service
   une heure après le démarrage, et le `ssh installer` lancé ensuite le laisse fermé.
3. **F2** : l'exemple de `conservation.txt` du guide est refusé par le programme (commentaires en fin de ligne). Si on
   le copie, aucune durée de conservation n'est appliquée et `verifier` ne donne qu'un avertissement.
4. **F5 et L3** : le site promet la « révocation immédiate » des comptes, alors qu'aucune commande ne révoque ou ne
   retire un compte, ne change sa clé SSH ou les clés de réception d'un destinataire, et que le guide n'en dit rien.
5. **F6** : « le clair ne touche jamais le disque, pas même un instant » et l'exigence EXG-08 (swap et vidages mémoire,
   « `LimitCORE=0`, `prctl(PR_SET_DUMPABLE, 0)` ») : aucune de ces protections n'est dans le code.

Juste derrière : la compatibilité annoncée trop large (F3 FileZilla, F4 « Rien à changer chez vos partenaires ») et
l'absence de guide pour le destinataire qui utilise le client Coffre (L1).

---

## Faux : un lecteur serait trompé

### F1 — « Même piraté, le serveur n'a rien à livrer » : la limite du mode A n'est dite nulle part dans les textes publics

- **Où** : `README.md:14` ; `site/pages/index.html:6` (chapo) et `:37` (carte « Aucune clé sur le serveur ») ;
  `site/pages/aide.html:1` (JSON-LD) et `:16` ; `site/pages/nis2.html:43` (infogérant) ; plus nuancé,
  `docs/guides/guide_partenaire.md:4-5`.
- **Écrit** : « même piraté, le serveur n'a rien à livrer » ; « Un administrateur, un pirate ou un hébergeur n'y
  peuvent rien » ; « Le serveur peut-il lire mes fichiers ? Non. » ; « que personne ne peut lire sur le serveur, pas
  même vous » (adressé à l'infogérant).
- **Pourquoi** : `docs/03_modele_de_menaces.md:59-61` dit l'inverse pour trois cas :
  1. M-06 : en mode A, un attaquant root **pendant** un dépôt lit ce dépôt, car le clair passe en mémoire dans
     `coffre-sftp`.
  2. M-07 : root peut ajouter sa propre clé dans `/etc/coffre/destinataires/<compte>.txt`. `verifier` ne contrôle que
     les propriétaires et les droits de ce fichier, pas son contenu (`verifier.rs:581-618`). Tous les dépôts suivants
     sont alors chiffrés aussi pour lui.
  3. Les métadonnées (qui, quand, quel volume) restent visibles.

  L'infogérant visé par `nis2.html:43` a root : c'est précisément l'attaquant A3.
- **Correction** (README l. 14) : « Chaque fichier y est chiffré dès son arrivée, pour son seul destinataire : un
  serveur piraté ne livre aucun des fichiers déjà déposés. Limite : en dépôt simple (mode A), un attaquant qui tient
  déjà le serveur au moment d'un dépôt peut lire ce dépôt-là ; le client Coffre (mode B) chiffre sur le poste et
  supprime ce cas ([doc 03](docs/03_modele_de_menaces.md) § 4). »
  Pour le site et la FAQ, même idée en une phrase : « Les fichiers stockés sont illisibles pour le serveur, son
  administrateur ou un pirate. Un attaquant qui contrôle déjà le serveur pendant un dépôt simple pourrait lire ce
  dépôt-là ; avec le client Coffre, le fichier part chiffré de votre poste. » Pour `nis2.html:43` : « …des fichiers
  stockés que personne ne peut lire sur le serveur, pas même vous ; pour qu'un administrateur du serveur ne puisse
  jamais voir un fichier, même en transit, vos clients déposent avec le client Coffre. » Ajouter aussi la même limite
  dans la section « Ce qui reste possible, dit honnêtement » de `securite.html`, qui n'en parle pas.

### F2 — L'exemple de `conservation.txt` du guide est refusé par le programme

- **Où** : `docs/guides/guide_administrateur.md:259-262`.
- **Écrit** : `fichiers = 30     # un fichier remis…` et `traces = 365      # les maillons…`.
- **Pourquoi** : `crates/coffre_facteur/src/conservation.rs:66-77` coupe la ligne au `=`, et `jours()` (l. 51-57)
  n'accepte que des chiffres. Le texte « `30     # un fichier…` » est donc refusé. J'ai essayé une copie exacte de ces
  deux fonctions (`/tmp/essai_conservation/main.rs`) sur le bloc du guide. Résultat :
  `Err("ligne 1 : un nombre de jours de 0 à 36500 attendu")`. Sans les commentaires, on obtient `Ok((30, 365))`.
  Conséquence : rien n'est effacé, et `verifier` ne donne qu'un avertissement (`verifier.rs:420-424`), alors que la
  durée de conservation est une obligation RGPD.
- **Correction** :
  ```text
  # fichiers : un fichier remis mais jamais retiré par son destinataire (jours ; 0 : jamais effacé)
  fichiers = 30
  # traces : les maillons du journal, et l'accusé de chacun (la CNIL recommande de six mois à un an)
  traces = 365
  ```
  Ajouter : « Un commentaire se met sur sa propre ligne : un `#` en fin de ligne est refusé, et rien n'est alors
  effacé (`coffre-admin verifier` le signale). » Une autre voie est d'accepter les commentaires en fin de ligne dans le
  code, mais il faut alors le couvrir par un test.

### F3 — FileZilla présenté comme compatible dans le README

- **Où** : `README.md:38` (« WinSCP, FileZilla, `sftp`, scripts : le partenaire n'installe rien ») et `:44`
  (diagramme : « Partenaire : WinSCP, FileZilla, sftp ou client Coffre »).
- **Pourquoi** : `docs/17_compatibilite_clients.md:40` dit « non mesuré… un refus est probable ».
  `guide_partenaire.md:24` dit « ❌ probablement ». `_clients.inc:12` dit « ne pas compter dessus ». `README.md:88`
  lui-même écrit « reste : FileZilla ».
- **Correction** : « WinSCP 6.5+, OpenSSH `sftp`, `lftp`, rclone récent : le partenaire n'installe rien (mode A, dépôt
  aveugle). FileZilla n'est pas encore mesuré (probablement refusé, faute d'échange post-quantique) ». Dans le
  diagramme : « Partenaire : WinSCP, sftp ou client Coffre ».

### F4 — « Rien à changer chez vos partenaires », « les scripts continuent de fonctionner »

- **Où** : `site/pages/index.html:40` ; `site/pages/migration_ftp.html:1` (description : « comptes, scripts et WinSCP
  récent continuent de fonctionner ») ; `README.md:38` (« Compatible avec les outils de tout le monde »).
- **Pourquoi** :
  - Les mots de passe, les clés RSA et les clés ECDSA sont refusés (`guide_partenaire.md:42-43`, `ssh.rs:115`) : chaque
    partenaire doit créer une clé Ed25519 et la remettre.
  - curl, paramiko, asyncssh et tout ce qui repose sur libssh2 échouent (doc 17 l. 37-39 et 55), comme l'OpenSSH livré
    avec Windows. Or ce sont justement ces outils que les ERP et les scripts utilisent souvent.
  - `migration_ftp.html:34` se contredit : « Basculez les scripts. `ftp` devient `sftp -b` ».
  - Les comptes FTP ne se reprennent pas : il faut les recréer, avec des clés (guide § 6).
- **Correction** (index l. 40) : « Peu à changer chez vos partenaires. Ils déposent avec un logiciel SFTP à jour
  (WinSCP 6.5+, OpenSSH 9+) et une clé Ed25519, sans mot de passe. Les scripts qui appellent OpenSSH `sftp` continuent ;
  ceux bâtis sur curl, paramiko ou libssh2 doivent passer par `sftp` ([liste mesurée](/post_quantique.html#clients)). »
  Description de `migration_ftp` : « Passer de FTP à SFTP chiffré : une clé SSH par partenaire, des scripts qui passent
  à `sftp -b`, WinSCP récent sans réglage. Clients compatibles mesurés. » README l. 38 : « Compatible avec les outils
  SFTP à jour ».

### F5 — « Révocation immédiate » : aucune commande ne révoque ni ne retire un compte

- **Où** : `site/pages/nis2.html:31` (« …dépôt seul ou lecture seule, révocation immédiate. » et, côté « ce qui reste à
  vous », « Retirer les comptes des partenaires qui partent »).
- **Pourquoi** :
  - L'aide de `coffre-admin` (`main.rs:37-62`) et son aiguillage (`main.rs:126-630`) n'ont ni `compte revoquer`, ni
    `compte retirer`, ni `compte cle`.
  - Le mécanisme D10 existe : un fichier `/etc/coffre/revoques.txt` produit un bloc `Match User … RefuseConnection`
    (`ssh.rs:153-158`, relu par `verifier.rs:821-831`). Mais aucune commande n'écrit ce fichier, et le guide n'en parle
    pas.
  - `autorite revoquer` ne fonctionne que si une autorité de certificats est installée (`autorite.rs:55-58`).
  - `relation retirer` empêche seulement de nouveaux dépôts : le compte se connecte encore et lit `/accuses` et `/recus`.
- **Correction** : soit ajouter `coffre-admin compte revoquer <nom>` (avant publication), qui ajouterait le nom à
  `revoques.txt`, verrouillerait le mot de passe et relancerait `ssh installer`, avec un essai au banc ; soit écrire
  pour l'instant : « Un compte par partenaire, clé SSH uniquement, dépôt seul ou lecture seule. Le droit de déposer se
  retire sur-le-champ (`relation retirer`) ; la révocation d'un compte se fait à la main pour l'instant (guide de
  l'administrateur, § Révoquer). » Voir L3 pour le texte du guide.

### F6 — EXG-08 et « le clair ne touche jamais le disque, pas même un instant » : swap et vidages mémoire non traités

- **Où** : `docs/06_exigences_de_securite.md:27` ; `site/pages/index.html:36` ; `README.md:35` (« un test vérifie que
  le clair ne touche jamais le disque »).
- **Écrit** (EXG-08) : « Aucun fichier en clair sur le disque…, y compris… échange (swap) et vidages mémoire »,
  vérifié par « `LimitCORE=0`, `prctl(PR_SET_DUMPABLE, 0)` ».
- **Pourquoi** :
  - `grep -rni "dumpable|rlimit|prctl|mlock|swap"` dans `crates/` ne trouve rien, sauf le refus des appels système
    `swapon` et `swapoff` dans le filtre seccomp.
  - `coffre-sftp` est lancé par sshd (`ForceCommand`), pas par une unité systemd : un `LimitCORE` d'unité ne
    s'appliquerait pas.
  - Le filtre seccomp tue le processus (SIGSYS) et le profil `release` fait `panic = "abort"` (`Cargo.toml`). Selon la
    configuration des vidages mémoire du système (par exemple systemd-coredump sous Fedora), un tel arrêt peut écrire
    sur disque la mémoire du processus, qui contient des blocs en clair.
  - Le test `clair_jamais_sur_disque` cherche le témoin dans le système de fichiers, pas dans la swap.
- **Correction** : soit, dans `coffre-sftp` avant la première requête, `prctl(PR_SET_DUMPABLE, 0)` et
  `setrlimit(RLIMIT_CORE, 0)` (par exemple avec le crate `rustix`, sans `unsafe`), avec un test ; soit, d'ici là, dire
  la limite. Dans EXG-08 : « Vérification : témoin cherché sur tout le système de fichiers (fait). Swap et vidages
  mémoire : **pas encore traités** (à faire : `PR_SET_DUMPABLE` et `RLIMIT_CORE` dans `coffre-sftp` ; côté
  administrateur, swap chiffrée ou absente). » Sur le site : « Le fichier est chiffré pendant qu'il arrive : aucun
  fichier en clair n'est écrit sur le disque. » Retirer « pas même un instant ». Ajouter au guide de l'administrateur
  (§ 1) : « Swap chiffrée ou désactivée, et vidages mémoire désactivés (`kernel.core_pattern`, systemd-coredump) :
  sinon un fragment en clair d'un dépôt en cours peut finir sur disque. »

### F7 — EXG-16 annonce des quotas, `PerSourcePenalties` et `MaxStartups` « réglés » : rien de tout cela n'est réglé

- **Où** : `docs/06_exigences_de_securite.md:40`.
- **Écrit** : « Quotas par compte, taille maximale par fichier, espace disque réservé, `PerSourcePenalties` et
  `MaxStartups` réglés » ; la colonne de vérification ajoute « charge et disque plein vérifiés le 22/12 ».
- **Pourquoi** :
  - La configuration générée (`ssh.rs:120-146`) ne contient ni `PerSourcePenalties` ni `MaxStartups` : ce sont les
    valeurs par défaut d'OpenSSH qui s'appliquent.
  - Il n'y a aucun quota par compte (`grep -i quota` ne trouve que le refus de l'appel `quotactl`), ni aucun espace
    disque réservé.
  - `verifier` avertit seulement quand il reste moins d'1 Gio libre (`verifier.rs:724-726`).
  - Seule la taille maximale par dépôt existe (`--taille-max`, 10 Gio par défaut). Un déposant peut donc remplir le
    disque par dépôts successifs.
- **Correction** (EXG-16) : « Taille maximale par fichier (faite, `--taille-max`) ; aucune panique sur une entrée
  (faite) ; `PerSourcePenalties` et `MaxStartups` : valeurs par défaut d'OpenSSH 10, non réglées par Coffre ; quotas
  par compte et espace réservé : **pas encore faits**. » Dans le guide (§ 1 ou § 8) : « Pas encore de quota par
  compte : un déposant peut remplir le disque par dépôts successifs. Mettez `/srv/coffre` sur une partition à part ;
  `verifier` avertit sous 1 Gio libre. »

### F8 — Échange « strict » anti-Terrapin dit « exigé » et « vérifié par `coffre-admin verifier` »

- **Où** : `docs/06_exigences_de_securite.md:32` (« échange « strict » (anti-Terrapin) exigé ») ;
  `docs/05_choix_cryptographiques.md:13` (« vérifié par `coffre-admin verifier` »), hors du périmètre demandé mais lié.
- **Pourquoi** :
  - OpenSSH ne permet pas d'exiger l'échange strict : il l'active seulement si le client l'annonce aussi.
  - `verifier` ne contrôle rien de tel (`verifier.rs:73-99` : ni `kex-strict` ni Terrapin).
  - Le serveur accepte `chacha20-poly1305@openssh.com` (`ssh.rs:36`) et les clients OpenSSH 9.0 à 9.5 (par
    `sntrup761x25519-sha512@openssh.com`, `ssh.rs:10`), qui n'ont pas l'échange strict sauf correctif de leur
    distribution.
  - La seule preuve du banc est que le serveur « annonce » l'échange strict (doc 02 l. 67, doc 11 l. 30).
- **Correction** : « Échange « strict » annoncé par le serveur et utilisé dès que le client le connaît (OpenSSH 9.6+,
  PuTTY et WinSCP récents) ; OpenSSH ne permet pas de l'exiger. » Pour fermer le cas, retirer `chacha20-poly1305` des
  `Ciphers` et garder `aes256-gcm@openssh.com`, que Terrapin ne touche pas. Corriger aussi le doc 05.

### F9 — L'accusé « quand le destinataire a reçu votre fichier » et « votre preuve de dépôt » : ce qu'il prouve n'est pas dit

- **Où** : `docs/guides/guide_partenaire.md:135-141`.
- **Écrit** : « Quand le destinataire a reçu votre fichier…, un accusé signé… apparaît » ; « c'est votre preuve de
  dépôt ».
- **Pourquoi** :
  - L'accusé est écrit par le facteur au moment de la **remise** dans la boîte du destinataire sur le serveur
    (`coffre_facteur/src/accuse.rs:3`), pas quand la personne télécharge ou ouvre le fichier.
  - Il ne contient que l'empreinte et la taille du fichier **chiffré** (`accuse.rs:11-24`), que le partenaire n'a
    jamais vu. Seul, celui-ci ne peut donc ni relier un accusé à son fichier, ni retrouver lequel de ses dépôts du jour
    il couvre, puisque les identifiants sont aléatoires.
  - Le doc 03 (M-08, l. 39) promettait que cette « preuve plus faible » serait « indiquée comme telle ».
- **Correction** : « Quand le serveur a remis votre fichier dans la boîte du destinataire (en général moins d'une
  minute après la fin de votre session), un accusé signé par le serveur apparaît… Il prouve qu'un dépôt de votre
  compte, de cette taille chiffrée, a été remis à ce destinataire à cette heure. Il ne prouve pas que le destinataire
  l'a ouvert. Il ne contient ni le nom ni l'empreinte de votre fichier en clair : pour relier un accusé à un fichier
  précis, notez l'heure de chaque dépôt, ou demandez au destinataire l'empreinte qu'il lit dans le manifeste. Avec le
  client Coffre (mode B), l'accusé est rattaché à chaque envoi. »

### F10 — « `ssh installer`… vérifie qu'au moins un membre du groupe pourra se reconnecter »

- **Où** : `docs/guides/guide_administrateur.md:83-84` (et le tableau du § 14, l. 323).
- **Pourquoi** : `verifier::acces_administrateurs` (`verifier.rs:238-251`) regarde seulement si le mot de passe des
  membres commence par « `!` » dans `/etc/shadow`. Elle ne regarde ni `~/.ssh/authorized_keys`, ni le type de clé. Une
  clé RSA, très courante, passe donc le contrôle et sera refusée. Un groupe qui n'existe pas donne « le groupe est
  vide ». Root n'est pas concerné, puisque `PermitRootLogin no` (`ssh.rs:131`). Sur un VPS administré en root, c'est
  root qui perd son accès.
- **Correction** : « …vérifie qu'au moins un membre du groupe n'a pas un mot de passe verrouillé (sinon refus, rien
  n'est changé). Il ne lit pas les clés : vérifiez vous-même que chaque administrateur a une clé **Ed25519** dans
  `~/.ssh/authorized_keys`. Root ne peut plus se connecter par SSH (`PermitRootLogin no`) : si vous administrez en root
  aujourd'hui, créez d'abord un utilisateur du groupe d'administration. » Côté code, on peut aussi contrôler qu'un
  membre au moins a une ligne `ssh-ed25519` dans son `authorized_keys`.

### F11 — FAQ et tableau des clients : « essayés » et « compatible » pour des versions et un système jamais mesurés

- **Où** : `site/pages/aide.html:14` (« Essayés sur un vrai serveur Coffre : WinSCP 6.5 et plus récent… ; OpenSSH 9.0
  et plus récent sous Linux et macOS ») et `:1` (JSON-LD) ; `site/pages/_clients.inc:7` (« OpenSSH, Linux et macOS —
  Compatible »).
- **Pourquoi** : le doc 17 (l. 30-34) n'a mesuré que WinSCP 6.7.2 et OpenSSH 10.0. `cargo xtask conteneur` mesure en
  plus OpenSSH 9.2 (Debian 12) et 9.6 (Ubuntu 24.04) (`xtask/src/main.rs:466`). Le doc 17 l. 64 dit pour macOS : « rien
  n'est mesuré ici ».
- **Correction** (aide) : « Essayés sur un vrai serveur Coffre : WinSCP 6.7.2 (les versions 6.5 et plus ont l'échange
  post-quantique) ; OpenSSH 9.2, 9.6 et 10.0 sous Linux ; sous Windows, l'OpenSSH publié par Microsoft sur GitHub (10.4) ;
  lftp ; rclone 1.76. macOS : pas encore mesuré (ses OpenSSH 9.x devraient suffire). » Dans `_clients.inc` : séparer
  « OpenSSH, Linux » (Compatible, essayé 9.2, 9.6, 10.0) et « OpenSSH, macOS » (« Non mesuré »).

### F12 — « 28 exigences » : le doc 06 en compte 32

- **Où** : `README.md:87` et `:145`.
- **Pourquoi** : `grep -o "^| EXG-[0-9]*" docs/06_exigences_de_securite.md | sort -u` donne 32 exigences, d'EXG-01 à
  EXG-32.
- **Correction** : « 32 exigences » aux deux endroits (ou ne pas donner de nombre).

### F13 — « 11 clients SFTP essayés » : 10 l'ont été

- **Où** : `README.md:155`.
- **Pourquoi** : le tableau du doc 17 a 11 lignes, mais FileZilla est « non mesuré » (l. 40).
- **Correction** : « 10 clients SFTP essayés sur un vrai serveur Coffre (FileZilla pas encore) : ce qui passe, ce qui
  est refusé et pourquoi ».

### F14 — `CONTRIBUTING.md` : chiffres différents en français et en anglais, et dans la même section

- **Où** : `CONTRIBUTING.md:45-46` (« sous Windows 11, 151 tests sur la machine, les 274 dans le conteneur et le banc
  à 186 sur 186 ») ; `:132` (« Windows 11, 151 native tests, 271 in the container, bench 201/201 ») ; `:26` et `:121`
  (« 201 vérifications »).
- **Pourquoi** : `xtask/src/main.rs:84` attend `TOTAL_ATTENDU = 201` vérifications. 274 contre 271 tests, et 186
  contre 201 vérifications : au moins une des deux versions est périmée.
- **Correction** : donner la même mesure dans les deux langues, par exemple « sous Windows 11 : 151 tests sur la
  machine, 274 dans le conteneur, banc 201 sur 201 (mesuré le …) », après l'avoir remesurée.

### F15 — Doc 18 : tableaux périmés et contradictions internes

- **Où et pourquoi** :
  - `docs/18_parcours_de_bout_en_bout.md:42-44`, client Windows « Télécharger », « Installer sans droits
    d'administrateur », « Premier lancement » : « — / — / l'installeur ». Or `README.md:90` dit « installeur MSI essayé
    sur un Windows neuf ✅ », et `CONTRIBUTING.md:58-62` décrit le MSI par utilisateur et son essai dans Windows Sandbox.
  - `:51`, « Demander de l'aide : — … `coffre diagnostic` côté client » : la commande existe
    (`coffre_client/src/main.rs:125-130`).
  - `:33`, « Manque : alerte (#33), JSON (#39), SIEM (#40) » : c'est fait (`coffre_admin/src/main.rs:12`,
    `alerte.rs`, `siem.rs`, guide § 8-9).
  - `:34`, « Manque : … `coffre-admin migrer` (#32) » : c'est fait (`main.rs:474-487`, postinst).
  - `:29`, « Vérifier ce qu'il a téléchargé : — » : le même document dit au § 3, point 4 (l. 72-75) que c'est fait avec
    une clé jetable, et le guide § 2 donne la marche à suivre.
  - `:168` et `:171-173`, SignPath « incompatible avec la licence commerciale prévue pour le serveur » et « à trancher
    … le 27/12 », alors que `:76` dit « SignPath Foundation (voie choisie le 22/12) » et `README.md:168-169` « aucune
    licence commerciale ».
  - `:55`, « avec le lecteur gratuit » : vocabulaire de la période de vente, alors que tout est gratuit.
- **Correction** : mettre les tableaux § 1 et § 2 à la date du jour (ou les marquer « état au 22/12, 4 h 50 » et
  renvoyer au README pour l'état courant) ; au § 5, écrire « SignPath Foundation : compatible depuis l'abandon de toute
  licence commerciale (22/12) ; voie choisie, demande après la première version publique » ; « lecteur gratuit » → « le
  client Coffre ».

---

## Flou : un lecteur serait bloqué ou mal guidé

### L1 — Aucun guide pour le destinataire qui utilise le client Coffre

- **Où** : `README.md:132-134` (deux guides seulement) ; `README.md:100` (« Le vrai client Windows, installé à partir du
  guide seul ») ; `guide_partenaire.md:89` (« /recus/ … chiffré ») sans dire comment l'ouvrir ; `guide_administrateur.md:122-130`
  (le destinataire n'a que des commandes de ligne de commande).
- **Pourquoi** : le cabinet qui reçoit doit installer le client, créer son identité, imprimer **et vérifier** son kit,
  remettre deux fichiers à l'administrateur, choisir le serveur avec l'empreinte, recevoir et ouvrir ses fichiers,
  ajouter la clé des accusés et vérifier ses contacts. Rien de tout cela n'est réuni dans un guide. `docs/guides/` ne
  contient que `guide_administrateur.md`, `guide_partenaire.md` et `guide_agent_ia.md`. Le README parle d'un « guide »
  sans dire lequel.
- **Correction** : écrire `docs/guides/guide_destinataire.md`, au même niveau d'essai que les deux autres (le parcours
  `installeur/windows/sandbox/dedans_guides.ps1` le fait déjà en grande partie), avec ces sections : installer (MSI,
  SmartScreen, archive Linux ou macOS) ; créer son identité et garder le kit (`coffre identite creer`, `coffre kit
  verifier`) ; ce qu'on remet à l'administrateur (§ L2) ; `coffre serveur choisir` avec l'empreinte reçue par un autre
  chemin ; recevoir et ouvrir (`coffre recevoir --vers`, `--garder`) ; poste perdu (`--kit`) ; envoyer en mode B
  (contact vérifié, compte `--coffre`, voir L11) ; accusés (`coffre serveur cle-accuses`, `coffre accuses`). Puis
  citer ce guide dans le README l. 100 et l. 132.

### L2 — Les commandes du destinataire ne marchent pas sous Windows, et le guide se dit pourtant suivi « mot pour mot »

- **Où** : `guide_administrateur.md:127-130` ; affirmations d'essai `guide_administrateur.md:3-7` et doc 18 l. 31
  (« guides suivis seuls sur un Windows 11 neuf »).
- **Écrit** : `coffre identite carte | grep -E '^(age|recuperation): ' | cut -d' ' -f2 > cabinet_age.pub` et `coffre
  identite cle-ssh > cabinet_ssh.pub`.
- **Pourquoi** : Windows n'a ni `grep` ni `cut`. Dans Windows PowerShell 5.1 (celui de Windows 11), `>` écrit de
  l'UTF-16, que `coffre-admin` refuse en le lisant (`main.rs:108-114`, `read_to_string`). L'essai sous Windows
  contourne le problème avec des commandes qui ne sont pas dans le guide
  (`installeur/windows/sandbox/dedans_guides.ps1:45-47` : `Where-Object … | Set-Content -Encoding ascii`). L'essai
  Linux du guide, lui, crée les clés du destinataire avec `age_essai` et non avec la commande du guide
  (`banc/essais/essai_guide_admin.sh:55-57`) : la commande n'est essayée que par `essai_client_coffre.sh:35`.
- **Correction** : ajouter après le bloc :
  ```powershell
  # Windows (PowerShell), sur le poste du destinataire
  coffre identite carte | Where-Object { $_ -match '^(age|recuperation): ' } |
    ForEach-Object { ($_ -split ' ', 2)[1] } | Set-Content -Encoding ascii cabinet_age.pub
  coffre identite cle-ssh | Set-Content -Encoding ascii cabinet_ssh.pub
  ```
  et nuancer l'en-tête du guide : « …ont été suivies mot pour mot sur une Debian 13 neuve (les clés du destinataire
  y sont créées par l'outil d'essai ; la commande du § 6 est essayée par le banc du client, et sa forme Windows par
  l'essai Windows Sandbox). »

### L3 — Révoquer un compte, le retirer, changer sa clé SSH ou les clés de réception : rien dans le guide

- **Où** : `guide_administrateur.md` § 6 (rien), § 14 (rien) ; lié à F5.
- **Pourquoi** : c'est la première question d'un responsable sécurité (un partenaire qui part, une clé volée, un
  destinataire qui a perdu son poste et refait son identité). Il n'existe aucune commande pour ces cas (`main.rs:37-62`).
  Le seul mécanisme sans autorité est `revoques.txt`, plus un mot de passe verrouillé (D10, `ssh.rs:153-158`, doc 04
  l. 131). Pour changer les clés de réception, il faut aujourd'hui réécrire à la main
  `/etc/coffre/destinataires/<compte>.txt`.
- **Correction** : un § « Révoquer, retirer, changer de clé ». Écrire maintenant ce qui existe, à essayer au banc avant
  publication, ou mieux, ajouter les commandes :
  > **Retirer le droit de déposer** : `sudo coffre-admin relation retirer dupont cabinet` (effet immédiat, même sur une
  > session ouverte : la relation est revérifiée à chaque ouverture et à chaque remise).
  > **Révoquer un compte** (il ne se connecte plus du tout) : ajoutez son nom, une ligne, dans
  > `/etc/coffre/revoques.txt` (fichier à root, 0644), verrouillez son mot de passe (`sudo usermod -L dupont`), puis
  > `sudo coffre-admin ssh installer` : OpenSSH le refuse avant toute authentification. Avec une autorité de
  > certificats, `autorite revoquer <cle.pub>` refuse aussi une clé sans recharger OpenSSH.
  > **Changer sa clé SSH ou les clés de réception d'un destinataire** : pas encore de commande ; [procédure ou ticket].

### L4 — `verifier` lancé avant `ssh installer` coupe les administrateurs ; en conteneur, le service se ferme tout seul au bout d'une heure

- **Où** : `guide_administrateur.md:240` (« `sudo coffre-admin verifier  # à la main` », sans `--sans-fermer`) ;
  `conteneur/lisez_moi.md:16-17` et `conteneur/demarrage.sh:24`, `:35-37`.
- **Pourquoi** :
  - Sans `--sans-fermer`, le moindre constat critique déclenche `verifier::fermer` (`main.rs:328-329`). Cette fonction
    réécrit `/etc/ssh/sshd_config` avec les réglages relus (`verifier.rs:1088-1106`), et le groupe d'administration y
    est absent tant que `ssh installer` n'est pas passé (`ssh.rs:179-190`). La configuration de la distribution donne
    des constats critiques (`kexalgorithms` en tête), donc les administrateurs perdent l'accès SSH.
  - Le code connaît ce danger : `activer_autocontrole` (`verifier.rs:1068-1070`) et `autorite installer`
    (`main.rs:406-419`) s'en gardent, mais pas `verifier`.
  - En conteneur, `demarrage.sh` lance `verifier` toutes les 60 minutes dès le départ, et le lisez-moi fait créer les
    comptes **avant** `ssh installer`. Comme il faut attendre les clés des partenaires, l'heure passe facilement. Le
    service est alors fermé, et `ssh installer` le laisse fermé, puisque `reglages_actuels` relit `fermeture.txt`
    (`verifier.rs:828`). Il faut `rouvrir`, ce que rien n'annonce.
- **Correction** : guide § 8, « `sudo coffre-admin verifier --sans-fermer   # contrôle seul, ne ferme rien` », puis :
  « Sans `--sans-fermer`, un écart critique ferme le service et réécrit la configuration d'OpenSSH : ne le lancez
  qu'après `ssh installer` (§ 4). » Dans le conteneur (lisez-moi et guide § 3), inverser l'ordre : « 1. `docker exec
  coffre coffre-admin ssh installer` aussitôt après le premier démarrage (aucun compte n'est nécessaire) ; 2. les
  comptes ensuite. Sinon, le contrôle horaire ferme le service une heure après le démarrage : `docker exec coffre
  coffre-admin rouvrir`. » Côté code, faire refuser la fermeture à `verifier` tant que `sshd_config` n'est pas celui de
  Coffre, comme le fait déjà `autorite installer`.

### L5 — Conteneur : les fichiers de clés doivent être dans le conteneur, et la sauvegarde demande un dossier monté

- **Où** : `guide_administrateur.md:63-65` (« Les commandes de ce guide s'y lancent par `docker exec coffre
  coffre-admin …` ») et `:287-288` (« vers un dossier monté ») ; `conteneur/lisez_moi.md:16`.
- **Pourquoi** : `--cle-ssh <fichier>`, `--destinataires <fichier>`, `compte importer <csv>` et `autorite installer
  <ac.pub>` lisent un chemin **dans** le conteneur (`main.rs:108-114`, `:405`). Lancée telle quelle, `docker exec
  coffre coffre-admin compte creer dupont --cle-ssh dupont.pub` échoue (fichier introuvable). Par ailleurs, la commande
  `docker run` documentée ne monte aucun dossier de sauvegarde.
- **Correction** : « Les fichiers que lisent ces commandes doivent être dans le conteneur : `docker cp dupont.pub
  coffre:/tmp/dupont.pub`, puis `docker exec coffre coffre-admin compte creer dupont --cle-ssh /tmp/dupont.pub`. Pour
  la sauvegarde, ajoutez au lancement `-v /srv/sauvegardes/coffre:/sauvegarde`, puis `docker exec coffre coffre-admin
  sauvegarde /sauvegarde/$(date +%F)`. »

### L6 — Conteneur : la mise à jour est floue, et `migrer` n'est jamais lancé

- **Où** : `guide_administrateur.md:294-295`.
- **Écrit** : « reconstruire ou retirer l'image, puis relancer avec les mêmes volumes ».
- **Pourquoi** : « retirer l'image » ne met rien à jour. Le paquet lance `migrer` dans son postinst
  (`paquet/debian/postinst:16-19`), mais dans l'image ce postinst tourne à la construction, sans comptes, et
  `demarrage.sh` ne lance jamais `migrer`. Le guide dit pourtant (l. 293) « à lancer à la main après une installation
  faite autrement ».
- **Correction** : « **Conteneur** : chargez la nouvelle image (`docker load < coffre-serveur-….tar.gz`, ou
  reconstruisez-la), arrêtez et retirez l'ancien conteneur (`docker stop coffre && docker rm coffre`), relancez la même
  commande `docker run` avec **les mêmes volumes**, puis `docker exec coffre coffre-admin migrer`. »

### L7 — Fedora : le groupe s'appelle `wheel`, et SELinux bloque les ports non standard

- **Où** : `guide_administrateur.md:70` et `:79-80`, `:278` (`--groupe-admin sudo` partout), `:80` (`--port <n>`),
  `:305` (`derogation activer --port 2222`).
- **Pourquoi** : le groupe `sudo` n'existe pas sous Fedora, où c'est `wheel`. Le banc le sait
  (`banc/machine.ps1:23`), mais le guide ne le dit pas : la commande échoue avec « le groupe est vide ». Sous SELinux en
  mode strict, sshd ne peut écouter sur un autre port que 22 qu'après `semanage port -a -t ssh_port_t -p tcp <n>`. Le
  commentaire du `sshd_config` de Fedora le rappelle, mais Coffre le remplace. Ni `--port` ni la dérogation n'ont été
  essayés sous Fedora (`essai_machine_fedora.sh` n'en contient pas), et aucun fichier du dépôt ne parle de `semanage`.
  Il est probable que la seconde instance de D9 ne démarre pas.
- **Correction** : « Choisissez le groupe des administrateurs (`sudo` sous Debian et Ubuntu, `wheel` sous Fedora,
  ou un groupe à vous). » Et aux § 4 et § 12 : « Fedora (SELinux) : déclarez d'abord tout port autre que 22, `sudo
  semanage port -a -t ssh_port_t -p tcp <n>` (paquet `policycoreutils-python-utils`). » Le confirmer par un essai sur
  la Fedora 44 du banc.

### L8 — `ssh installer` ne garde pas la configuration d'origine d'OpenSSH, que le § 13 demande pourtant de remettre

- **Où** : `guide_administrateur.md:317` (« remettez la vôtre avant de retirer le paquet ») ; § 4.
- **Pourquoi** : `verifier::installer` renomme la nouvelle configuration par-dessus `/etc/ssh/sshd_config`, sans copie
  (`verifier.rs:866-885`). Seule une fermeture garde une copie (`:1097-1101`). L'administrateur ne peut donc pas
  « remettre la sienne » s'il ne l'a pas copiée lui-même.
- **Correction** : au § 4, avant les commandes : « Gardez d'abord la configuration actuelle : `sudo cp -p
  /etc/ssh/sshd_config /etc/ssh/sshd_config.avant_coffre`. » Au § 13 : « …remettez-la
  (`/etc/ssh/sshd_config.avant_coffre`) et rechargez OpenSSH avant de retirer le paquet. » Au § 11, on peut ajouter
  (Debian, Ubuntu) : « Si une mise à jour d'`openssh-server` vous demande quelle version de `sshd_config` garder,
  gardez la version installée localement (celle de Coffre). »

### L9 — « Courriel à root » : seulement s'il y a une messagerie locale

- **Où** : `guide_administrateur.md:241` ; `guide_partenaire.md:159` (« il en avertit l'administrateur »).
- **Pourquoi** : `alerte.rs:1-5` et `:20-21` n'envoient le courriel que si `/usr/sbin/sendmail` existe, et le message
  reste dans la boîte locale de root sauf alias. Debian et Fedora minimaux n'ont pas de messagerie installée : sur un
  serveur neuf, l'administrateur ne reçoit rien.
- **Correction** : « …et courriel à root **si une messagerie locale fournit `/usr/sbin/sendmail`** (Postfix, msmtp…) ;
  redirigez root vers une vraie adresse (`/etc/aliases`). Sinon, surveillez le journal système (`--syslog`, gravité
  `crit`) ou branchez `--json` sur votre supervision. »

### L10 — Scripts du partenaire : la phrase de passe, `IdentitiesOnly` et le mode batch de WinSCP

- **Où** : `guide_partenaire.md:49` et `:59` (phrase de passe demandée) ; `:102-111` (script WinSCP) ; `:121-128`
  (`sftp -b`).
- **Pourquoi** :
  - Un script ne peut pas taper la phrase de passe : `sftp -b` échoue et `WinSCP.com` attend une saisie.
  - Le serveur règle `MaxAuthTries 3` (`ssh.rs:139`), et `ssh` propose les clés de l'agent **avant** celle de `-i`.
    Un partenaire qui a trois clés ou plus dans son agent reçoit « Too many authentication failures » avant que sa clé
    Coffre soit essayée.
- **Correction** :
  - § 6 OpenSSH : `sftp -b lot.txt -i ~/.ssh/coffre -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes …`, et pareil
    dans la commande interactive.
  - Ajouter : « Pour un script, chargez la clé dans un agent (`ssh-add ~/.ssh/coffre`) ou créez pour ce script une clé
    à lui, sans phrase de passe, lisible de son seul compte. »
  - WinSCP : ajouter `"option batch abort"` en tête et `-passphrase=…` ou Pageant.
  - § 8 : nouvelle ligne « Too many authentication failures » → « ajoutez `-o IdentitiesOnly=yes` ».

### L11 — Un utilisateur du client Coffre qui envoie (mode B) doit avoir un compte créé avec `--coffre`

- **Où** : `guide_administrateur.md:119-120`.
- **Pourquoi** : `coffre envoyer … --vers-serveur` dépose dans `/coffre/<destinataire>/`
  (`coffre_client/src/ssh.rs:274-279`), et ce dossier n'est visible que pour un compte `--coffre`
  (`coffre_sftp/src/session.rs:271-276`). Le banc le fait (`essai_client_coffre.sh:38`), mais le guide ne relie pas les
  deux. Sans l'option, l'envoi finit par « introuvable ».
- **Correction** : « `--coffre` : obligatoire pour un utilisateur du client Coffre qui **envoie** (`coffre envoyer`) :
  ses envois, déjà chiffrés et signés sur son poste, arrivent dans `/coffre/<destinataire>/` (mode B). N'oubliez pas
  la relation vers chaque destinataire. »

### L12 — Vérifier les téléchargements : les commandes données n'existent pas sous Windows ni sur un Debian minimal

- **Où** : `site/pages/telecharger.html:21-25` et `:45-50` ; `guide_administrateur.md:34-40`.
- **Pourquoi** : Windows n'a ni `gpg` ni `sha256sum`, et macOS n'a pas `sha256sum` en standard. Or le client Windows
  est justement l'installeur non signé pour lequel cette vérification compte le plus (doc 18 § 5). Une Debian 13 minimale
  n'a pas toujours `curl` ni `gpg`.
- **Correction** : sous les étapes, « Windows : installez Gpg4win pour `gpg`, puis `Get-FileHash
  .\Coffre-…-x64.msi -Algorithm SHA256` et comparez avec la ligne de `SHA256SUMS`. macOS : `shasum -a 256 -c
  --ignore-missing SHA256SUMS`. » En tête du bloc apt : « `sudo apt install curl gnupg` si besoin. »

### L13 — Le doc 06 veut l'administration hors du port public, le guide l'ouvre sur le port des partenaires

- **Où** : `docs/06_exigences_de_securite.md:70-72` et `guide_administrateur.md` § 4.
- **Écrit** (doc 06) : « L'accès d'administration (root) au serveur ne passe pas par le port SFTP public : console de
  l'hébergeur, VPN ou réseau d'administration séparé » ; « Mises à jour de sécurité automatiques… ».
- **Pourquoi** : `--groupe-admin` ouvre un shell administrateur sur la même instance et le même port que les
  partenaires (`ssh.rs:159-162`). Le guide ne dit pas l'écart avec la recommandation, et ne parle ni de pare-feu ni de
  mises à jour automatiques.
- **Correction** (guide § 4) : « La recommandation de l'ANSSI (doc 06) est d'administrer hors du port public. Si vous
  utilisez `--groupe-admin`, limitez au pare-feu les adresses qui peuvent joindre ce port pour l'administration, ou
  administrez par la console, un VPN ou un réseau séparé. » Au § 11 : « Activez les mises à jour de sécurité
  automatiques (`unattended-upgrades` sous Debian et Ubuntu, `dnf-automatic` sous Fedora). »

### L14 — Partenaire : les dossiers, la reprise d'un envoi et certains noms de fichiers sont refusés sans qu'il le sache

- **Où** : `guide_partenaire.md:100` (« glissez-y vos fichiers ») et `:130-131`.
- **Pourquoi** : `mkdir` est refusé (`session.rs:240-241`), donc glisser un dossier dans WinSCP échoue. La reprise est
  refusée (`session.rs:503-508`), alors que WinSCP propose de reprendre ses `.filepart`. Les noms à caractères de
  contrôle ou trompeurs sont refusés (EXG-06). Le tableau du § 8 renvoie à « un dossier non autorisé », ce qui égare.
- **Correction** : au § 6, « Déposez des fichiers, pas des dossiers : un dossier est refusé (zippez-le). Si WinSCP
  propose de « reprendre » un transfert, refusez : un dépôt se recommence depuis le début. » Au § 8, ajouter au message
  « Permission denied » la cause « vous déposez un dossier ».

### L15 — FAQ « poste perdu » : les conditions du kit ne sont pas dites

- **Où** : `site/pages/aide.html:18`.
- **Écrit** : « Utilisez le kit de récupération… Sans lui, les fichiers déjà reçus ne peuvent plus être ouverts ».
- **Pourquoi** : le kit ne rouvre un dépôt simple (mode A) que si l'administrateur a enregistré les **deux** clés du
  destinataire (`guide_administrateur.md:122-134`). Il rouvre ce qui attend encore sur le serveur ou les chiffrés
  gardés ailleurs, pas les fichiers déchiffrés qui étaient sur le poste perdu.
- **Correction** : « …Le kit rouvre ce qui vous attend encore sur le serveur, et les copies chiffrées que vous avez
  gardées, à condition que l'administrateur ait enregistré vos deux clés (identité et kit). Il faut ensuite créer une
  nouvelle identité et donner vos nouvelles clés à l'administrateur. »

---

## Mineur

- **M1. Des comptes qui se lisent comme des dates** : `guide_administrateur.md:7` (« [essai : Debian 13 neuve,
  12/12] », juste après « Le 23/12 »), `:134` (« 13/13 »), `:210` (« 12/12 »), `:285` (« 7/7 »), `:311` (« 10/10 ») ;
  `guide_partenaire.md:9` (« 4/4 ») ; doc 18 *passim*. Dans des textes pleins de dates au format jj/mm, « 12/12 » se lit
  « 12 décembre ». Écrire « 12 vérifications sur 12 ».
- **M2. La clé des accusés « n'en sort pas »** (`guide_administrateur.md:222-223`), alors que `secrets.tar` la contient
  (§ 10, `sauvegarde.rs:7`). Écrire « …et n'en sort que dans `secrets.tar`, l'archive des secrets de la sauvegarde
  (§ 10) ».
- **M3. « rien de lisible sans les clés des destinataires »** (`guide_administrateur.md:270-271`) : `donnees.tar`
  contient en clair les comptes, les relations et le journal (qui a envoyé à qui, quand, quelle taille). Écrire « aucun
  contenu de fichier lisible sans les clés des destinataires ; les métadonnées, elles, le sont ». Dire aussi comment
  chiffrer `secrets.tar`, par exemple `gpg --symmetric --cipher-algo AES256 secrets.tar`, puis effacer l'original.
- **M4. Nom de compte et export Active Directory** : la règle `guide_administrateur.md:183` est incomplète. Selon
  `coffre_admin/src/lib.rs:100-115`, un nom fait 2 à 32 caractères et commence par une minuscule ; `admin`, `support`,
  `administrateur` et les noms système sont réservés, ainsi que tout nom qui commence par `coffre` ; il ne doit pas déjà
  exister comme utilisateur du serveur. Dans l'exemple AD (l. 179), `sshPublicKey` est un attribut multivalué dans le
  schéma openssh-lpk : `Export-Csv` écrirait le nom du type. Proposer `e={$_.sshPublicKey | Select-Object -First 1}`
  (pas encore essayé, comme le guide le dit déjà).
- **M5. README « Essayer »** (`README.md:112-128`) : le banc y est lancé par `banc.ps1`, qui demande PowerShell, alors
  que `cargo xtask banc` marche partout (CONTRIBUTING). Les prérequis « Rust stable et Docker » oublient le compilateur
  C (AWS-LC) et fontconfig sous Linux (`CONTRIBUTING.md:12-15`, `:48`). Remplacer par « Prérequis : voir
  [CONTRIBUTING.md](CONTRIBUTING.md). `cargo xtask verifier` (tout) ou `cargo xtask banc` (le banc seul) ».
- **M6. Ce que README et README.en ne disent pas** : `README.md:37` « seuls les échanges… post-quantiques sont
  acceptés » ; ajouter « (sauf dérogation D9, désactivée par défaut, compte par compte, sur un port à part) ».
  `README.en.md:21` ne reprend pas l'avertissement du README français et de SECURITY.md. Ajouter : « Do not use it to
  protect real documents before the first audited release. In plain deposit mode (A), an attacker already in control
  of the server during an upload can read that upload (threat model, doc 03 § 4). »
- **M7. Les contributions sont-elles ouvertes ?** `README.md:169-170` dit « Les contributions sont acceptées sous le
  DCO », `CONTRIBUTING.md:7` dit « s'ouvriront à la publication du dépôt ». Aligner (« seront acceptées, à la
  publication, sous le DCO »).
- **M8. « Fuzzing en local seulement »** (`CONTRIBUTING.md:78`, `:95`, `:144`), alors que
  `.github/workflows/fuzzing.yml` en lance sur GitHub (3 minutes par cible à chaque modification de `fuzz/**`, jusqu'à
  2 h à la main) et que le README l'affiche en badge (l. 10). Soit retirer ce workflow, soit écrire « un court essai de
  3 minutes par cible sur GitHub quand les cibles changent ; les longues séances en local ».
- **M9. Généralisation non sourcée** (`README.md:25-27`) : « …et Wing FTP ont été piratés en masse, par des
  rançongiciels qui ont vidé les serveurs… À chaque fois… les fichiers dormaient en clair ». Le doc 02 ne dit cela ni
  pour Wing FTP (CVE-2025-47812) ni pour CrushFTP CVE-2024-4040 (lecture de fichiers système). Écrire « Depuis 2023,
  MOVEit, GoAnywhere et Cleo ont été vidés en masse par des groupes de rançongiciels, et CrushFTP et Wing FTP ont eu des
  failles exploitées sans authentification ; à chaque fois, la faille était dans le code autour du chiffrement ».
- **M10. Site, petites inexactitudes** :
  - `index.html:66` « Paquet signé » : ce sont les sommes et le dépôt apt qui sont signés, pas le `.deb` ni le `.rpm`.
    Écrire « Paquets pour Debian 13… (sommes et dépôt apt signés) ».
  - `index.html:1` (JSON-LD) : `"operatingSystem": "Linux, Windows, macOS"` pour un serveur Linux.
  - `index.html:67` « crée la clé sur le poste, réseau coupé » : le doc 18 l. 17 dit encore « à prouver ».
  - `telecharger.html:29` « l'installation refuse » : en conteneur, le refus vient au `ssh installer`, pas à
    l'installation.
- **M11. Documents qui n'existent pas, et lien de mauvaise cible** : `migration_ftp.html:33` (« sa fiche d'une page »)
  et `aide.html:14` (« la fiche partenaire ») renvoient à une fiche qui n'existe pas dans le dépôt (il n'y a qu'une
  image, `communication/presentation/FichePartenaire.png`). Renvoyer au [guide du partenaire]. Le bouton « Lire le guide
  d'installation » (`migration_ftp.html:47`) pointe vers `paquet/lisez_moi.md`, et non vers le guide de
  l'administrateur.
- **M12. Doc 17** :
  - Le tableau ne reporte pas OpenSSH 9.2 et 9.6, mesurés par `cargo xtask conteneur`.
  - L. 15 et `guide_partenaire.md:14` nomment `sntrup761x25519-sha512`, alors qu'un client OpenSSH 9.0 à 9.8 n'affiche
    que `sntrup761x25519-sha512@openssh.com` (accepté aussi, `ssh.rs:10`) : ajouter « (ou son ancien nom
    `…@openssh.com`) » pour qui compare avec `ssh -Q kex`.
  - L. 11 : les résultats bruts sont « hors dépôt », donc la preuve n'est pas consultable.
  - L. 59 : une note de travail (« À reporter dans… ») reste dans un document public.
- **M13. Doc 18, un journal de travail publié tel quel** :
  - Voix « je » jamais présentée.
  - Notes internes : « Guillaume absent, fuzzing suspendu » (l. 104), « je la prépare, il l'envoie » (l. 76).
  - Chemin du compte Windows personnel (`C:\Users\<compte>\…`) (l. 106), alors que le document lui-même demande de refaire
    les captures avant publication (l. 101).
  - « comment être sûre ? » (l. 4) : accord au féminin dans une question attribuée à Guillaume.
  - L. 155 promet que « le guide de l'administrateur le dira » (réglage du MSS) : le guide n'en dit rien.

  Neutraliser la voix, retirer le chemin personnel, et ajouter au guide une ligne sur la MTU et le MSS.
- **M14. CONTRIBUTING, carte et outils** :
  - La carte du code (l. 66-81) oublie `coffre_client`, `coffre_interface`, `coffre_dpapi` et `coffre_signature`, ainsi
    que `installeur/`, `site/`, `sonde/` et `publication/`.
  - Les cibles de fuzzing sont quatre, pas trois : il manque `agent_ia` (`fuzz/Cargo.toml`).
  - « banc 84 sur 84 (avant les 4 vérifications de `migrer`) » (l. 53-54, l. 139) se lit mal à côté de 201 : écrire
    « essayé le 22/12, quand le banc comptait 84 vérifications ; à refaire ».
  - `dotnet tool install wix --version 5.0.2` (l. 58-59) installe un outil local, alors que `construire.ps1:5` appelle
    `wix` directement : il faut probablement `dotnet tool install --global wix --version 5.0.2`.
- **M15. Faute dans un texte que voient les administrateurs** : « regénérer » → « régénérer », dans l'en-tête du
  `sshd_config` généré (`ssh.rs:97`, reproduit au doc 04 l. 95). La garde `config.contains("généré par coffre-admin")`
  (`main.rs:408`) n'en dépend pas.
- **M16. Où lire l'identifiant de la clé des accusés** : la sortie de `coffre serveur cle-accuses` dit de le comparer
  avec « coffre-admin facteur preparer, ou coffre-admin verifier » (`coffre_client/src/main.rs:150-151`), mais
  `verifier` ne l'affiche pas (`verifier.rs:528-533`). Le guide § 7 ne dit pas où le lire. Écrire « l'identifiant est
  la fin de la ligne `coffre-accuses-hybride:…` de `cle_accuses.pub` ; `sudo coffre-admin facteur preparer` l'affiche
  aussi » et corriger le message du client.
- **M17. Doc 06** : les exigences ne sont pas dans l'ordre (EXG-18, 32, 31, 30, 19, l. 42-46), et il n'y a pas de
  colonne d'état. Par exemple, EXG-26 (empreintes des binaires) n'est pas faite (`verifier.rs:786`, « livré avec le
  paquet (phase 2) »), mais rien ne la distingue des exigences faites. Ajouter une colonne « État » : fait, en partie,
  à faire.
- **M18. Guide § 8 et § 1** : « tourne au démarrage puis chaque heure » (l. 235) n'est vrai qu'avec le paquet ; en
  conteneur, le premier passage vient au bout de 60 minutes (`demarrage.sh:35-37`). Le § 1 ne dit pas qu'un noyau
  antérieur à 6.12 donne un Landlock « partiel », avec un avertissement (`verifier.rs:683-686`), ni ce que cela retire.
- **M19. SECURITY.md** : « il n'entre pas dans le champ du… CRA » (l. 27-30) est une affirmation juridique
  catégorique. Écrire « à notre lecture (considérants 18 et 19), il n'est pas mis à disposition sur le marché dans le
  cadre d'une activité commerciale ». Il manque aussi une adresse de repli si le signalement privé de GitHub n'est pas
  disponible ; `security.txt` en aura une, SECURITY.md devrait la donner aussi.
- **M20. Guide § 14, causes absentes** : le tableau ne cite pas « Too many authentication failures » (voir L10), le
  certificat expiré (§ 6) ni le compte révoqué. Ajouter ces lignes.

---

## Hors périmètre, vu en passant

- `paquet/debian/control.modele:6` : `Maintainer: … <contact@domaine-a-choisir.invalid>` : une adresse provisoire qui
  partira dans les paquets publics.
- `docs/05_choix_cryptographiques.md:13` : « échange strict… vérifié par `coffre-admin verifier` » (voir F8).

## Vérifié et exact

Pour situer ce qui précède, voici ce qui a été vérifié et tient.

- **Commandes** : toutes les commandes et options de `coffre-admin` citées dans les guides existent avec cette
  orthographe. C'est le cas de `compte creer` (avec `--cle-ssh`, `--certificat`, `--reception`, `--destinataires`,
  `--coffre`, `--taille-max`, 10 Gio par défaut) et de `compte importer --essai`, `compte lister`, `relation
  ajouter|retirer|lister`, `ssh generer|installer --port --groupe-admin`, `autorite installer|revoquer|voir`, `verifier
  --json --syslog --alerter`, `rouvrir`, `facteur rotation`, `journal verifier|exporter --depuis`, `accuse verifier`,
  `diagnostic`, `environnement`, `sauvegarde`, `restaurer`, `migrer`, `derogation activer --port|desactiver` et
  `compte compat <nom> oui|non`. Même chose pour `coffre` : `identite carte|cle-ssh`, `serveur choisir <hôte> <port>
  <compte> SHA256:…`, `serveur cle-accuses`, `accuses`. Les messages cités (« installation refusée : aucun membre du
  groupe… », « serveur pas neuf ») correspondent au code.
- **Configuration générée** : `sshd_config` n'accepte que `mlkem768x25519-sha256` et `sntrup761x25519-sha512`
  (ainsi que son alias `…@openssh.com`), des clés `ssh-ed25519` ou `sk-ssh-ed25519`, aucun mot de passe et
  `UsePAM no`, avec le bloc `Match Group` des administrateurs, `RefuseConnection` pour la fermeture et la bannière de
  D9.
- **Compteurs du banc** : les nombres de vérifications annoncés concordent avec `xtask` (38, 40, 13, 10, 12, 7, 201 au
  total ; 12 pour l'essai du guide, en comptant celle de `machine.ps1`). Il y a bien 17 cas dans le doc 02, et environ
  275 `#[test]`.
- **Remise des dépôts** : le manifeste est chiffré, y compris en mode A (le nom d'origine n'est pas en clair sur le
  disque). La relation est revérifiée à l'ouverture et à la remise. Un dépôt interrompu est abandonné et la reprise
  refusée. Le destinataire peut effacer ses fichiers de `/recus`, mais pas ses accusés.
- **Paquets** : refus d'installer sous un noyau antérieur à 5.13 ou sans Landlock ; `postinst` qui ne touche pas à
  OpenSSH ; déclencheur sur `sshd` qui relance `verifier` ; retrait et purge qui n'effacent rien ; minuteries (facteur
  chaque minute, `verifier` 2 minutes après le démarrage puis chaque heure, conservation chaque jour).
- **Conteneur** : dix capacités, quatre volumes, empreinte affichée par `docker logs`, aucune clé dans l'image.
