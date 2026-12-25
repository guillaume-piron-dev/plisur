# 21 — Dossier pour l'ANSSI et les organismes publics

23/12/2026. Question de Guillaume (7 h 49) : « si l'ANSSI m'aidait à finir mon projet, que trouverait-on dans un
dossier de présentation pour un organisme d'État ? ». Sa décision (8 h 50) : **contact tôt, déclaration à la fin**.
Ce document est le dossier que Claude prépare dès maintenant ; **Guillaume l'envoie quand il veut, sous son nom**. La
déclaration de fourniture vient une fois Plisur fini, testé et corrigé par des humains (`decisions.md`).

Rien ici n'est une promesse de l'ANSSI : c'est ce qu'elle demande d'ordinaire, et ce que Plisur peut déjà fournir.

## 1. Ce que l'ANSSI propose, et ce qui concerne Plisur

| Dispositif | Ce que c'est | Pour Plisur |
|---|---|---|
| **Déclaration d'un moyen de cryptologie** | la fourniture en France d'un moyen qui assure la confidentialité se déclare, sauf exception ; l'utilisation est libre. Démarche en ligne « Déclaration relative à un moyen de cryptologie » (demarche.numerique.gouv.fr), ou par courriel au bureau des contrôles réglementaires (`controle@ssi.gouv.fr`). L'ANSSI peut demander, dans les deux mois, les caractéristiques techniques et le code source (décret 2007-663) | à faire par Guillaume, à la fin ; le code est déjà public à ce moment-là, ce qui simplifie la demande de code source |
| **Classement « grand public »** | un moyen qui remplit les trois conditions du point 3 de l'annexe II du décret 2007-663, validé par l'ANSSI | à demander avec la déclaration : Debian l'a obtenu pour sa distribution |
| **CSPN** (certification de sécurité de premier niveau) | évaluation en boîte noire, en temps contraint, par un laboratoire agréé (CESTI), d'après une **cible de sécurité** écrite par l'éditeur ; certificat de trois ans au plus, pour une version donnée ; reconnu en Allemagne (accord CSPN-BSZ) | la pièce qui ouvre les administrations ; des cibles CSPN de logiciels de transfert de fichiers sont publiées (TransfertPro en 2025, « MFT online » en 2026) : un modèle existe |
| **CSPN commandée par l'ANSSI** | l'ANSSI a elle-même commandé la CSPN de KeePassXC, un logiciel libre (rapport CSPN-2025-16) | le précédent qui rend possible le scénario de Guillaume : un logiciel libre utile à l'État, évalué sans que son auteur paie l'évaluation |
| **SILL** (socle interministériel de logiciels libres) | la liste des logiciels libres recommandés aux administrations, tenue par des agents publics référents, publiée par la DINUM (code.gouv.fr/sill) | il faut un agent public qui se porte référent : à chercher parmi les premiers utilisateurs publics |

Sources : documents applicables à la CSPN (cyber.gouv.fr), cible « MFT online » (messervices.cyber.gouv.fr/visas,
ANSSI-CSPN-2026-02), rapport KeePassXC (ANSSI-CSPN-2025-16), pages « Contrôle relatif à un moyen de cryptologie » et
« les formulaires » (cyber.gouv.fr), démarche en ligne (demarche.numerique.gouv.fr), SILL (data.gouv.fr), lus le
23/12/2026.

## 2. Cible de sécurité, au format CSPN (première version)

Structure de la note d'application de l'ANSSI sur le contenu d'une cible de sécurité ; le contenu vient des docs 03
(menaces), 04 (architecture), 05 (cryptographie) et 06 (exigences). À relire avec un CESTI avant tout dépôt.

### 2.1 Identification

| Rubrique | Valeur |
|---|---|
| Produit | Plisur, serveur de transfert de fichiers SFTP qui chiffre chaque fichier à son arrivée pour son destinataire |
| Version évaluée | la première version publiée (à fixer) : `plisur-sftp`, `plisur-facteur`, `plisur-admin` et le client `plisur` |
| Catégorie | stockage sécurisé, et communication sécurisée |
| Licence | GNU AGPL-3.0 ou plus récente ; code public |
| Éditeur | Guillaume Piron (Untelec) |

### 2.2 Description

- **Ce qu'il fait.** Des partenaires déposent des fichiers par SFTP (OpenSSH 10, échange de clés post-quantique
  hybride). Chaque fichier est chiffré pendant qu'il arrive, au format age, pour les clés publiques post-quantiques
  (ML-KEM-768 + X25519) de son destinataire, qui seul le déchiffre, sur son poste. Un facteur séparé remet le dépôt,
  écrit un journal chaîné et signe un accusé (Ed25519 + ML-DSA-65). Le client `plisur` peut aussi chiffrer et signer sur
  le poste de l'expéditeur (mode B).
