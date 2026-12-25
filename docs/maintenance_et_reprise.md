# Maintenance et reprise du projet

Écrit le 21/12/2026. Ce document dit comment quelqu'un (Guillaume, une autre session de Claude, un contributeur)
reprend Plisur, où vivent les clés, ce qu'il faut entretenir une fois le dépôt public, et ce qui reste imprévisible.

## 1. Reprendre le projet

Claude ne garde rien d'une conversation à l'autre, sauf ce qui est écrit : dans ce dépôt, et dans la mémoire du compte
de Guillaume. **Ce qui n'est pas dans le dépôt est perdu pour la suite.** D'où deux règles : toute décision va dans
`docs/decisions.md`, tout travail restant devient un ticket.

Lire dans cet ordre :

1. `CLAUDE.md` : les règles non négociables et le mode de travail.
2. `docs/decisions.md` : chaque choix, sa raison et ce qui le défait.
3. Les tickets ouverts et les jalons : ce qui reste à faire, phase par phase.
4. Les docs dans l'ordre de leur numéro : la conception.

Vérifier que tout marche avant de toucher à quoi que ce soit :

```sh
cargo test --workspace                 # tous les tests
cargo clippy --workspace -- -D warnings
```

puis le banc (`banc/banc.ps1 construire | demarrer | essayer`, ou le workflow « Banc »).

Phrase de reprise pour une nouvelle session : « Reprends le projet Plisur : lis `CLAUDE.md`, `docs/decisions.md` et
les tickets ouverts, vérifie que les tests et le banc passent, puis propose la suite. »



**Essayer une branche à part (dépôt annexe, `git worktree`)** : un dossier de construction (`CARGO_TARGET_DIR`) par
dépôt annexe, jamais partagé. Cargo juge un programme à jour d'après les dates des fichiers, et `xtask` fige la racine
du dépôt à sa compilation (`env!("CARGO_MANIFEST_DIR")`) : le 23/12, un banc lancé depuis main a ainsi essayé le dépôt
annexe dont le `xtask` venait d'être compilé dans le même dossier (205 vérifications au lieu de 208). Le bilan du banc
donne le nombre attendu : le comparer à celui du dépôt essayé. Un dépôt annexe créé par le git de Windows n'est pas
lisible par le git de WSL (son `.git` pointe vers un chemin `C:/…`) : le faire par le git du système qui s'en sert.

## 2. Les clés : qui les crée, où elles vivent

Règle : une clé privée ne passe jamais par le dépôt, une conversation, un journal ni un serveur qui n'en a pas besoin.
Une session de Claude peut lancer la commande de création sur le poste de Guillaume quand il le demande ; le fichier
reste sur son poste et son contenu n'est jamais affiché.

| Clé | Sert à | Créée par, où | Si elle fuit ou se perd |
|---|---|---|---|
| Signature des versions publiées (paquets, dépôt apt, SBOM) | phase 6 | outil à choisir à la phase 6 ; clé chez Guillaume, jamais dans l'intégration continue en clair | révocation publiée dans le README et `SECURITY.md`, nouvelle clé, versions signées à nouveau |
| Signature Authenticode du client Windows | phase 3 | certificat payant, ou programme gratuit de signature pour logiciels libres à étudier | révocation par l'autorité, nouveau certificat |
| Signature des commits | prouver que les commits viennent de guillaume-piron-dev | existe, sur le poste de Guillaume | retirer la clé des réglages GitHub, en créer une autre |
| Signature des accusés de réception | chaque serveur Plisur, chez chaque client | `plisur-admin` sur le serveur du client (doc 05 : `systemd-creds`, rotation annuelle) ; jamais par nous | rotation, empreinte publiée à nouveau |
| Identités `age1pq` des utilisateurs | déchiffrer leurs fichiers | sur le poste de chaque utilisateur ; jamais par le serveur | kit de récupération (phase 2) |
| Clés d'hôte SSH | identité du serveur | OpenSSH, chez le client | procédure d'OpenSSH |
| Clés d'essai du banc | essais | `banc/essais/generer_cles.sh`, jetables, non versionnées | aucun enjeu |

## 3. Ce qu'il faut entretenir une fois le dépôt public

Un logiciel de sécurité publié crée une attente : quelqu'un le croira entretenu. Les engagements écrits doivent donc
être tenables par Guillaume seul, aidé de sessions de Claude.

