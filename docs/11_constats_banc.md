# 11 — Constats du banc de test

Ce que le banc a montré, avec la preuve. Une affirmation de la conception qui n'est pas encore passée par le banc
reste une hypothèse ; quand le banc la contredit, c'est la conception qui change.

## Le banc (lot 1.1, monté le 21/12/2026)

- Image `banc/image` : Debian trixie figée par empreinte, `openssh-server` de Debian
  (`OpenSSH_10.0p2 Debian-7+deb13u4`). Configuration complète écrite à partir du doc 04, sans le `sshd_config` de
  Debian. Clé d'hôte ed25519 fournie par le script et épinglée chez les clients (`StrictHostKeyChecking yes`).
- Conteneur sans privilèges superflus : `--cap-drop ALL` puis seulement CHOWN, SETUID, SETGID, SYS_CHROOT,
  NET_BIND_SERVICE, KILL, AUDIT_WRITE ; `no-new-privileges` ; 256 Mo ; écoute sur `127.0.0.1:2222` seulement.
- Comptes d'essai : `essai_alice` (internal-sftp enfermé), `essai_bob` (serveur SFTP externe par ForceCommand, comme
  le sera `plisur-sftp`), `essai_nologin` (idem avec le shell nologin), `essai_refus` (révoqué par RefuseConnection).
- Utilisation, depuis le dossier du projet :

```powershell
.\banc\banc.ps1 construire   # une fois
.\banc\banc.ps1 demarrer     # génère les clés d'essai dans banc\cles_essai (non versionné)
.\banc\banc.ps1 essayer      # résultats dans banc\resultats (non versionné)
.\banc\banc.ps1 arreter
```

## Résultats du 21/12/2026

| Vérification | Client | Résultat | Preuve |
|---|---|---|---|
| Connexion et dépôt par internal-sftp enfermé | OpenSSH 10.0 (Debian) | OK | `put` puis `ls` montre le fichier ; le compte voit `/` = sa racine |
| Échange de clés | OpenSSH 10.0 | OK | `kex: algorithm: mlkem768x25519-sha256` |
| Protection Terrapin (« strict KEX ») | OpenSSH 10.0 et Windows 9.5p2 | OK | `kex-strict-s-v00` annoncé par le serveur, `kex-strict-c-v00` par les deux clients |
| Serveur SFTP externe lancé par ForceCommand, shell `/bin/sh` | OpenSSH 10.0 | OK | `Starting session: forced-command (config)` puis session normale |
| Même chose avec le shell `nologin` | OpenSSH 10.0 | refusé | session ouverte, commande jamais lancée, `Exit status 1` |
| Compte révoqué par `RefuseConnection` dans un `Match User` | OpenSSH 10.0 | refusé | journal sshd : `administratively prohibited connection for essai_refus` |
| Compte au mot de passe verrouillé (`!`), `UsePAM no`, connexion par clé | OpenSSH 10.0 | refusé | `User essai_bob not allowed because account is locked` |
| Client sans post-quantique (`curve25519-sha256`, `diffie-hellman-group14-sha256`) | OpenSSH 10.0 | refusé | `no matching key exchange method found` |
| Chiffrement faible (`aes128-ctr`) | OpenSSH 10.0 | refusé | `no matching cipher found` |
| Connexion avec l'OpenSSH livré dans Windows 11 | `OpenSSH_for_Windows_9.5p2` | **refusé** | voir C2 |

## Constats

**C1 — Le post-quantique marche de bout en bout avec un client à jour.** Debian 13 négocie
`mlkem768x25519-sha256` avec la configuration du doc 04, avec la protection Terrapin.

