# Relecture par trois agents d'IA séparés, du 23/12/2026

**Ce n'est pas une revue humaine indépendante** : les trois relecteurs sont des agents d'IA (Claude) lancés à part,
sans accès au travail en cours. Aucun humain extérieur n'a encore relu Plisur.

Demandée par Guillaume (23/12, 7 h 20). Trois relecteurs séparés, qui n'avaient pas vu le travail, ont lu l'état
`cbf770c` du dépôt en lecture seule : le code du serveur, le code du client, les textes publics. Leurs rapports sont
ici tels qu'ils les ont rendus (seuls les chemins de leur machine de travail ont été remplacés) :

- [`serveur.md`](serveur.md) : 3 hautes, 3 moyennes, 7 basses ;
- [`client.md`](client.md) : 2 hautes, 4 moyennes, 8 basses ;
- [`textes.md`](textes.md) : 15 « faux » (un lecteur serait trompé), 15 « flous » (il serait bloqué), des mineurs.

Chaque constat est relu dans le code avant d'être corrigé ; un constat qui ne tient pas est noté ici avec la raison.

## Suivi

Table du 23/12/2026. Depuis : serveur M2 corrigé le 24/12 (aucun lien suivi dans les dossiers des comptes,
`docs/decisions.md`). Les autres lignes « à faire » restent ouvertes.