- **Architecture** (doc 04). Seul OpenSSH est exposé ; `plisur-sftp` est le shell de connexion des comptes, enfermé par
  Landlock et seccomp, sans réseau ; le facteur tourne sous son propre UID, sans réseau ; `plisur-admin` écrit toute
  la configuration d'OpenSSH et la contrôle chaque heure (`verifier`), avec fermeture du service en cas d'écart.
- **Utilisateurs.** L'administrateur du serveur (root, par `plisur-admin`) ; les comptes déposants (une clé SSH Ed25519
  chacun) ; les destinataires (une identité née sur leur poste, un kit de récupération imprimé).
- **Environnement.** Linux à Landlock (noyau 5.13 et plus), OpenSSH 10 ; paquets Debian 13, Ubuntu 26.04, Fedora 43 ;
  image de conteneur ; client Windows, Linux, macOS.

### 2.3 Biens sensibles

1. Le contenu des fichiers déposés (confidentialité, intégrité).
2. Les métadonnées : noms de fichiers d'origine, qui écrit à qui.
3. Les clés privées : celles des destinataires (sur leurs postes), la clé des accusés et les clés d'hôte (sur le
   serveur).
4. Le journal et les accusés (intégrité, preuve).
5. La configuration de sécurité d'OpenSSH et des comptes (intégrité).

### 2.4 Hypothèses

- L'administrateur est de confiance au moment de l'installation et suit le guide (§ 1 : console disponible, partition
  à part pour `/srv/plisur`, swap chiffrée ou absente, vidages mémoire désactivés au niveau du système).
- Le système et OpenSSH reçoivent leurs mises à jour de sécurité.
- Les postes des destinataires ne sont pas compromis ; l'empreinte du serveur et les cartes de contact sont vérifiées
  hors bande.
- Le kit de récupération est imprimé et rangé hors du poste.

### 2.5 Menaces (doc 03)

| Menace | Agent |
|---|---|
| Exécution de code avant authentification sur le service exposé (M-01) | attaquant anonyme sur Internet |
| Contournement de l'authentification (M-02) | attaquant anonyme |
| Accès d'un compte aux fichiers d'un autre (M-03) | utilisateur authentifié malveillant |
| Vol des fichiers stockés après compromission du serveur (M-05, M-19) | attaquant root, administrateur curieux |
| Déchiffrement futur du trafic enregistré (M-09) | attaquant réseau, ordinateur quantique |
| Fichier falsifié ou expéditeur usurpé (M-08) | utilisateur malveillant, serveur compromis |
| Modification ou effacement des traces (M-13, M-21) | attaquant root |
| Déni de service par connexions, gros fichiers, disque plein (M-11, M-18) | anonyme, utilisateur authentifié |
| Restauration piégée (M-20) | attaquant root |

Hors cible, et dit comme tel (doc 03 § 4) : un poste client déjà compromis ; la lecture des dépôts simples (mode A) qui
arrivent pendant qu'un attaquant tient déjà le serveur ; les métadonnées de base (qui se connecte, quand, quel volume).

### 2.6 Fonctions de sécurité