**C2 — L'OpenSSH livré avec Windows 11 n'a aucun échange de clés post-quantique.** `ssh -Q kex` sur le poste de
Guillaume (OpenSSH_for_Windows_9.5p2) ne liste que des algorithmes classiques ; demander
`sntrup761x25519-sha512@openssh.com` ou `mlkem768x25519-sha256` répond `Unsupported KEX algorithm`. Le serveur refuse
donc la connexion. La version 10.0.0.0p2 de Win32-OpenSSH ajoute les deux algorithmes, mais elle est publiée comme
« preview » sur GitHub, pas dans Windows. WinSCP, lui, annonce les deux hybrides (NTRU Prime et ML-KEM avec
Curve25519) dans sa documentation. Pour FileZilla, un ticket récent demande encore le statut du post-quantique : à
tester au lot 1.8, sans rien supposer.
Confirmé le 21/12 au lot 1.8 sur un dépôt réel : la version 9.5p2 est refusée, la version de Microsoft publiée
sur GitHub (10.4p1) passe en `mlkem768x25519-sha256` (doc 17).

**C3 — `RefuseConnection` fonctionne dans un bloc `Match` sous OpenSSH 10.0**, ce qui valide la révocation
immédiate prévue (D5, `plisur-admin revoquer`, devenu `plisur-admin compte revoquer`). Effet de bord : chaque refus coûte 10 secondes de pénalité à
l'adresse source (`PerSourcePenalties`, valeurs par défaut `refuseconnection:10`, blocage au-delà de 15 s cumulées,
600 s au plus). Derrière la box d'un cabinet, tous les postes partagent une adresse : un poste révoqué qui
réessaie toutes les minutes (synchronisation WinSCP) peut bloquer ses collègues.

**C4 — Un programme lancé par `ForceCommand` passe par le shell du compte.** Avec `nologin`, la session s'ouvre mais
la commande ne tourne jamais ; avec `/bin/sh`, elle tourne. `internal-sftp` n'en dépend pas (il tourne dans sshd).
Conséquence : si un compte Plisur avait `/bin/sh` et qu'une erreur de configuration faisait sauter le bloc `Match`,
le compte aurait un shell.

**C5 — Avec `UsePAM no`, le mot de passe du compte doit valoir `*`, pas `!`.** Un compte « verrouillé » (`!`) est
refusé même par clé. `plisur-admin` crée donc les comptes avec `*` (aucun mot de passe possible, compte actif) et
verrouille avec `!` en plus de RefuseConnection pour révoquer : deux verrous indépendants.

**C6 — Ce que sshd transmet au shell sous `ForceCommand` (banc en CI, 21/12).** Le shell du compte reçoit
`-c <commande forcée>` et la variable `SSH_ORIGINAL_COMMAND` vaut la commande de la ligne `Subsystem sftp`
(`internal-sftp`) quand le client demande SFTP ; elle est absente pour un shell interactif et vaut la commande tapée
pour `ssh hôte commande`. C'est ce que `plisur-sftp` vérifie avant de lire un octet : shell et commande refusés,
dépôt accepté, avec OpenSSH 10.0p2 et l'échange de clés ML-KEM.

**C7 — Sans capacités, root ne lit pas les dossiers des comptes.** Le conteneur du banc démarre avec `--cap-drop ALL`
et sept capacités, sans `DAC_OVERRIDE` ni `DAC_READ_SEARCH` : un `find` lancé en root dans le conteneur se voit
refuser `/srv/plisur/comptes/<compte>` (0700). Les vérifications du disque passent donc par `docker export`. Pour la
production : un service qui n'a pas besoin de lire les dépôts (journal, supervision) ne doit pas recevoir ces deux
capacités, même en root.

