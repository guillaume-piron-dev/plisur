# Relecture de sécurité par un agent d'IA séparé : partie serveur de Coffre

Relecture du 23/12/2026, faite sans avoir vu le travail, sur un extrait en lecture seule de
l'état `cbf770c` du dépôt. Périmètre : `coffre_sftp`, `coffre_serveur` (enfermement), `coffre_protocole`,
`coffre_stockage`, `coffre_facteur`, `coffre_signature`, `coffre_admin` (en particulier `autorite.rs`, `annuaire.rs`,
`compte.rs`, `ssh.rs`, `verifier.rs`, `sauvegarde.rs`, `migrer.rs`), et les unités systemd de `paquet/systemd/`
qui fixent la cadence du facteur et de l'autocontrôle.

Méthode : lecture du code, rapprochée des docs 03, 04 et 06. Aucun fichier du dépôt n'a été modifié. Le dépôt ne
se compile pas sans réseau (aucune dépendance en cache). Deux points ont donc été vérifiés à part, dans `/tmp` :
le comportement de GNU tar 1.35, et une copie mot pour mot de `membres_surs` compilée seule. Le reste est confirmé
par la lecture de l'ordre des opérations, et le texte le dit à chaque fois.

## Bilan

| Gravité | Nombre | Constats |
|---|---|---|
| Critique | 0 | — |
| Haute | 3 | H1 restauration piégée qui sort des chemins de Coffre (root du serveur neuf) ; H2 fermeture automatique du service provoquée par une course entre `verifier` et le facteur ; H3 perte silencieuse d'un dépôt complet, balayé au bout d'une heure |
| Moyenne | 3 | M1 une fermeture qui échoue laisse le service ouvert et ne donne aucune alerte ; M2 root et le facteur suivent les liens dans des dossiers qui appartiennent aux comptes, et l'enfermement permet d'en créer ; M3 aucune limite par compte (disque, sessions), qui peut aller jusqu'à casser le journal |
| Basse | 7 | B1 à B7 |

---

## H1 — Restauration : une archive retouchée change les droits de `/etc`, `/srv` et `/var`, et pose des fichiers setuid (haute, confirmé)

**Où.**
- `crates/coffre_admin/src/sauvegarde.rs:208` : `membres_surs` accepte un membre si `p.starts_with(&format!("{propre}/"))`.
  Ce test laisse passer **les dossiers parents** des chemins de Coffre : `etc/`, `srv/`, `var/`, `var/lib/`,
  `var/lib/coffre/`.
- `sauvegarde.rs:308` : extraction avec `--preserve-permissions --same-owner`. Ni les modes ni les propriétaires des
  membres ne sont examinés (`membres_surs` ne lit que le premier caractère de la ligne de `tar --list --verbose`).
- `sauvegarde.rs:172-191` et `245-249` : les empreintes sont lues dans `empreintes.txt`, rangé **à côté** des
  archives, sans signature ni MAC. Elles détectent une archive abîmée, pas une archive retouchée : celui qui modifie
  `donnees.tar` recalcule aussi `empreintes.txt`.

**Scénario (vérifié).** Un attaquant qui peut écrire sur le support de sauvegarde (le cas même de M-20) ajoute à
`donnees.tar` un membre dossier `etc/` en mode 0777, ou appartenant à un UID quelconque, puis recalcule les deux
empreintes. Ce qui se passe :
1. Copie mot pour mot de `membres_surs`, compilée dans `/tmp/membres` et lancée sur cette archive :
   `Ok(["etc/", "etc/coffre/", "etc/coffre/a"])`. L'archive est acceptée.
2. GNU tar 1.35, `tar --extract --preserve-permissions --same-owner` sur un `etc` qui existe déjà en 0755 root : le
   dossier passe en **777**, et avec `--owner=1234` à **1234:1234**. Par défaut, tar réécrit les attributs d'un
   dossier existant (`--overwrite-dir`).