| Constat | État | Preuve |
|---|---|---|
| Serveur H1 — restauration d'une archive retouchée (droits de `/etc`, setuid) | corrigé | `membres_surs` refuse parents, setuid, setgid hors dossiers, sticky, écriture pour tous, clé privée lisible par d'autres ; `--no-overwrite-dir` ; tests unitaires ; banc 201/201 (chaîne 69) |
| Serveur H2 — course entre `verifier` et le facteur | corrigé | `verifier_journal_sous_verrou` (verrou du journal, 120 s ; sinon avertissement sans fermeture) |
| Serveur H3 — dépôt terminé balayé au bout d'une heure | corrigé | verrou partagé tenu par la session jusqu'à la remise, balayage seulement sous verrou exclusif ; tests `depot_tenu_par_la_session_porte_un_verrou`, `depot_tenu_par_une_session_jamais_balaye` ; banc 203/203 (chaîne 70) |
| Serveur M1 — fermeture impossible, sans alerte | corrigé | syslog et alerte avant l'erreur, constat `fermeture_impossible` ; ancien fichier d'essai de `sshd -t` effacé, effacé aussi après un refus ; pas d'arrêt d'OpenSSH (couperait les administrateurs) |
| Serveur B3 — sessions ouvertes d'un compte révoqué | corrigé | `compte revoquer` coupe les sessions du compte (`pkill -u`) |
| Serveur M2 — liens suivis dans les dossiers des comptes | corrigé (24/12) | `docs/decisions.md` |
| Serveur M3 — aucune limite par compte | corrigé (24/12) | un disque plein n'abîme plus le journal ; plafonds, sessions et place réservée : EXG-16, `plisur_stockage::place` |
| Serveur B1, B4 | corrigé (24/12) | `docs/decisions.md` |
| Serveur B2 — boîte de relation créée par la session | corrigé (24/12) | `plisur_stockage` n'en crée plus : dépôt refusé sans boîte ; test `sans_boite_de_relation_le_depot_est_refuse` |
| Serveur B5 — relations lisibles par les sessions | limite dite (24/12) | doc 03 § 4, `docs/decisions.md` |
| Serveur B6 — clé d'une rotation interrompue dans la sauvegarde | corrigé (24/12) | exclue des données ; test `sauvegarder` |
| Serveur B7 — chemins non contrôlés par `verifier` | corrigé (24/12) | clé des accusés, clés publiques, anciennes clés, journal, conservation et dérogation ; test `droits` |
| Client H1 — identifiant d'envoi devenu chemin | corrigé | `identifiant_valide` (32 chiffres hexadécimaux) partout où un identifiant nomme un fichier ; marque crue seulement si elle désigne nos propres noms ; tests `identifiants_hostiles_refuses`, `depot_au_nom_hostile_ignore` |
| Client H2 — fichier reçu entier en mémoire | corrigé | `telecharger_recu` : par blocs de 64 Kio dans un temporaire privé, taille exacte exigée |
| Client M2 — textes venus d'ailleurs affichés tels quels | corrigé | `nom::affichable` (contrôles et caractères trompeurs neutralisés, 300 caractères) dans le compte rendu et le journal de l'agent ; déposant d'un manifeste du serveur validé comme nom de compte |
| Client B3 — un mauvais nom du serveur arrête toute la réception | corrigé (24/12) | fichier fautif sauté et signalé, noms cachés ou réservés par le client refusés, `plisur-agent` n'oublie plus un nom qui commence par un point ; tests `un_fichier_fautif_n_arrete_pas_la_reception`, `un_fichier_bloque_ne_retient_que_lui` |
| Client M1 — ancien envoi rejoué | corrigé (24/12) | envois ouverts notés par identifiant signé, date d'envoi montrée, ancien signalé ; test `ancien_envoi_represente_pas_rouvert` |
| Client M3 — kit en clair sur le poste | corrigé (24/12), à essayer sous Windows | protégé par DPAPI, copie lisible sur demande, effacé une fois la copie vérifiée ; tests `copie_lisible_ailleurs_puis_original_efface`, `kit_copie_verifie_puis_efface_de_l_ecran` |
| Client M4 — dépôt sans signature d'un dossier | corrigé (24/12) | dit « d'origine inconnue », marques d'ouverture hors du dossier lu ; test `depot_sans_signature_d_un_dossier_d_origine_inconnue` |
| Client B1 — noms trompeurs | corrigé (24/12) | nom neutralisé à l'arrivée, avis ; tests `noms_trompeurs_neutralises_a_l_arrivee`, `nom_trompeur_change_a_l_arrivee_et_dit` |
| Client B2 — quarantaine de macOS | écrit (24/12), pas essayé | `com.apple.quarantine` posé avant que le fichier prenne sa place ; test réservé à macOS, aucun Mac |
| Client B4 — une clé sous deux noms | corrigé (24/12) | carte refusée, contact vérifié préféré, alphabets mêlés signalés ; test `une_cle_un_seul_nom` |
| Client B5 — compte du destinataire pas lié au contact | corrigé (24/12) | compte retenu, autre compte refusé à l'agent IA, accusé d'un autre compte dit « AILLEURS » ; tests `compte_retenu_et_autre_compte_refuse_a_l_agent`, `accuse_d_un_autre_compte_ne_prouve_pas_la_remise` |
| Client B6 — noms d'origine dans le journal de l'agent | corrigé (24/12) | repère haché et identifiant d'envoi ; test `journal_sans_nom_de_fichier`. `plisur-mcp` garde le nom des fichiers que l'agent IA veut envoyer |
| Client B7 — ancienne clé du facteur sans limite | corrigé (24/12) | dernier maillon retenu et porté par l'export ; test `ancienne_cle_du_facteur_bornee_a_son_dernier_maillon` |
| Client B8 — écrasement entre le choix du nom et l'écriture | corrigé (24/12) | `dossier::placer` ; test `nom_pris_au_dernier_moment` |
| Textes F1 — « même piraté, rien à livrer » | corrigé | README, accueil, aide (et données structurées), NIS 2, sécurité : la limite du mode A et de root est dite |
| Textes F3, F4 — compatibilité | corrigé | README et accueil : WinSCP 6.5+, OpenSSH 9+, lftp, rclone 1.76, clé Ed25519 ; curl, paramiko, libssh2 nommés |
| Textes F2 — exemple de `conservation.txt` refusé | corrigé | commentaires sur leur propre ligne, règle dite |
| Textes F5, L3 — révocation promise sans commande | corrigé | `coffre-admin compte revoquer \| retablir` ; guide § 6 (révoquer, changer une clé) ; banc `compte_revoque_refuse`, `compte_retabli` |
| Textes L4 — `verifier` avant `ssh installer` coupe les administrateurs | corrigé | code : pas de fermeture tant que la configuration d'OpenSSH n'est pas celle de Coffre ; guide § 8 (`--sans-fermer`) ; conteneur : `ssh installer` d'abord |
| Textes F9 — ce que prouve l'accusé | corrigé | guide du partenaire § 7 |
| Textes F10 — ce que vérifie `ssh installer` | corrigé (texte) | guide § 4 : mot de passe verrouillé seulement, clés Ed25519 à vérifier, `PermitRootLogin no` |
| Textes F11, F12, F13 — clients, exigences, nombre de clients | corrigé | aide et tableau des clients (versions mesurées, macOS non mesuré), 32 exigences, 10 clients |
| Textes F14 — chiffres de `CONTRIBUTING.md` | corrigé | mêmes mesures en français et en anglais |
| Textes F15 — doc 18 périmé | corrigé | bandeau « état du 22/12 », § 5 SignPath à jour, « lecteur gratuit » retiré |
| Textes F6 — EXG-08, vidages mémoire | corrigé | `coffre-sftp` pose `RLIMIT_CORE` à 0 et `PR_SET_DUMPABLE` à 0 avant l'enfermement (test `ni_vidage_ni_lecture_de_la_memoire`) ; EXG-08 et site réécrits ; swap : guide § 1 |
| Textes F7 — EXG-16 | corrigé (texte) | quotas et espace réservé dits « pas encore faits » ; partition à part conseillée |
| Textes F8 — Terrapin | corrigé | AES-256-GCM seul ; docs 04, 05, 06 ; banc 203/203, conteneur 20/20, WinSCP, rclone, OpenSSH de Microsoft : tous déposent (chaîne 71) |
| Textes L1 — pas de guide pour le destinataire | corrigé | `docs/guides/guide_destinataire.md` (installer, identité et kit, clés à remettre, serveur, recevoir, poste perdu, envoyer, accusés, diagnostic) ; cité dans le README ; suivi de bout en bout sur machine neuve : à faire |
| Textes L2 — commandes du destinataire sous Windows | corrigé | forme PowerShell (`Where-Object`, `Set-Content -Encoding ascii`) dans le guide de l'administrateur § 6 et le guide du destinataire § 3 ; en-tête du guide nuancé |
| Textes L5, L6 — conteneur : fichiers à copier, sauvegarde, mise à jour | corrigé (texte) | guide § 3 (`docker cp`), § 10 (dossier monté), § 11 (reconstruire, relancer sur les mêmes volumes, `migrer`) ; vérifié dans le code (`migrer` n'est lancé que par le paquet) ; commandes telles quelles : pas encore essayées |
| Textes L7 — Fedora : `wheel`, SELinux et ports | corrigé (texte), essai à faire | guide § 4 ; `semanage` avec `--port` et la dérogation : à essayer sur la Fedora 44 du banc |
| Textes L8 — configuration d'OpenSSH d'origine | corrigé (texte) | guide § 4 (copie `sshd_config.avant_plisur` avant `ssh installer`) et § 13 |
| Textes L9 — courriel à root | corrigé | guide § 8 : seulement avec `/usr/sbin/sendmail` (vérifié dans `alerte.rs`) ; `/etc/aliases`, `--syslog`, `--json` |
| Textes L10 — scripts du partenaire | corrigé (texte) | guide du partenaire § 6 (Pageant, agent ou clé du script, `option batch abort`, `IdentitiesOnly`) et § 8 ; les commandes essayées dans Windows Sandbox sont laissées telles quelles, les ajouts sont marqués « pas encore essayé » |
| Textes L11 — `--plisur` pour qui envoie | corrigé | guide de l'administrateur § 6 |
| Textes L12 — vérifier sous Windows et macOS | corrigé (texte) | page Télécharger et guide § 2 (`Get-FileHash`, Gpg4win, `shasum`, `apt install curl gnupg`) |
| Textes L13 — administration et port public | corrigé | guide § 4 (pare-feu, console, VPN) et § 11 (mises à jour automatiques) |
| Textes L14 — dossiers et reprise refusés | corrigé | guide du partenaire § 6 et § 8 |
| Textes L15 — poste perdu | corrigé | page Aide : ce que rouvre le kit, à quelle condition, et la suite |
| Textes M1 à M16, M18 à M20 | corrigés | comptes écrits « n vérifications sur n » (guides, doc 18) ; clé des accusés et `secrets.tar` ; métadonnées lisibles et chiffrement de `secrets.tar` (marqué « pas encore essayé ») ; règles des noms de compte et `sshPublicKey` ; README (prérequis, D9, contributions, failles citées, assistant d'IA), README.en (avertissement) ; CONTRIBUTING (fuzzing court sur GitHub, carte du code, `agent_ia`, banc de 84, WiX global) ; site (paquets, JSON-LD, clé sur le poste, refus en conteneur, guide du partenaire au lieu d'une fiche absente, bouton vers le guide de l'administrateur) ; doc 17 (OpenSSH 9.2 et 9.6 mesurés, ancien nom de sntrup761, résultats bruts, note de travail) ; doc 18 (voix présentée, chemin personnel retiré, MSS au guide § 14) ; « régénérer » ; identifiant de la clé des accusés (guide et message du client) ; Landlock partiel et `verifier` en conteneur ; CRA « à notre lecture » ; causes ajoutées au § 14 |
| M8 : workflow de fuzzing | gardé, puis lancé à la main seulement (24/12) | le texte dit ce qu'il fait ; aucun fuzzing automatique sur GitHub |
| M17 : colonne « État » du doc 06 | corrigé | exigences remises dans l'ordre ; « fait » seulement là où un test ou une vérification du banc nommés le prouvent (23 faites, 8 en partie, 1 à faire : EXG-26) |
| M19 : adresse de repli des signalements | tranché par Guillaume (23/12, 11 h 57) | aucune : les signalements passent par GitHub (signalement privé, tickets) ; aucune adresse dans le dépôt public (`SECURITY.md` déjà ainsi) |