| Fonction | Ce qu'elle garantit | Preuve aujourd'hui |
|---|---|---|
| F1 Surface d'attaque minimale | seul OpenSSH ≥ 10 est exposé ; code de Plisur seulement après authentification | banc : shell et commandes refusés |
| F2 Authentification forte | clés Ed25519 ou FIDO2 seulement ; certificats SSH de courte durée en option ; aucun mot de passe | banc d'administration et d'autorité |
| F3 Cloisonnement | un utilisateur système par compte ; Landlock (fichiers, TCP) et seccomp (liste de refus, garde d'architecture) ; aucun vidage mémoire (`RLIMIT_CORE`, `PR_SET_DUMPABLE`) | banc d'attaque (une vérification par faille étudiée), essai sans Landlock |
| F4 Chiffrement à la réception | chaque fichier chiffré au fil de l'eau pour les clés post-quantiques du destinataire ; aucune clé privée de destinataire sur le serveur | banc : témoin cherché sur tout le disque, jamais trouvé |
| F5 Transport post-quantique | échanges de clés hybrides seulement ; AES-256-GCM seul (Terrapin écarté) | banc : `mlkem768x25519-sha256` négocié ; échange classique refusé hors dérogation |
| F6 Preuve | journal chaîné par hachage ; accusés signés Ed25519 + ML-DSA-65 ; export SIEM | `journal verifier` ; banc du facteur |
| F7 Autocontrôle | `verifier` relit la configuration effective d'OpenSSH, les comptes, les droits, l'enfermement, chaque heure ; ferme le service en cas d'écart critique, alerte | banc : fermeture, réouverture, alerte à root |
| F8 Révocation | `compte revoquer` : refusé dès la connexion suivante, sessions ouvertes coupées | banc : `compte_revoque_refuse` |
| F9 Intégrité côté destinataire | manifeste signé par l'expéditeur (mode B), noms de fichiers neutralisés, Mark-of-the-Web | tests du client ; essais Windows Sandbox |

### 2.7 Périmètre d'évaluation proposé

Dans le périmètre : `plisur-sftp`, `plisur-facteur`, `plisur-admin` et leur configuration d'OpenSSH, sur Debian 13.
Hors périmètre : OpenSSH lui-même, le noyau, le client graphique (évaluable plus tard), l'image de conteneur.

## 3. Le kit d'homologation, pour le RSSI d'une administration

| Pièce | Existe | Où |
|---|---|---|
| Architecture | oui | doc 04 |
| Analyse de risques | partielle : modèle de menaces | doc 03 ; une analyse EBIOS RM **reste à écrire** |
| Exigences et leur vérification | oui, 32 | doc 06 |
| Conformité NIS 2, CRA, RGPD | oui | doc 07 ; page NIS 2 du site |
| Procédures d'exploitation | oui | guide de l'administrateur |
| Journalisation et supervision | oui | `verifier --json`, export SIEM, syslog |
| Gestion des failles | oui : délais, signalement privé | `SECURITY.md`, doc 20 |
| Liste des composants (SBOM) | oui, SPDX | intégration continue |
| Plan d'assurance sécurité (PAS) | **non** | à écrire si un organisme le demande |
| Accessibilité (RGAA) | **contrôlée par nous, sans audit extérieur** : site sans écart relevé ; client utilisable au clavier et avec NVDA, un écart connu | `site/lisez_moi.md` ; doc 18 § 4, point 5 ; aucune déclaration de conformité faite |
| Continuité | **non** : un seul auteur | voir § 5 |

## 4. Cryptographie, pour la déclaration

| Usage | Mécanisme | Bibliothèque |
|---|---|---|
| Échange de clés SSH | `mlkem768x25519-sha256`, `sntrup761x25519-sha512` | OpenSSH 10 (serveur), `russh` (client Plisur) |
| Chiffrement SSH | AES-256-GCM | idem |
| Clé d'hôte, authentification | Ed25519 (et FIDO2 `sk-ssh-ed25519`) | idem |
| Chiffrement des fichiers | age, destinataires `age1pq` : ML-KEM-768 + X25519 ; ChaCha20-Poly1305 pour le contenu | `age` 0.13 |
| Signatures (accusés, manifestes, identités) | Ed25519 + ML-DSA-65, les deux exigées | `ed25519-dalek`, `aws-lc-rs` |
| Empreintes, journal | SHA-256 | `sha2` |
| Secrets du client sous Windows | DPAPI (portée de l'utilisateur) | système |

## 5. Les questions qu'un organisme public posera d'abord

1. **Qui maintient Plisur si son auteur s'arrête ?** Réponse visée : des contributeurs, par la publication du code
   (décision du 23/12) ; un organisme utilisateur peut aussi financer le maintien.
2. **Qui l'a évalué ?** Aujourd'hui : relecture par des agents d'IA séparés (23/12, pas une revue humaine), banc d'attaque, fuzzing.
   Pas d'audit humain externe : à chercher (NLnet, OSTIF, CSPN).
3. **Que paie-t-on ?** Rien pour le logiciel (AGPL). Un organisme qui le déploie paie, s'il le veut, du service :
   installation, maintien en condition de sécurité, support.

## 6. Question écrite à l'ANSSI (brouillon, que Guillaume envoie s'il le veut)

> Objet : Plisur, logiciel libre de transfert de fichiers chiffré, post-quantique : déclaration et évaluation
>
> Madame, Monsieur,
>
> Je développe Plisur, un serveur de transfert de fichiers SFTP sous licence libre AGPL-3.0, qui chiffre chaque fichier
> à son arrivée pour les clés post-quantiques (ML-KEM-768 + X25519) de son seul destinataire ; le code est public sur
> GitHub [lien], encore en développement, avant tout audit externe.
>
> 1. La publication du code source, gratuite et en développement, avant toute version téléchargeable, constitue-t-elle
>    une fourniture au sens de l'article 30 de la loi n° 2004-575, ou la déclaration est-elle attendue à la première
>    version publiée ?
> 2. Un logiciel libre de ce type peut-il, comme KeePassXC, faire l'objet d'une évaluation CSPN commandée par l'ANSSI ?
>    Une première cible de sécurité est jointe.
>
> Je reste à votre disposition pour tout complément, y compris le code source et sa documentation de conception.
>
> Guillaume Piron, Untelec

À joindre : le § 2 de ce document, et le lien du dépôt une fois public. Adresse : celle de la page « Contrôle relatif
à un moyen de cryptologie » pour la question 1 (`controle@ssi.gouv.fr`) ; `certification@ssi.gouv.fr` pour la question
2 (page des certifications de l'ANSSI). À vérifier sur les pages de l'ANSSI au moment d'envoyer.