**C8 — Sans `ClientAliveInterval`, une liaison perdue garde la session et le dépôt partiel ouverts.** Essai réseau du
21/12 (`banc/essais/essai_reseau.sh`, netem sur l'interface locale, MTU 1500) : quand plus aucun paquet ne passe
(téléphone sans signal, câble arraché), OpenSSH 10.0 par défaut (`ClientAliveInterval 0`) n'en sait rien : session et
fichier `.partiel` encore là après 150 s (ils ne tomberaient qu'avec le keepalive TCP du noyau, au bout de deux heures).
Corrigé dans la configuration générée : `ClientAliveInterval 15`, `ClientAliveCountMax 4` ; nettoyés en 75 s, et
`verifier` les contrôle. Le reste de l'essai passe tel quel : 4 Mo sur une ligne à 40 ms ± 15, 3 % de pertes, doublons
et désordre arrivent identiques (31 s) ; six envois avec 0,05 % d'octets abîmés arrivent identiques (la somme de
contrôle TCP rejette les paquets abîmés, le MAC de SSH serait la seconde barrière) ; une coupure franche efface le
partiel et ne remet rien ; un téléchargement coupé reprend avec `reget` sans tout recommencer ; une reprise d'envoi
(`reput`) est refusée sans jamais recoller un fichier. Limite assumée du mode A : un envoi coupé recommence à zéro
(le serveur ne garde pas la clé du chiffrement en cours) ; le client Plisur enverra par morceaux (phase 2).

**C9 — Dans un conteneur, systemd ne peut ni monter les identifiants ni créer l'espace réseau privé (22/12).** Essai
du paquet sous systemd (`banc/paquet_systemd.ps1`, Debian 13, systemd 257, capacité SYS_ADMIN sans mode
« privileged »). `LoadCredential=` annonce un dossier d'identifiants qui n'existe pas, même pour root sans aucun
durcissement. Le facteur s'arrêtait donc sur « clé absente », alors qu'il marchait lancé à la main. Corrigé : si le
dossier annoncé ne contient pas la clé, le facteur lit celle de `/etc/plisur/facteur` (0400, son utilisateur seul) et
l'écrit par une ligne `AVIS`. `PrivateNetwork=yes` n'est pas appliqué non plus (systemd le signale et continue). Le
reste du durcissement est accepté, et la remise réussit par le service. ~~À vérifier sur une vraie machine Debian 13~~
**Vérifié le 22/12** dans une machine Hyper-V Debian 13.8 (systemd 257, `banc/machine.ps1`, 11/11) : la clé passe par
`LoadCredential` (aucune ligne `AVIS`), l'espace réseau privé s'applique (une seule interface visible), et l'unité de
la dérogation D9 démarre et s'arrête par systemd.

**C10 — Sur un noyau sans Landlock, Plisur refusait toute session sans que rien ne le dise avant (22/12).** Trouvé en
mesurant les systèmes (doc 19 § 1) : `plisur-sftp` refuse une session qu'il ne peut pas enfermer (lot 1.3), mais
`verifier` ne lisait que `/sys/kernel/security/lsm` (absent dans un conteneur : « non vérifiable ») et l'installation
ne vérifiait rien. Corrigé : `verifier` et `ssh installer` font un **essai réel** dans un processus jetable
(`plisur-admin enfermement essayer`, le code même des sessions) ; sans Landlock, `verifier` est critique et
l'installation est refusée avec la raison (« il faut un noyau Linux 5.13 ou plus récent, avec Landlock actif »).
Essayé : noyau sans Landlock simulé par un profil seccomp qui répond ENOSYS (`banc/essais/essai_sans_landlock.sh`) ;
essai refusé, installation refusée. **Sur une vraie Debian 11** (22/12 au soir, noyau 5.10.0-46, machine Hyper-V,
`banc/essais/essai_machine_ancien.sh`, 3/3) : apt refuse le paquet (OpenSSH 10 exigé, la 8.4 est installée) ;
forcé par `dpkg -i`, le script d'avant installation le refuse (« noyau Linux 5.10.0-46-cloud-amd64, il faut 5.13
au moins ») ; ni paquet, ni programme, ni utilisateur, ni dossier ne restent.