| Quoi | Comment | Déjà en place |
|---|---|---|
| Failles des dépendances | `cargo-deny` (avis RustSec) à chaque modification ; trivy sur `Cargo.lock` chaque lundi (workflow « Sécurité ») ; Dependabot chaque semaine ; `cargo vet` : une nouvelle version d'une crate auditée par nous se relit avant d'entrer (pour `ml-kem` et `module-lattice`, relancer aussi `revues/outils/emulation_ml_kem_*.py` contre son code) | oui (`.github/dependabot.yml`, `rust.yml`, `securite.yml`) |
| Failles de la version publiée | `version_publiee.yml`, chaque jour : dépendances de son étiquette et paquets Debian de son image (OpenSSH compris) ; un échec envoie un courriel et veut dire : corriger, refaire les installeurs, publier | oui |
| Failles d'OpenSSH, d'`age`, de `russh`, des logiciels de transfert | skill `veille-failles-transfert` à chaque annonce ; `plisur-admin verifier` contrôle la version minimale d'OpenSSH | oui |
| Signalements de vulnérabilité | `SECURITY.md` ; Guillaume reçoit la notification, une session de Claude prépare l'analyse et le correctif, Guillaume publie | délais visés, sans garantie (3 et 10 jours ouvrés) |
| Lecteurs d'entrées | `fuzz/fuzz_long.sh` relancé après chaque changement d'un lecteur | oui |
| Ce qui est public (docs, site, présentation, vidéo) | avant chaque version : `revues/outils/chiffres.py` (code 1 au moindre chiffre faux), `revues/outils/verifier_commandes.py` (code 1 si une commande citée n'existe plus, ou une de ses options), `revues/outils/relecture.py` (LanguageTool en local), lychee sur les liens ; méthode dans `revues/2026_12_23_relecture_outillee.md` | oui (23/12) |
| Versions | aucune sans intégration continue verte, banc vert et skill `publication` | à la phase 6 |
| Comptes GitHub | double authentification sur les comptes qui poussent ; branche `main` protégée (relecture et intégration continue obligatoires) dès la publication | à vérifier le jour de la publication |
| Si le projet s'arrête | archiver le dépôt et l'écrire en tête du README : un outil de sécurité qui a l'air entretenu sans l'être est un piège | règle écrite ici |

## 4. Le cadre de la publication libre

- **Licence** : AGPL-3.0-or-later, qui exclut toute garantie et limite la responsabilité (articles 15 et 16).
- **Cyber Resilience Act** : un logiciel libre qui n'est pas monétisé par celui qui le publie n'est pas une activité
  commerciale au sens du règlement (Commission européenne, page « CRA - Open source », et lignes directrices du
  17/11/2026, C/2026/6013). Qui intègre Plisur dans un produit ou un service payant en devient fabricant, avec les
  obligations du doc 07.
- **Nom** : Plisur, choisi le 23/12/2026 après recherche d'antériorité (INPI, bases européenne et internationale, OMPI ; `docs/22_choix_du_nom.md`) ; le dépôt de la marque en classes 9 et 42 revient à Guillaume.
- **Cryptologie** : la fourniture d'un moyen de chiffrement en France se déclare à l'ANSSI un mois avant (doc 07 § 3 bis).
  Publié gratuitement sous AGPL le 24/12/2026 : la question écrite à l'ANSSI (doc 21 § 6) part avec le lien du dépôt,
  relue et envoyée par Guillaume ; la déclaration suit sa réponse.
- **Droits** : le projet appartient à Guillaume Piron (Untelec). Il a été écrit avec Claude, et c'est dit dans le
  README.

## 5. Ce qui reste imprévisible, et comment on le verra

| Événement | Ce qui protège | Comment on le voit |
|---|---|---|
| Faille dans OpenSSH | une seule surface exposée, mises à jour de la distribution, version minimale contrôlée | veille, `verifier` |
| Faille dans `age` ou ML-KEM | échange hybride : X25519 protège encore (doc 05) | veille, avis de sécurité |
| Faille dans le code de Plisur | lectures bornées, enfermement (lot 1.3), fuzzing, audit externe (phase 5) | signalement, fuzzing, audit |
| Dérive de configuration chez un client | `plisur-admin verifier` ferme le service | bulletin de `verifier`, sonde externe (phase 4) |
| GitHub change ses règles ou ses prix | le code est aussi en local et se pousse ailleurs | — |
| Guillaume indisponible longtemps | règle d'archivage du § 3 | — |
| Afflux de tickets après la publication | modèles de tickets, étiquettes, jalons | tableau des tickets |

## 6. Revue du cycle de vie, au début de chaque reprise

Chaque question de Guillaume du 21/12 (présentation, financement, vitrine, réseau dégradé) a révélé un manque qu'aucune
liste ne nommait. Avant de reprendre un lot, passer donc ces questions en revue et ouvrir un ticket pour chaque « non » :

1. **Construire** : le lot est-il fini, testé, prouvé dans le banc et en intégration continue ?
2. **Conditions réelles** : réseau dégradé ou coupé, disque plein, charge, horloge fausse, redémarrage en plein travail ?
3. **Installer et mettre à jour** : un serveur neuf s'installe-t-il, un serveur installé passe-t-il à la version suivante ?
4. **Exploiter** : sauvegarde et restauration, alertes, durées de conservation, rotation des clés ?
5. **Utiliser** : le partenaire, le destinataire et l'administrateur savent-ils quoi faire (guides, messages d'erreur,
   accessibilité) ?
6. **Prouver et faire connaître** : vitrine, présentation, chiffres, conformité, ce qui reste à Guillaume ?
7. **Arrêter** : si le projet s'arrête, que trouvent ceux qui l'utilisent ?

