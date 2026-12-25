# 18 — Le parcours de bout en bout, refait à la main

> Journal de travail de Claude, l'assistant d'IA qui écrit le code de Plisur (README, « Comment ce projet est
> fait ») : « je », c'est lui ; Guillaume Piron porte le projet et décide.

22/12/2026, 4 h 50. Question de Guillaume (4 h 42) : au-delà des tests unitaires, rien ne prévoyait de tester
l'interface graphique, et les installeurs manquaient au programme ; comment en être sûr ? Ce document refait le chemin de
chaque personne, de la découverte à la désinstallation. Pour chaque étape : ce qui existe, ce qui le prouve, ce qui
manque, et quand il était prévu de s'en charger. Les manques ont été planifiés le même jour.

> **Les tableaux des § 1 et § 2 sont l'état du 22/12 à 4 h 50**, gardés tels quels pour montrer d'où l'on partait.
> Depuis, les manques qu'ils listent ont été faits : vérification des
> téléchargements (§ 3, point 4), alerte, JSON et SIEM, `plisur-admin migrer`, installeur MSI par
> utilisateur essayé sur un Windows neuf, écrans testés, `plisur diagnostic` côté client. L'état courant est dans le
> [README](../README.md) ; ce qui reste à faire, dans les tickets ouverts.

## 0. Les clés : aucune ne voyage

Règle : aucune clé dans le dépôt ni dans un paquet. Chaque clé naît sur la machine qui s'en sert et n'en sort pas.

| Clé | Où elle naît | Preuve |
|---|---|---|
| Clés d'hôte SSH du serveur | sur le serveur, à l'installation d'openssh-server | paquet Debian |
| Clé des accusés (facteur) | sur le serveur, par le `postinst`, lisible par le seul utilisateur du facteur | essai du paquet, 14 sur 14 |
| Identité d'un utilisateur (`age1pq` et Ed25519) | sur son poste, au premier lancement, protégée par DPAPI | **à prouver** (24/12, 25/12) : premier lancement réseau coupé, aucune connexion avant l'ajout d'un serveur |
| Clé de signature des versions | sur le poste de Guillaume, jamais sur GitHub | **à préparer** (26/12) : la chaîne de publication n'utilise aucune clé stockée sur GitHub (attestation de provenance sans clé) ; sommes et dépôt apt signés chez Guillaume par un script préparé |

Vérifié le 22/12 : aucune clé privée dans l'arbre suivi (recherche des en-têtes de clés) ; gitleaks parcourt tout
l'historique à chaque push ; les fichiers suivis dont le nom contient « cle » sont du code source et le script qui
crée les clés d'essai au moment de l'essai.

## 1. L'administrateur du serveur