**C11 — Sans la capacité CAP_FSETID, les boîtes de relation perdaient leur bit setgid et le facteur ne lisait plus
rien (22/12).** Trouvé par le premier essai de l'image du serveur (`cargo xtask conteneur`), lancée avec le moins de
capacités possible. `relation ajouter` crée `sortie/<vers>/` en 2770 dans une boîte qui donne déjà le groupe du
facteur ; root n'étant pas membre de ce groupe, le noyau retire le bit setgid sans erreur quand CAP_FSETID manque.
Les fichiers déposés prennent alors le groupe du déposant, et le facteur échoue (« Permission denied ») à chaque
tournée. `verifier` ne contrôlait pas ces boîtes. Corrigé : `plisur-admin` exige le mode après chaque création (et le
repose sur une boîte existante), sinon il refuse en nommant la capacité ; `verifier` contrôle aussi les boîtes de
relation ; l'image documente ses dix capacités, FSETID comprise. Essayé : avec FSETID, dépôt remis et déchiffré ;
sans elle, relation refusée avec la raison.

**C12 — Hors de Debian : un nom de service, une sortie coupée, et une version d'OpenSSH mal attribuée (22/12).**
Trouvés en construisant le `.rpm` et en essayant les paquets sur Ubuntu 26.04 et Fedora 43 (`cargo xtask paquets`).
(1) Le service OpenSSH s'appelle `sshd` sous Fedora et RHEL, `ssh` sous Debian et Ubuntu : `plisur-admin` ne
rechargeait que `ssh`, donc `ssh installer` aurait échoué sous systemd sur Fedora. Corrigé : il recharge l'unité qui
existe (test `unite_openssh_selon_le_systeme`), et l'autocontrôle se place après l'une ou l'autre. (2) `dnf` coupe la
sortie des scripts du paquet à la largeur du terminal (80 colonnes sans terminal) et, sous la locale C, en retire les
lettres accentuées : les messages du `.rpm` sont en lignes courtes, et l'essai lance `dnf` sous une locale UTF-8, comme
un vrai système. (3) J'avais écrit que `RefuseConnection` n'existait que depuis OpenSSH 10.0, et donc que D1 ne pouvait
pas descendre à 9.9. Faux : l'essai sur AlmaLinux 10 (`banc/essais/essai_openssh_9_9.sh`) montre que la fermeture
marche en 9.9, ce que confirment les notes de version d'OpenSSH 9.9. D1 reste à 10.0 pour une autre raison, vérifiée :
la séparation de l'authentification dans `sshd-auth` (doc 19 § 1). Essayé : 42 vérifications sur les trois systèmes,
et le cas AlmaLinux en trois vérifications.

**C13 — L'OpenSSH livré avec Windows ne peut pas administrer un serveur Plisur (22/12).** Trouvé pendant l'essai sur
la machine virtuelle : après `plisur-admin ssh installer`, le client OpenSSH 9.5 de Windows ne trouve aucun échange de
clés commun, même pour un administrateur. C'est voulu : le post-quantique vaut aussi pour l'administration (aucun
administrateur sur la dérogation D9). Mais un administrateur sous Windows doit le savoir avant de brancher OpenSSH,
sinon il perd l'accès à distance. Corrigé dans la documentation (doc 17, guide d'installation à venir) : OpenSSH 10 de
Microsoft (PowerShell/Win32-OpenSSH, binaire signé, utilisable sans installation), PuTTY 0.83 ou plus récent, ou
WinSCP. `banc/machine.ps1` utilise le premier, empreinte SHA-256 et signature vérifiées.

## Décisions qui en découlent