3. Un membre `etc/coffre/outil` en mode 4755, propriétaire root, est restauré `-rwsr-xr-x root` : le setuid est
   gardé. Il en va de même sous `etc/ssh/ssh_host_*`, que l'archive des secrets accepte avec le mode qu'elle porte,
   par exemple une clé privée d'hôte en 0644.

Conséquence : sur le serveur neuf, `/etc` modifiable par tous (ou donné à un compte), ou un binaire setuid root sous
`/etc/coffre`. N'importe quel utilisateur local devient root. C'est exactement ce que la parade de M-20 annonce
empêcher (« seuls des fichiers et des dossiers, sous les chemins de Coffre ; rien n'est touché si une vérification
échoue »).

**Correction proposée.**
- N'accepter que les chemins de `PARTIES` eux-mêmes et ce qui est dessous, jamais un parent.
- Extraire avec `--no-same-owner --no-same-permissions --no-overwrite-dir` (ou `--mode=go-w,u-s,g-s`), puis reposer
  propriétaires et modes selon le plan du doc 04 § 5, comme le fait déjà `migrer`. Ou bien refuser tout membre avec
  setuid, setgid, sticky (sauf le 2770 des boîtes), tout mode modifiable par les autres, et tout propriétaire hors de
  root, coffre-facteur et des comptes de l'archive. Le plus sûr serait de lire les en-têtes tar en Rust plutôt que
  d'analyser la sortie de `tar --list`.
- Extraire d'abord dans un dossier temporaire vide, vérifier, puis déplacer.
- Authentifier la sauvegarde avec une clé qui n'y est pas (signature d'`empreintes.txt` par une clé gardée par
  l'administrateur, ou MAC à phrase de passe). À défaut, écrire dans le doc 03 que les empreintes ne protègent que
  contre une archive abîmée.

---

## H2 — Course entre `coffre-admin verifier` et le facteur : un déposant peut faire fermer tout le service (haute, confirmé à la lecture)

**Où.**
- `crates/coffre_admin/src/facteur.rs:321-329` : `verifier_journal` lit le journal **une fois, au début**.
  `facteur.rs:361` parcourt ensuite tous les `comptes/*/accuses/*.accuse`. `facteur.rs:287` : un accusé qui cite un
  maillon absent de la copie lue est une faute.
- `crates/coffre_facteur/src/tournee.rs:414` puis `:431-435` : le facteur ajoute le maillon au journal, **puis** écrit
  l'accusé.
- `verifier_journal` ne prend jamais le verrou du journal (`journal::verrouiller`), que prennent pourtant la tournée,
  la conservation, la rotation et la sauvegarde.
- `crates/coffre_admin/src/verifier.rs:388` : chaque faute du journal est **critique**. `main.rs:328-329` : une faute
  critique (sauf la fermeture elle-même) déclenche `fermer()`, qui pose `RefuseConnection` pour tout le groupe
  `coffre-comptes`.
- `paquet/systemd/coffre-verifier.service` lance `verifier --syslog --alerter`, sans `--sans-fermer`, toutes les
  heures (`coffre-verifier.timer`). `coffre-facteur.timer` fait une tournée par minute.

**Scénario.** `verifier` lit le journal (maillons 1 à N). Le facteur remet un dépôt : il inscrit N+1, puis écrit
`accuses/<id>.accuse`. `verifier` arrive au dossier des accusés de ce déposant, trouve l'accusé N+1, ne trouve pas le
maillon N+1 dans sa copie et lève « cite le maillon N+1 absent du journal ». Le niveau est critique : le service est
fermé pour tous les comptes jusqu'à un `coffre-admin rouvrir` à la main.