| # | Étape | Existe | Prouvé par | Manque | Prévu |
|---|---|---|---|---|---|
| 1 | Trouver Plisur, le télécharger | site réel (`site/`), page « Télécharger et vérifier » | `site/construire.py` (règles du site, `site/lisez_moi.md`), Chrome clair et sombre, 1280 et 390 px, 23/12 | le domaine et la mise en ligne, après la publication du dépôt | 26/12 (fait le 23/12) |
| 2 | Vérifier ce qu'il a téléchargé | — | — | sommes signées par la clé de Guillaume, attestation de provenance, mode d'emploi pas à pas | 26/12 |
| 3 | Installer | paquets `.deb` et `.rpm` | 51 sur 51 sur Debian 13, Ubuntu 26.04 et Fedora 43 propres ; 14 sur 14 sur une vraie machine Debian 13 (constat C9, 22/12) | le dépôt apt signé | 25/12 ; 26/12 |
| 4 | Brancher OpenSSH | `plisur-admin ssh installer` (avec un client SSH post-quantique pour l'administrer ensuite depuis Windows : constat C13 ; refusé si plus aucun administrateur ne pourrait se reconnecter : constat C14) | banc d'administration, 42 sur 42 ; reconnexion de l'administrateur vérifiée sur chaque machine propre | guide écrit le 23/12 ([`guides/guide_administrateur.md`](guides/guide_administrateur.md)) ; côté partenaire et destinataire, guides suivis seuls sur un Windows 11 neuf (23/12, 4 sur 4, serveur en conteneur) ; guide de l'administrateur suivi mot pour mot sur une Debian 13 neuve (24/12, 13 sur 13, `banc/essais/essai_guide_admin.sh` : chaque commande lue dans le guide lui-même, dépôt d'un partenaire remis chiffré) | fait (23/12) |
| 5 | Créer comptes et relations | `plisur-admin` ; import d'un export de l'annuaire, `compte importer` ; comptes à certificats seulement (EXG-24) | banc d'administration (import : tout ou rien, essai, relance) ; banc de l'autorité | — | fait (23/12) |
| 6 | Surveiller | `verifier` chaque heure | plus de 30 contrôles ; 9 sur 9 sous systemd | alerte, JSON, SIEM | 24/12, 25/12 |
| 7 | Passer à la version suivante | réinstallation sans perte | essai du paquet | passage d'une version à une **autre**, `plisur-admin migrer` | 22/12 ; 25/12 |
| 8 | Sauvegarder, restaurer | `plisur-admin sauvegarde`, `restaurer` | banc, 9 sur 9 ; restauration sur un serveur où le paquet vient de créer sa clé des accusés (23/12) | — | fait |
| 9 | Retirer | retrait et purge sans perte | essai du paquet | — | fait |

## 2. L'utilisateur du client Windows

| # | Étape | Existe | Prouvé par | Manque | Prévu |
|---|---|---|---|---|---|
| 1 | Télécharger le client | — | — | l'installeur ; non signé, il déclenche un avertissement fort de SmartScreen (§ 5) | 24/12 |
| 2 | Installer **sans droits d'administrateur** | — | — | installation par utilisateur, rien de changé dans le système | 24/12 |
| 3 | Premier lancement : son identité naît sur le poste | prévu | — | preuve réseau coupé ; clé illisible pour un autre compte Windows | 24/12 ; 25/12 |
| 4 | Garder son kit de récupération | ligne de commande : kit écrit à la création, `plisur kit verifier`, `--kit` (22/12) | test « poste perdu, identité neuve, kit » ; banc | l'écran vérifie que le kit est vraiment gardé (resaisie de quelques mots) ; essai « poste perdu » sur machine | 23/12 ; 25/12 |
| 5 | Ajouter un contact, vérifier son empreinte | maquette | — | écran testé ; alerte quand une clé change | 24/12 |
| 6 | Envoyer (glisser-déposer) ; la liaison coupe | maquette | — | écran testé ; vraie coupure pendant l'envoi | 24/12 ; 25/12 |
| 7 | Recevoir, ouvrir | maquette | — | Mark-of-the-Web posé et vérifié | 24/12 |
| 8 | Quand ça échoue | — | — | chaque erreur dite en français avec l'action à faire : serveur injoignable, empreinte du serveur changée, contact non vérifié, fichier altéré, disque plein | chaque créneau du 24/12 |
| 9 | Mettre à jour le client | — | — | **aucune connexion de vérification sans accord** ; voie Store : mises à jour par le Store ; sinon un bouton « Vérifier » qui lit une liste signée | 24/12 |
| 10 | Demander de l'aide | — | — | `plisur diagnostic` côté client, sans aucun secret, comme celui du serveur | 24/12 |
| 11 | Désinstaller | — | — | ne détruit jamais l'identité sans le demander ; une mise à jour la garde | 24/12 ; 25/12 |
| 12 | Changer de poste | kit prévu | — | voir l'étape 4 | 25/12 |

Le destinataire sans compte (un cabinet, par exemple) passe par les étapes 1, 2, 7, 8 et 11 avec le client Plisur (gratuit, comme tout le reste)
(24/12).

## 3. Guillaume, à la publication

1. Pousser le code : il ne contient aucune clé (§ 0).
2. Créer la clé de signature des versions sur son poste : une commande, `sh publication/creer_cle.sh` sous WSL
   (préparée le 23/12 ; une dizaine de minutes, phrase de passe et sauvegardes comprises).
3. Pousser l'étiquette `v<version>` : `publication.yml` construit le `.deb`, le `.rpm`, l'image du serveur,
   les clients Windows et Linux et la nomenclature, en essayant paquets et image de bout en bout au passage, atteste la provenance de chaque fichier et
   crée un brouillon de version. Les clients Linux sont compilés sur AlmaLinux 8
   (`publication/client_graphique.Dockerfile`) : glibc 2.28 suffit, essayé sur AlmaLinux 8, Ubuntu 20.04 et
   Debian 12 le 23/12 ; sa fenêtre s'ouvre sous Wayland et crée l'identité au clavier (Fedora 44, 8 sur 8). Répété sur
   le poste le 23/12 : image du serveur reconstruite et essayée, fichiers rassemblés comme le fait le workflow,
   signés avec une clé jetable, dépôt apt relu par l'apt de Debian 13.
4. Signer une version : `publication\preparer_version.ps1 -Version <étiquette>` vérifie l'attestation de
   provenance des fichiers construits, puis signe les sommes et le dépôt apt (`publication/signer_version.sh`). Rien
   de secret ne quitte son poste. Essayé le 23/12 avec une clé jetable, jusqu'à l'apt de Debian 13
   (`publication/lisez_moi.md`).
5. Après la première version publique : envoyer la demande de signature à SignPath Foundation (voie choisie le 22/12) ; préparée par Claude, envoyée par Guillaume.

## 4. Comment s'en assurer, au-delà des tests unitaires

Chaque niveau attrape ce que le précédent ne voit pas.

1. **Tests unitaires et d'intégration** : 435 aujourd'hui (25/12). Ils prouvent la logique, pas ce que voit l'utilisateur.
2. **Banc** : vrais OpenSSH, vrais clients SFTP, vrais paquets (`cargo xtask banc` : 217 vérifications ;
   `cargo xtask conteneur` : 22, dont les clients OpenSSH de Debian 12 et d'Ubuntu 24.04 ; `cargo xtask paquets` : 51,
   `.deb` et `.rpm` sur Debian 13, Ubuntu 26.04 et Fedora 43).
3. **Tests d'écran automatiques** : le backend de test de Slint fait tourner l'interface sans affichage (aucun pixel
   dessiné, texte mesuré avec une taille fixe). Chaque écran est ouvert ; chaque bouton est trouvé par son libellé
   accessible, puis actionné ; chaque état est vérifié : vide, erreur, hors ligne, nom de fichier très long, textes
   français longs. Un test parcourt tous les éléments et **échoue si un élément actionnable n'a pas de libellé** : sans
   libellé, un lecteur d'écran ne peut pas le nommer, et le test ne peut pas le trouver. Ces tests tournent dans
   l'intégration continue.
4. **Images des écrans** : rendu à 100, 150 et 200 %, en clair et en sombre, comparé aux maquettes du canevas. Un texte
   coupé ou un bouton qui déborde se voit. (Essayé le 22/12 : la vraie fenêtre, ouverte sur un dossier de démonstration, est capturée par Windows
   (`PrintWindow`), à l'échelle de l'écran de Guillaume, 150 % ; sous Linux, la fenêtre s'ouvre par WSLg.)
   **Fait le 22/12** : 24 images (4 onglets × 100, 150, 200 % × clair, sombre), onglets choisis par UI Automation ;
   aucun texte coupé ni débordement relevé. Écarts avec la première maquette,
   à reprendre : navigation en onglets au lieu de la barre latérale ; couleur d'accent de Windows au lieu du violet de
   la maquette (le violet est pris pour les pastilles d'état) ; pas d'export des accusés en PDF signé ; pas de
   « Tout enregistrer dans… ». **Repris le 23/12** : écrans « Envoyés » et « Clé et récupération » ; Reçus en
   tableau (fichier, expéditeur, reçu le, état « Nouveau / Ouvert ») ; « Ouvrir le fichier », « Afficher dans le
   dossier », « Enregistrer déchiffré dans… » (un champ plutôt qu'une boîte de dialogue, `decisions.md`) ; heures à
   l'heure du poste (« 23/12/2026 15 h 40 »).
   **Images sans affichage (23/12)** : `cargo run -p plisur_interface --example rendu_ecrans -- <dossier>` dessine la vraie
   interface par le rendu logiciel de Slint, avec les polices du système, sur un poste de démonstration, sans ouvrir de
   fenêtre (tous les écrans, clair et sombre, aux tailles demandées ; par défaut 1100 × 700 à 100 % et 800 × 600 à 150 %).
   Trouvé ainsi et corrigé avant toute capture : colonnes des tableaux mal alignées (largeurs tirées du texte de chaque
   ligne), pastilles étirées en hauteur, et à 800 × 600 à 150 % la note du bas poussée hors de la fenêtre par l'onglet
   le plus haut (détail des Reçus et Clé et récupération défilent désormais). Les images publiées ont été refaites
   depuis dans Windows Sandbox, sur un Windows neuf (compte `WDAGUtilityAccount`).
5. **Le vrai client sur le poste de Guillaume** : je m'en sers à l'écran comme un utilisateur, par l'arbre
   d'accessibilité de Windows (UI Automation) et à la souris : parcours complet, puis au clavier seul, puis avec le
   Narrateur. **Fait au clavier seul le 23/12** (0 h 25 à 0 h 40), version
   optimisée du jour, contre un vrai serveur Plisur en conteneur publié sur `127.0.0.1:2022`, tout dans un
   dossier d'essai du poste : identité
   créée (Tab, nom, Tab, Entrée) ; carte de « Cabinet Martin » ajoutée et vérifiée par son numéro de sécurité, le même
   des deux côtés ; un fichier de 3 Mo envoyé depuis l'écran, ouvert par Cabinet à l'identique (SHA-256) ; ses
   accusés relevés et vérifiés à l'écran ; un devis renvoyé par Cabinet, relevé et ouvert à l'écran à l'identique.
   Chaque champ et chaque bouton a un nom accessible ; l'indication des champs est lue comme aide. Écarts relevés :
   focus perdu après « Marquer vérifié », liste des accusés sans nom ni éléments, contact choisi non annoncé,
   messages d'état à vérifier avec le Narrateur ; dossier des reçus qui ne suit pas `--dossier`
   ; choix du serveur seulement en ligne de commande (dans la fenêtre depuis le 24/12) et heures en temps universel
   (corrigé le 23/12). **Narrateur fait le 23/12** (16 h 19 à 16 h 31, avec l'accord de Guillaume ; ce qu'il annonce relevé par un journal des événements d'accessibilité) : onglets, boutons et champs nommés et annoncés ; « Afficher dans le dossier » ouvre l'Explorateur sur le fichier. **Trouvé** : dans les listes, la flèche changeait la ligne à l'écran sans qu'aucun événement ne parte, le Narrateur ne lisait rien. **Corrigé le jour même** : le focus suit la ligne choisie dans les quatre listes, chacune dit « n sur N » ; focus rendu au contact après « Marquer vérifié » et « Ajouter la carte » ; liste des accusés navigable ; messages d'état et avis de connexion lente annoncés d'eux-mêmes (tests d'écran `le_focus_suit_la_ligne_choisie_pour_le_lecteur_d_ecran` et `focus_rendu_au_contact_accuses_au_clavier_et_messages_annonces`). **Vérifié sur le vrai Windows le 23/12 à 17 h 44**, avec le
   programme du MSI 602e397e et le journal d'accessibilité : Tab pose le focus sur la ligne choisie, chaque flèche le
   déplace (un événement de focus par ligne, avec son libellé), Tab en sort vers « Ouvrir », Maj+Tab y revient. Reste
   à l'écouter avec la voix du Narrateur, de jour ; Début et Fin ne font rien dans la barre d'onglets (le `TabWidget` de Slint) ; corrigé le 24/12 (test d'écran `debut_et_fin_dans_la_barre_d_onglets_et_pas_ailleurs`).
   **NVDA le 25/12** (2026.3.1, voix muette, chaque phrase relevée dans son journal), dans Windows Sandbox sans
   réseau, avec le MSI publié de la 0.9.0-rc2, au clavier seul : identité créée, message et étape suivante annoncés
   d'eux-mêmes, les sept onglets parcourus (« Contacts, onglet, 5 sur 7 »), tous les champs et boutons atteints par Tab
   nommés. **Trouvé** : aucune position dans les listes (NVDA la cherche dans la liste la plus proche de la ligne, qui
   n'avait ni nom ni nombre), « liste » dit deux fois, et une fenêtre plus haute que la place libre d'un petit écran.
   **Corrigé et réentendu le jour même** : « Cabinet Martin, Vérifié…, 1 sur 2 » ; la fenêtre s'arrête au-dessus de la
   barre des tâches. **Reste** : quand Plisur change d'onglet de lui-même (après la création de l'identité), Tab revient
   dans la barre sur le premier onglet et non sur l'onglet ouvert ; le `TabWidget` de Slint garde cette position pour
   lui. Sans perte d'information : chaque onglet est nommé, les flèches y mènent. **Listes remplies** (Reçus, Envoyés, Accusés),
   le même matin, sur les données de démonstration : chaque ligne lue avec sa position, Début et Fin suivis ; trouvé que
   les avertissements d'une ligne n'étaient pas lus à la flèche, corrigé (test `les_avertissements_se_disent_avec_la_ligne`).
   **NVDA sur l'accueil et Mon coffre (25/12)**, mêmes conditions : bienvenue, kit, les deux cartes, la liste (« 1 sur
   3 », Début et Fin suivis) et la question avant d'effacer sont dits d'eux-mêmes. **Trouvé et corrigé** : après « Garder »,
   le focus tombait sur la fenêtre ; il revient au fichier (test `mon_coffre_liste_et_confirmation`).
   **Le parcours de qui n'a que l'installeur (25/12)** : la 0.9.0 passait tous ces essais, et un premier utilisateur, sur
   un poste sans outils de développement ni serveur, n'a pas pu finir la mise en route. Les essais suivaient le guide, avec
   un serveur ; personne ne s'était demandé où aller sans lui. Depuis : `installeur\windows\sandbox\essayer.ps1 -Msi <msi>
   -Parcours`, dans un Windows neuf sans réseau, du double-clic sur le MSI au premier fichier rangé dans Mon coffre, ouvert,
   puis retrouvé après un nouveau lancement. **Obligatoire avant chaque version.** Règle : si l'on doit réfléchir pour
   suivre, c'est l'écran qui a tort.
   **Mon coffre à la vraie souris (25/12)** : `essayer.ps1 -Coffre <dossier des programmes>`, avec le vrai Explorateur et
   son presse-papiers : coller, sélection, clic droit, glisser dans un dossier, couper, copier vers l'Explorateur, glisser
   depuis lui, second lancement, effacer un lot ; 17 vérifications sur 17.
6. **Machines propres** : machines virtuelles Hyper-V neuves (`banc/machine.ps1`). Une Debian 13 (constat C9 : identifiants systemd et réseau privé du facteur ;
   **faite le 22/12**, `banc/machine.ps1`, 11 sur 11 ; **refaite le soir sur une machine neuve, 13 sur 13, puis 14 sur 14 avec la reconnexion de l'administrateur (constat C14)**, dont la
   conservation par son service durci sous un vrai systemd). **Passage à la version suivante** (22/12 au soir,
   `essai_mise_a_jour.sh`, 6 sur 6) : la version d'avant la conservation (994d367, paquet `0.1.0~avant1`) en service,
   un dépôt en attente ; le paquet actuel par-dessus active la minuterie de conservation, le dépôt est remis et
   déchiffré, journal et accusés se vérifient ; puis le retrait garde les données et la réinstallation les reprend.
   **Fedora 44** neuve, SELinux strict (`essai_machine_fedora.sh`, 8 sur 8, 22/12) : `.rpm` installé, minuteries
   actives, `ssh installer` (rechargement de `sshd`), dépôt remis, conservation et autocontrôle par leurs services,
   aucun refus SELinux pendant l'essai, administrateur toujours joignable (constats C14 et C15).
   **L'image sur un vrai hôte** (23/12, `essai_machine_conteneur.sh`, 14 sur 14) : Podman 5.8 en root sur une Fedora 44
   neuve, SELinux strict, l'image chargée telle que construite et lancée comme le dit `conteneur/lisez_moi.md` ;
   publiée sur 2022, le port 22 de l'hôte étant à son OpenSSH (le lisez-moi le dit désormais) ; Landlock et
   seccomp appliqués, dépôt par le port publié remis et déchiffré, conservation au premier tour (constat C16),
   clés gardées au redémarrage, aucun refus SELinux.
   **Un Linux de bureau sous Wayland** (23/12, `essai_machine_wayland.sh`, 8 sur 8) : Fedora 44 neuve, sway 1.11 sans
   écran physique (wlroots « headless », rendu logiciel), Xwayland coupé et `DISPLAY` retiré : `plisur-interface`
   (version optimisée) ouvre sa fenêtre en Wayland natif (`xdg_shell`), dessine l'écran avec ses polices, puis, au
   clavier seul (Tab, le nom, Tab, Entrée, par le clavier virtuel de Wayland), crée l'identité et son kit sur le
   disque ; l'écran passe aux onglets. Captures dans `banc/resultats/machine/plisur-f44w/`. Le harnais tient un
   clavier virtuel ouvert pendant tout l'essai : sans lui, le siège de sway n'a pas de clavier et chaque frappe en
   crée un puis le retire avant que la fenêtre s'y abonne (diagnostic `WAYLAND_DEBUG`), ce qu'aucun bureau réel ne
   fait. Ce programme, construit sous Ubuntu 24.04, exige la glibc 2.39 ; la version publiée est donc compilée sur
   AlmaLinux 8 (glibc 2.28, § 3).
   **Debian 11** (noyau 5.10 sans Landlock, OpenSSH 8.4 ; `essai_machine_ancien.sh`, 3 sur 3) : apt refuse (OpenSSH 10
   exigé), `dpkg -i` aussi (le script d'avant installation refuse le noyau), rien ne reste. Pour cette machine, le
   démarrage sécurisé a dû être coupé (le micrologiciel de Hyper-V n'accepte plus le shim de Debian 11) et
   `hyperv-daemons` ne s'installe plus (dépôt de sécurité vidé) : `machine.ps1` prend alors l'adresse dans la table
   de voisinage du commutateur. Et
   un Windows 11 neuf (image d'évaluation de Microsoft si elle est encore proposée ; sinon le bac à sable Windows, que
   seul Guillaume peut activer, avec droits d'administrateur et redémarrage). On n'y installe **qu'à partir du guide
   publié**.
7. **Échecs provoqués** : liaison coupée pendant un envoi, disque plein, empreinte du serveur changée, fichier altéré,
   poste perdu puis kit de récupération sur un poste neuf, premier lancement réseau coupé.
   **Réseau réel simulé** (23/12, banc local, `essai_reseau_nat.sh`, 6 sur 6) : le poste derrière un routeur qui traduit
   les adresses comme une box (masquerade nftables), sur un lien à MTU 1280, et un routeur qui oublie une connexion
   muette après 30 s puis jette ses paquets ; dépôt OpenSSH de 8 Mo et envoi du client Plisur de 17 Mo remis et
   identiques ; le serveur ne voit que l'adresse du routeur ; une session muette 45 s survit grâce aux messages de
   maintien du serveur (`ClientAliveInterval 15`). Témoin : sans eux, la même session reste bloquée (vérifié à la
   main le 23/12). Le chemin où un lien du milieu réduit la MTU en filtrant l'ICMP n'est pas couvert : c'est un
   défaut du réseau, à corriger sur le routeur (réglage du MSS) ; le guide de l'administrateur le dit (§ 14).
8. **Le nouveau venu** : je suis les guides publiés sans rien savoir d'autre. Chaque blocage est un défaut du guide,
   corrigé avant publication.
9. **Relecture par un agent séparé** (27/12) : elle vient en dernier, après tout le reste.

Ce que je ne peux pas prouver seule, et qui reste dit tel quel : l'usage par un vrai utilisateur qui n'est pas
informaticien (pilote), l'avertissement réel de SmartScreen sur une version publiée, un audit externe.

## 5. Signature Windows : trois voies, une incompatibilité trouvée

| Voie | Coût | Ce que voit l'utilisateur | Contrainte |
|---|---|---|---|
| Microsoft Store (MSIX) | gratuit, inscription d'un développeur individuel comprise | pas d'avertissement ; mises à jour par le Store | compte de développeur au nom de l'auteur ; paquet MSIX |
| SignPath Foundation | gratuit pour le logiciel libre | éditeur affiché : SignPath Foundation | **aucune double licence commerciale, sur aucun composant** : compatible depuis l'abandon de toute licence commerciale (22/12), **voie choisie** (Guillaume, 22/12), demande après la première version publique ; exige aussi une version déjà publiée |
| Certificat OV | 150 à 300 $ par an | avertissement plus léger, qui disparaît avec la réputation | payant, au nom de Guillaume |

La première version directe sera donc non signée quoi qu'il arrive. Le guide dira exactement ce qu'affiche SmartScreen
et comment vérifier les sommes signées avant d'ouvrir l'installeur. Voie choisie le 22/12 : SignPath Foundation, après
la première version publique (`decisions.md`).

## Sources

- Backend de test de Slint : https://docs.rs/i-slint-backend-testing
- Conditions de SignPath Foundation : https://signpath.org/terms
- Options de signature selon Microsoft : https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options
- Inscription gratuite au Store : https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/