| N° | Décision | Constat |
|---|---|---|
| D8 | Le shell de connexion d'un compte Plisur est **`plisur-sftp` lui-même** (modèle de `git-shell`) : appelé par sshd sous la forme `plisur-sftp -c <commande>`, il n'accepte que sa propre commande et refuse tout le reste. Une erreur de configuration ne peut plus donner de shell. | C4 |
| D9 | Le post-quantique reste **obligatoire par défaut**. **Réalisé le 22/12** (doc 04 § 4, essai `essai_derogation.sh`). La liste des clients compatibles est publiée et tenue à jour par le banc (WinSCP recommandé sous Windows). L'accès sans post-quantique (Q4) existe, **désactivé par défaut**, ouvert **compte par compte** par l'administrateur, sur un port séparé ; chaque dépôt arrivé ainsi est marqué « transport classique » dans l'accusé de réception et le journal. En mode B le contenu est déjà chiffré `age1pq` avant de partir, le risque se limite alors aux métadonnées. | C2 |
| D10 | `plisur-admin revoquer` (aujourd'hui `plisur-admin compte revoquer`) pose RefuseConnection, et coupe les sessions ouvertes ; aucun compte n'a de mot de passe utilisable (« * », constat C5), il n'y a donc rien à verrouiller en plus. Les pénalités par adresse d'OpenSSH restent à leurs valeurs par défaut ; déclarer les adresses fixes d'un client (liste d'exemption, `PerSourcePenaltyExemptList`), avec trace dans le journal, est **prévu, pas encore fait** : d'ici là, l'administrateur l'écrit lui-même dans `sshd_config`. | C3, C5 |

**C14 — Après `ssh installer`, un administrateur à clé seule ne pouvait plus se reconnecter (22/12).** Trouvé sur les
machines Hyper-V : l'essai tournait dans la session ouverte avant, mais une nouvelle connexion de l'administrateur
`essai` était refusée (« Permission denied (publickey) »), sur Debian 13 comme sur Fedora 44. Cause : celle de C5,
pour les administrateurs. Avec `UsePAM no`, OpenSSH refuse tout compte au mot de passe verrouillé (`!` en tête dans
`/etc/shadow`), même avec sa clé ; or cloud-init, et bien des installations à clé seule, créent l'administrateur
ainsi. Un serveur distant pouvait donc perdre son seul accès d'administration. Corrigé : `ssh installer` refuse,
sans rien changer, quand aucun membre du groupe d'administration ne pourrait se reconnecter, et dit quoi faire
(`usermod -p '*' <nom>` : aucun mot de passe possible, compte actif ; ou `passwd <nom>`) ; il avertit pour chaque
membre verrouillé ; `verifier` le dit aussi (doc 10, contrôle 8, avertissement). Essayé : banc
`administrateur_verrouille_refuse`, et sur chaque machine propre, une reconnexion de l'administrateur après l'essai
(`administrateur_garde_l_acces`, `banc/machine.ps1`).