La fenêtre dure tout le parcours des accusés : lecture et double vérification Ed25519 + ML-DSA-65 de chacun, donc
plusieurs secondes dès quelques milliers d'accusés. Elle est plus large pour un compte dont le nom vient tard dans
l'ordre alphabétique. Un compte qui a une seule relation peut occuper le facteur en continu avec de petits dépôts
(10 000 par session, sessions sans limite, voir M3), et rendre la fermeture presque certaine à chaque passage
horaire. Sans aucune malveillance, un serveur chargé se fermera aussi de temps en temps tout seul.

Variantes de la même cause :
- `verifier` lit le journal pendant une écriture du facteur et voit une dernière ligne incomplète : faute critique
  (plausible : une lecture tamponnée ne prend pas le verrou de l'inode) ;
- une rotation passe entre `lire_cles` et le parcours des accusés : « clé inconnue », faute critique.

**Correction proposée.** Tenir le verrou du journal (`facteur::attendre_verrou`, déjà écrit) pendant toute la
vérification du journal et des accusés, dans `verifier`, `rouvrir` et `journal verifier`. En plus, ne fermer sur une
faute du journal qu'après une seconde vérification, faite sous le verrou, qui la confirme.

---

## H3 — Un dépôt complet qui attend sa remise est balayé au bout d'une heure, puis perdu sans un mot au client (haute ; confirmé dans le code, déclencheur client plausible)

**Où.**
- `crates/coffre_sftp/src/session.rs:553-559` : sans `fsync@openssh.com`, un `CLOSE` rend « OK » et le dépôt reste
  `Termine`, sous `<id>.age.partiel`. Il n'est remis qu'au `RENAME`, à l'`OPEN` suivant (`:444`) ou à la fin de
  session (`:253-265`).
- `crates/coffre_facteur/src/tournee.rs:164`, `:177-213` : `balayer_interrompus` efface **tout** `<id>.age.partiel`
  dont la date de modification a plus de 3 600 s, sans savoir si une session le tient encore. `DepotTermineDisque`
  (`crates/coffre_stockage/src/disque.rs:181-191`) ne garde aucun descripteur ni verrou, et rien ne rafraîchit la
  date pendant l'attente.
- `disque.rs:429` : à la remise, `rename(.age.partiel → .age)` échoue. Tout est nettoyé, et en fin de session
  l'erreur est ignorée (`session.rs:265`, `let _ = …`).

**Scénario.** Un client qui dépose sans renommer ni `fsync` laisse son **dernier** fichier en attente jusqu'à la fin
de la session. C'est le cas de WinSCP pour les fichiers de moins de 100 Kio (réglage par défaut « fichier temporaire
au-delà de 100 Kio »), d'OpenSSH `sftp put`, de sshfs. La personne laisse la fenêtre ouverte plus d'une heure, ce que
`ClientAliveInterval` permet sans peine. Le facteur efface le `.partiel`, la fermeture de session tente la remise,
le renommage échoue, et le dépôt disparaît. Le client a reçu « OK » au `CLOSE`, et la liste de
`/envoyer/<destinataire>` montrait encore le fichier. Aucun accusé, aucun message. C'est la « veille d'échéance »
du doc 03 § 1.4. Le comportement de chaque client reste à mesurer au banc.

**Correction proposée.** Garder le fichier ouvert dans `DepotTermineDisque` avec un `flock(LOCK_SH)`, et ne balayer
un `.partiel` qu'après avoir obtenu `flock(LOCK_EX | LOCK_NB)`, en l'ouvrant avec `O_NOFOLLOW`. À défaut, rafraîchir
la date (`futimens`) à chaque requête tant qu'un dépôt attend. Dans les deux cas, inscrire au journal système un échec
de remise en fin de session.

---

## M1 — Une fermeture qui échoue laisse le service ouvert, et supprime l'alerte (moyenne, confirmé)

**Où.**
- `crates/coffre_admin/src/verifier.rs:866-881` : `installer()` refuse de travailler si
  `/etc/ssh/.sshd_config.coffre` existe déjà, et **garde ce fichier** quand `sshd -t` refuse (« … gardé »). Après un
  seul `ssh installer` interrompu, ou un `sshd -t` en échec (mot clé changé par une mise à jour d'OpenSSH, par
  exemple), toutes les installations suivantes échouent.