**C15 — Sous SELinux, l'autocontrôle durci ne pouvait pas interroger chrony (22/12).** Trouvé sur Fedora 44, SELinux
strict : à chaque `verifier` lancé par son service, le journal d'audit gardait des refus (`nnp_transition` de
`plisur-admin` vers `chronyc_t`, puis `chronyd` refusé en répondant à `chronyc`). `chronyc` a son propre domaine
SELinux ; sous `NoNewPrivileges`, le noyau refuse la transition et le lance dans le domaine du service, que `chronyd`
n'a pas le droit de joindre. Rien n'était faux (l'heure était lue ensuite par `timedatectl`), mais un autocontrôle
qui laisse des refus à chaque passage noie les vrais. Corrigé : là où SELinux est chargé et le processus est sans
nouveaux privilèges, `verifier` ne lance plus `chronyc` et lit la synchronisation par `timedatectl` ; lancé à la
main par un administrateur, il garde l'écart mesuré par chrony. Garder `NoNewPrivileges` passe avant l'écart à la
seconde près. Essayé : test `chronyc_evite_sous_selinux_sans_nouveaux_privileges`, et `aucun_refus_selinux` sur une
Fedora 44 neuve (`banc/essais/essai_machine_fedora.sh`, 8/8). Au passage, `banc/machine.ps1` ne note plus un
environnement comme essayé quand son essai a échoué.

**C16 — Dans le conteneur, les durées de conservation n'étaient jamais appliquées (22/12).** Trouvé en relisant le
cycle de vie de l'image (maintenance § 6) : l'ajout des durées de conservation avait branché `plisur-facteur conservation` sur une
minuterie systemd, que le conteneur n'a pas ; `verifier` ne le voyait pas, puisque son contrôle de la minuterie ne
vaut que sous systemd. Un serveur en conteneur aurait gardé fichiers oubliés, journal et accusés sans fin.
Corrigé : `conteneur/demarrage.sh` l'applique au premier tour (comme `Persistent=true`), puis chaque jour, sous
l'UID du facteur. Essayé : `conservation_dans_le_conteneur` dans `cargo xtask conteneur` (20/20) et sous Podman sur
une Fedora 44 neuve (`essai_machine_conteneur.sh`, 14/14).

**C17 — Un morceau renvoyé après une coupure pouvait rester en double dans l'entrée (23/12).** Le banc
(`essai_client_plisur.sh`) a échoué trois fois dans la nuit, toujours avec 42 fichiers téléchargés et 40 effacés.
Si la coupure tombe juste après qu'un morceau est arrivé sur le serveur mais avant que le client l'ait noté, la
reprise le renvoie ; le facteur remet les deux copies, l'ouverture n'en emploie qu'une, et l'autre n'est ni rangée
ni effacée. Rien n'est ouvert deux fois ni perdu, tout reste chiffré : une entrée jamais vide, une place perdue
jusqu'à la conservation. Corrigé : à l'ouverture, les copies en double d'un morceau, et celles du
manifeste identiques octet pour octet, partent avec leur envoi (rangées, puis effacées sur le serveur), sans seconde
ouverture ni seconde ligne au bilan ; un autre manifeste pour le même envoi suit le chemin ordinaire.
Essayé : test `copies_en_double_parties_avec_leur_envoi` (tout remis en double, une seule ouverture, l'entrée se
vide), puis le banc entier.

**C18 — La restauration était toujours refusée sur un serveur fraîchement installé (23/12).** Trouvé en écrivant le
guide de l'administrateur, en suivant le chemin d'un vrai administrateur : installer le paquet, puis restaurer.
Le `postinst` du paquet (et le premier démarrage du conteneur) crée la clé des accusés ; `plisur-admin restaurer`
refusait tout serveur qui en avait une (« serveur pas neuf »). L'essai de sauvegarde ne le voyait pas : il effaçait
tout `/etc/plisur` avant de restaurer, ce que ne fait aucun administrateur. Corrigé : une clé des accusés sans compte,
ni journal, ni ancienne clé n'a jamais rien signé ; celle de la sauvegarde la remplace, et la sortie le dit. Une clé
qui a déjà tourné (anciennes clés présentes) reste un refus. Essayé : test `sauvegarde_puis_restauration_sur_un_serveur_neuf`
(clé neuve remplacée, clé ayant tourné refusée), et `essai_sauvegarde.sh` recrée la clé comme le paquet avant de
restaurer.

**C19 — Premier essai sur une vraie liaison : un téléphone en Wi-Fi dépose 20 Mo, par câble, près de la box et à
travers trois murs, reçus identiques (23/12).** Un téléphone Android 16, client `sftp` de l'OpenSSH de Termux, clé Ed25519 propre au
téléphone, clé d'hôte du serveur épinglée (`StrictHostKeyChecking=yes`), dépose 20 000 000 octets aléatoires pour le
compte « cabinet » sur un serveur Plisur en conteneur (image du banc) sur un poste de développement. Le chemin est un
vrai Wi-Fi domestique ; le port du téléphone rejoint le serveur par un renvoi d'adb sur ce Wi-Fi (`adb reverse`), sans
rien ouvrir dans le pare-feu du poste. Durées mesurées par `time` sur le téléphone :

| Position | Signal du téléphone | Ping du poste vers le téléphone | Envoi de 20 Mo | Débit |
|---|---|---|---|---|
| câble USB (renvoi d'adb sans radio) | — | — | 0,9 s | 22 Mo/s (180 Mbit/s) |
| à côté de la box | — | 10 sur 10 ; 15 / 46 / 95 ms | 19 s | 1,05 Mo/s (8,4 Mbit/s) |
| trois murs, une quinzaine de mètres | 2,4 GHz, 802.11n, −74 à −76 dBm, lien négocié à 11 Mbit/s | 8 sur 10 ; 89 / 334 / 1 324 ms (min. / moy. / max.) | 2 min 33 s | 131 Ko/s (1,05 Mbit/s) |

Le téléphone n'a calculé que 0,3 à 0,6 s par envoi, et le renvoi d'adb porte 180 Mbit/s par câble : le temps est
celui du Wi-Fi. Le poste lui-même était en Wi-Fi (lien à 130 Mbit/s) : deux sauts radio sur le même réseau. Un second
envoi à travers les trois murs, à 13 h 55, n'a pas joint le serveur (aucune connexion dans son journal, le ping
passait) ; la cause n'a pas été établie. Restent à faire : des répétitions à chaque position, et une coupure en plein
envoi sur cette liaison (le serveur doit jeter le partiel, constat C8). Demande de Guillaume pendant l'essai : que le
client dise quand la liaison est trop lente et conseille de brancher. Échange post-quantique ; le fichier est chiffré pendant qu'il arrive
(seul un `.age.partiel` sur le disque), puis reçu et ouvert par le vrai client Plisur sous Windows : même empreinte
SHA-256 (`4d36d639…4343`), même taille, à chaque fois. Reste à faire ([#10](../../../issues/10)) : la 4G ou la 5G et un serveur chez un hébergeur
(pilote).

**C20 — Un conteneur neuf sur les volumes d'un ancien refusait tous les comptes (24/12).** Trouvé en suivant le guide
de l'administrateur pas à pas : la mise à jour de l'image (§ 11) retire l'ancien conteneur et en lance un neuf
sur les mêmes volumes. Clés, profils, espaces et journal étaient bien gardés, mais pas les utilisateurs système :
`/etc/passwd` est dans l'image, pas dans un volume. `migrer` ne faisait que le signaler (« utilisateur système
absent ») et `verifier` trouvait six écarts critiques ; aucun compte ne pouvait se connecter. `cargo xtask conteneur`
ne le voyait pas : il relançait le même conteneur (`docker restart`), qui garde son `/etc/passwd`. Corrigé : `migrer`
recrée l'utilisateur qui manque avec l'UID que garde son espace (seulement un UID de compte ordinaire, 1000 à 60000 ;
sinon il le laisse à l'administrateur), le groupe de la dérogation D9 et ses membres (consignés désormais dans
`/etc/plisur/comptes_compat.txt`) ; l'image lance `migrer` à chaque démarrage ; les identifiants du facteur et du
groupe des comptes sont fixés dans l'image, pour qu'une image reconstruite sur une Debian plus récente lise encore les
volumes. Essayé : test `conteneur_neuf_comptes_recrees_avec_l_uid_de_leur_espace`, et `cargo xtask conteneur` remplace
désormais le serveur par un conteneur neuf sur ses volumes (mêmes UID, mêmes clés, `verifier` sans critique, dépôt
accepté).

## À faire passer par le banc ensuite

- ~~Lot 1.2 : `plisur-sftp` en shell de connexion (D8)~~ **fait le 21/12** : workflow « Banc », 16 vérifications de bout en bout (`banc/essais/banc_ci.sh`). Les essais du lot 1.1 (`banc.ps1`) restent pour comparer OpenSSH pour Windows.
- Lot 1.8 : WinSCP, FileZilla, PuTTY `psftp`, Cyberduck, et Win32-OpenSSH 10.0 « preview », chacun avec sa version.