- `verifier.rs:1088-1105` : `fermer()` écrit `fermeture.txt` puis appelle `installer_tout()`. L'échec remonte.
- `crates/coffre_admin/src/main.rs:329` : `fermer(...)?` sort de la commande **avant** l'envoi au syslog (`:339`) et
  l'alerte par courriel (`:349`).

**Scénario.** Un écart critique réel est constaté (mot de passe réactivé, configuration d'OpenSSH qui a dérivé…),
mais le fichier d'essai traîne ou `systemctl reload` échoue. La configuration fermée n'est jamais chargée : le service
reste **ouvert**. L'unité finit en erreur, et ni le SIEM ni root ne reçoivent d'alerte. L'échec se répète chaque heure
sans plus de bruit.

**Correction proposée.**
- Envoyer syslog et alerte avant de tenter la fermeture, et toujours, y compris quand elle échoue (« fermeture
  impossible » est l'alerte la plus urgente).
- Prendre un nom d'essai unique, ou effacer l'ancien, qui est le nôtre.
- Si la configuration fermée ne s'installe pas, se replier sur un arrêt de l'écoute (`systemctl stop ssh`,
  `ssh.socket`) plutôt que rester ouvert.

---

## M2 — Root et le facteur suivent les liens dans des dossiers qui appartiennent aux comptes, et l'enfermement permet d'en créer (moyenne, plausible : suppose un `coffre-sftp` compromis)

**Où.**
- `crates/coffre_admin/src/compte.rs:239-246` : l'espace `/srv/coffre/comptes/<compte>` (0710) et ses boîtes `sortie`,
  `entree`, `accuses` (2770) **appartiennent au compte**. Le compte peut donc renommer ou remplacer `entree`,
  `accuses` et `sortie/<vers>`.
- `crates/coffre_serveur/src/enfermement.rs:66-67` : Landlock accorde sur l'espace « tout sauf l'exécution », donc
  `MakeSym`, `MakeDir`, `RemoveDir`, `Refer`, `MakeFifo`, `MakeSock`, `Truncate`. Landlock ne règle pas `chmod` et
  `chown`. La liste de refus seccomp interdit `unshare`, mais pas `clone`/`clone3` avec `CLONE_NEWUSER`.
- `compte.rs:305-312` (`relation ajouter`, en root) : si `sortie/<vers>` existe déjà, il n'est **pas vérifié que c'est
  un dossier**. `exiger_mode` (`crates/coffre_admin/src/systeme.rs:196-215`) lit le lien avec `symlink_metadata`
  (mode 0777, différent de 2770), puis appelle `regler_droits` (`systeme.rs:225-227`, `set_permissions`), qui
  **suit le lien**. `donner` (`systeme.rs:121-124`) appelle `chown`, qui le suit aussi.
- `crates/coffre_admin/src/migrer.rs:101-104` et `:125-137` (en root) : contrôle avec `symlink_metadata`, puis
  `chown` et `chmod` **par chemin**, qui suivent un lien posé entre les deux.
- Le facteur (`tournee.rs:377-445`) et `verifier` (`facteur.rs:361-385`, `temoin.rs`) ouvrent par chemin, sous ces
  dossiers. `O_NOFOLLOW` ne protège que le dernier composant.

**Scénario.** Une faille dans `coffre-sftp` (bogue logique, dépendance) donne du code sous l'UID d'un compte. Ce
cas, D5 dit vouloir le contenir (« même si un bogue de coffre-sftp demandait un autre chemin »). Ce code pose
`sortie/x` comme lien vers un fichier de root, puis attend un `coffre-admin relation ajouter <compte> x` : root fait
un `chmod 2770` sur la cible, **sans course** (vérifié dans `/tmp/essai_lien` : `set_permissions` et `chown` suivent
le lien). Avec une course pendant `coffre-admin migrer`, root fait un `chown` de la cible au compte
(`depots_lisibles`) : élévation à root. Autres usages du même pouvoir :
- remplacer `entree` ou `accuses` par un lien, pour faire écrire ou effacer le facteur ailleurs ;
- remplacer `sortie/<vers>` par un lien vers la boîte d'entrée d'un autre compte, pour que le facteur « remette »
  puis efface les fichiers reçus par ce compte ;
- poser une FIFO pour bloquer `verifier`.

**Correction proposée.**
- Landlock : sur l'espace, ne garder que `ReadFile`, `ReadDir`, `WriteFile`, `MakeReg` et `RemoveFile`. Pas de
  `MakeSym`, `MakeDir`, `RemoveDir`, `Refer` ni `Make{Fifo,Sock,Char,Block}`.
- Propriété : donner l'espace et `sortie` à root (traversée accordée au compte par ACL `u:<compte>:x`), pour que le
  compte ne puisse plus remplacer ses boîtes.
- Côté root et facteur : travailler à partir de descripteurs de dossier (`openat2` avec
  `RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH`), puis `fchown`/`fchmod` sur un descripteur ouvert avec
  `O_NOFOLLOW | O_DIRECTORY`. Dans `ajouter_relation`, refuser une boîte qui n'est pas un dossier.
- Seccomp : filtrer `clone` sur les drapeaux `CLONE_NEW*`, et répondre `ENOSYS` à `clone3`.

---

## M3 — Aucune limite par compte : disque, sessions, taille du dossier `/recus` (moyenne ; absence confirmée, conséquence sur le journal plausible)

**Où.**
- EXG-16 et M-11 annoncent des « quotas par compte » et un « espace disque réservé ». Aucun code n'en pose
  (`grep -ri quota crates` ne trouve que `SYS_quotactl`).
- Par dépôt : `taille_max_depot`, 10 Gio par défaut (`compte.rs:32`). `MAX_DEPOTS_SESSION` vaut 10 000
  (`session.rs:28`), sans limite sur le nombre de sessions.
- `ssh.rs:120-146` : ni `MaxSessions` ni limite par utilisateur. Avec `UsePAM no`, `pam_limits` ne s'applique pas
  non plus.
- `disque.rs:241-268` : lister `/recus` lit tout le dossier. On peut ouvrir 32 poignées de dossier en même temps, et
  chaque `STAT /recus/<nom>` relit tout le dossier (`crates/coffre_sftp/src/stockage.rs:101-103`).
- `crates/coffre_facteur/src/journal.rs:402-405` : un maillon est ajouté par un `write_all`, sans protection contre
  une écriture partielle.

**Scénario.** Un compte qui a une seule relation remplit le disque (dépôts de 10 Gio, sessions en parallèle) ou ouvre
des milliers de sessions `coffre-sftp`. Tous les comptes perdent le service. Il peut aussi gonfler à l'infini
l'entrée de son destinataire : mémoire et processeur des sessions de ce dernier.

Plausible : sur disque plein, l'ajout d'un maillon qui tombe à cheval sur un bloc laisse une ligne incomplète.
`Journal::ouvrir` refuse alors tout (« dernière ligne incomplète »), le facteur s'arrête, et `verifier` ferme le
service (critique, voir H2) jusqu'à une réparation à la main. L'essai « disque plein » du 22/12 sur tmpfs n'a pas
couvert ce moment précis.

**Correction proposée.**
- Plafond par compte : volume en attente dans `sortie/` et en reçu dans `entree/`, vérifié à l'`OPEN` (les copies de
  l'entrée appartiennent au facteur : un quota système par UID ne les compte pas).
- Seuil d'espace libre vérifié par `statvfs` avant chaque dépôt.
- `MaxSessions` bas, et un plafond de processus par compte (tranche systemd, ou `LimitNPROC` par un wrapper).
- Listes de `/recus` découpées en pages, `infos` sans relire tout le dossier.
- Journal : préallouer, ou, à l'ouverture, réparer une dernière ligne incomplète qu'aucun accusé ne cite, en le
  traçant.

---

## B1 — Le clair d'un dépôt en mode A peut atteindre le disque par un vidage mémoire ou le swap (basse, plausible)

**Où.** `Cargo.toml` : `panic = "abort"`. `enfermement.rs:246` : une violation seccomp tue par `SIGSYS`, qui produit
un vidage mémoire. `coffre-sftp` ne pose ni `prctl(PR_SET_DUMPABLE, 0)` ni `RLIMIT_CORE = 0`, ni `mlock` des tampons
(recherche sans résultat dans `crates`, `paquet`, `conteneur`).

**Scénario.** Une panique imprévue, ou un appel système refusé après une mise à jour de la glibc, pendant un dépôt
en mode A. `systemd-coredump` (ou le `core_pattern`) écrit le tas, qui contient jusqu'à 64 Kio de clair et la clé du
fichier. D2 dit pourtant « jamais un fichier en clair ».

**Correction.** `prctl(PR_SET_DUMPABLE, 0)` et `setrlimit(RLIMIT_CORE, 0)` avant la première lecture du client (dans
`enfermer`). Documenter le swap chiffré ou désactivé.

## B2 — `coffre-sftp` crée lui-même une boîte de relation que le facteur ne peut pas lire (basse, confirmé, cas limite)

**Où.** `disque.rs:74-83` et `:213` : `creer_dossier(sortie/<destinataire>)`, récursif, en 0700. Sous `sortie`
(setgid), le dossier devient 02700, sans aucun droit pour le groupe du facteur.

**Scénario.** La relation existe dans `relations/<compte>.txt` mais pas sa boîte : fichier écrit à la main, ancienne
version, boîte effacée. Le dépôt est accepté et remis côté session, puis le facteur ne peut pas lire le dossier.
Il signale « dossier illisible » à chaque tournée, et `verifier` n'en fait qu'un avertissement. Le client a eu « OK ».

**Correction.** Ne jamais créer de boîte dans `coffre-sftp` : refuser le dépôt si `sortie/<destinataire>` n'existe
pas en 2770. La préparer est le travail de `coffre-admin`.

## B3 — Révocation d'un compte : pas de second verrou, et les sessions ouvertes continuent (basse, confirmé)

**Où.** D10 (doc 11) annonce « `coffre-admin revoquer` pose RefuseConnection **et** verrouille le compte ». Aucune
commande n'existe : on édite `revoques.txt` à la main, puis on lance `ssh installer`. `coffre-sftp` ne relit ni la
révocation ni le profil pendant une session (`crates/coffre_serveur/src/lib.rs:158-170` : `reception`,
`mode_coffre` et `taille_max_depot` sont lus une fois). Le facteur remet les dépôts en attente d'un compte révoqué.

**Correction.** Ajouter `coffre-admin compte revoquer <nom>` : révoques.txt, mot de passe `!`, fin des sessions du
compte (`pkill -u`), relations retirées ou dépôts retenus. Relire le profil à chaque `OPEN`, comme les relations.

## B4 — Essai d'enfermement dans un dossier au nom prévisible de `/tmp` (basse, plausible)

**Où.** `verifier.rs:661-671` : `/tmp/coffre-essai-enfermement-<pid>`, créé par `create_dir_all`, qui accepte un
dossier existant.

**Scénario.** Lancé à la main par root (sans le `PrivateTmp=yes` de l'unité), un utilisateur local qui a créé
d'avance ces dossiers pour une plage de PID, avec un fichier `espace`, fait échouer l'essai. Le résultat est
« critique » : `ssh installer` refuse, et `verifier` ferme le service.

**Correction.** Prendre un dossier temporaire unique, créé en 0700 (`mkdtemp`), qui ne doit pas exister.

## B5 — Qui écrit à qui : lisible par tout utilisateur local et par chaque session (basse, confirmé)

**Où.** `compte.rs:227`, `:234`, `:252`, `:281` : `cles/`, `destinataires/`, `comptes/` et `relations/` en 0644. Le
doc 04 § 5 dit pourtant `root:<compte> 0640` pour `cles/`. `enfermement.rs:90` : Landlock ouvre toute la lecture de
`/etc/coffre` à chaque session.

**Conséquence.** La carte des relations, actif n° 2 du doc 03 (« qui envoie à qui »), et la liste des comptes et de
leurs clés sont lisibles par tout compte local du serveur, et par un `coffre-sftp` compromis.

**Correction.** `relations/` et `comptes/` en 0640 (lus par root, par le facteur via son groupe, et par chaque
compte pour son seul fichier, par ACL). Landlock limité à `relations/<compte>.txt`, `comptes/<compte>.txt` et
`destinataires/`.

## B6 — Une clé privée des accusés oubliée peut partir dans `donnees.tar` (basse, confirmé, cas rare)

**Où.** `crates/coffre_admin/src/facteur.rs:155-163` : une rotation interrompue après `cle::creer` laisse
`etc/coffre/facteur/cle_accuses.nouvelle`. `sauvegarde.rs:144` n'exclut que `cle_accuses`, et `sauvegarde.rs:251`
ne refuse que ce même nom exact.

**Correction.** Exclure de `donnees.tar` tout `etc/coffre/facteur/cle_accuses*` sauf `.pub`, et refuser le même
motif à la restauration. La rotation suivante efface déjà ce reste (`facteur.rs:156`) ; `facteur preparer` et
`verifier` devraient le signaler ou l'effacer aussi.

## B7 — Le contrôle des droits ne couvre pas les fichiers du facteur (basse, confirmé)

**Où.** `verifier.rs:581-611` (`controler_droits`) : ni `/etc/coffre/facteur/`, ni `facteur/anciennes/`, ni
`conservation.txt`, `derogation.txt` ou `/var/lib/coffre/journal`.

**Conséquence.** Une ancienne clé publique ajoutée dans `anciennes/` (dossier modifiable par erreur) ferait accepter
par `accuse verifier` et `verifier` des accusés signés par cette clé. Un `conservation.txt` modifiable laisserait
effacer le journal (`traces = 1`).

**Correction.** Ajouter ces chemins à la liste `Attendu::Root`, et vérifier le dossier du journal
(coffre-facteur, 0750).

---

## Relu sans rien trouver à signaler

- **Lecture des paquets SFTP** (`coffre_protocole`) : longueur vérifiée avant toute allocation (256 Kio) ; chaînes,
  poignées, chemins, extensions et attributs bornés ; `fin()` refuse les octets en trop ; aucune indexation ni
  arithmétique non vérifiée ; l'encodage borne la taille des réponses.
- **Chemins** (`chemin.rs`) : UTF-8, caractères de contrôle, caractères bidirectionnels et invisibles, `\` et `..`
  refusés ; composants bornés à 255 octets ; le stockage revalide chaque composant.
- **Vue et droits de la session** (`session.rs`, `vue.rs`) : dépôt en écriture seule et dans l'ordre (ni lecture, ni
  ajout, ni retour en arrière, ni changement de taille) ; destinataire vérifié contre les relations à l'ouverture,
  relu à l'`OPEN` et à la remise, et encore par le facteur (pas de dépôt sans relation trouvé) ; renommage limité au
  même destinataire et à un dépôt de la session ; `REMOVE` limité aux dépôts non remis de la session et à `/recus`
  (jamais un `.partiel`, jamais un fichier ouvert) ; liens symboliques, `MKDIR`, `RMDIR` et extensions inconnues
  refusés ; 32 poignées au plus ; pas de panique trouvée.
- **Lancement de `coffre-sftp`** (`coffre_serveur/src/lib.rs`) : argv exact, `SSH_ORIGINAL_COMMAND` = `internal-sftp`,
  quatre UID égaux et non nuls, UID unique dans `/etc/passwd`, profil exigé, `COFFRE_TRANSPORT` aux seules valeurs
  connues (`SetEnv` l'emporte sur le client, `AcceptEnv` absent) ; enfermement obligatoire avant la première
  requête ; garde seccomp contre une autre architecture et l'ABI x32 correcte.
- **Mode B** (`entete.rs`) : en-tête borné à 64 Kio, seules les stanzas `mlkem768x25519` et `*-grease` acceptées,
  au moins une ML-KEM, analyse sans panique.
- **Mode A et manifeste** : chiffrement au fil de l'eau, aucun clair écrit par le code, sous un nom aléatoire de
  128 bits (`create_new`, 0640) ; le nom d'origine (sans saut de ligne possible) ne va que dans le manifeste
  chiffré ; ordre manifeste → marque → renommage respecté ; un dépôt classique n'est jamais remis sans sa marque (le
  facteur exige le manifeste).
- **Configuration d'OpenSSH générée** (`ssh.rs`) : fichier complet ; groupe d'administration, révoqués et port
  validés (aucune injection de ligne ni de directive) ; `ForceCommand`, et le shell `coffre-sftp` qui revérifie, font
  double garde ; `TrustedUserCAKeys` limité aux comptes Coffre ; `RevokedKeys` global ; un `ForceCommand` de
  certificat est écrasé par celui de la configuration ; instance D9 limitée à `coffre-compat`, sans administrateur.
- **Clés SSH et autorité** (`compte::cle_ssh`, `autorite.rs`) : type annoncé = type encodé, 32 octets, rien après,
  options refusées, commentaire réécrit ; une seule clé d'autorité ; révocation sans doublon, et refus d'un certificat.
- **Import CSV** (`annuaire.rs`) : analyse sans panique, colonnes inconnues refusées, 2 000 comptes et 1 Mio au plus,
  tout contrôlé avant la première création ; chaque champ repasse par les contrôles de `compte creer`.
- **Accusés et signatures** (`accuse.rs`, `cle.rs`, `coffre_signature`) : lecture stricte et réécriture canonique
  avant de vérifier ; Ed25519 `verify_strict` et ML-DSA-65 exigés ensemble ; clé retrouvée par son identifiant
  (SHA-256 des deux parties publiques) ; un v1 n'est accepté que d'une ancienne clé Ed25519 seule ; borne
  `retiree_apres` ; 8 Kio au plus. Aucun contournement trouvé.
- **Journal chaîné** : forme stricte, numéros consécutifs, chaîne, ancre et doublons vérifiés ; journal altéré :
  arrêt avant toute remise ou tout effacement (sûr, au prix de la disponibilité : voir H2 et M3).
- **Facteur, hors M2** : noms filtrés (identifiant hexadécimal de 32 caractères, noms de compte), `O_NOFOLLOW`,
  `create_new`, copie vérifiée par empreinte, reprise après coupure, verrou du journal, unité systemd durcie
  (`PrivateNetwork`, `ProtectSystem=strict`, `NoNewPrivileges`, filtre d'appels système).
- **Conservation** : réglages lus strictement (refus au moindre doute) ; seuls des fichiers ordinaires aux noms de
  Coffre ; un lien est effacé, jamais suivi ; accusés retirés avant leur maillon, arrêt au premier maillon encore
  utile.
- **Commandes lancées** (`systeme.rs`, `verifier.rs`, `sauvegarde.rs`, `alerte.rs`) : jamais de shell ; chemins
  absolus ou PATH fixé, environnement vidé ; PID vérifié avant `kill` ; courriel : objet en base64, hôte filtré,
  caractères de contrôle retirés, `-t` sans destinataire tiré du corps ; JSON et syslog correctement échappés.
