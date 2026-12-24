# 03 — Modèle de menaces

Méthode : on liste ce qu'on protège, qui attaque, par où, puis chaque menace reçoit une parade et un test.
Les menaces `M-xx` renvoient aux exigences `EXG-xx` du doc 06.

## 1. Ce qu'on protège (par ordre d'importance)

1. **Le contenu des fichiers** (bilans, contrats, dossiers médicaux, pièces d'identité).
2. **Les métadonnées** : noms de fichiers, qui envoie à qui, quand, tailles. Un nom comme `licenciement_dupont.pdf`
   est déjà une fuite.
3. **L'intégrité et l'origine** : le fichier reçu est bien celui envoyé, par la personne annoncée.
4. **La disponibilité** du service (un dépôt bloqué la veille d'une échéance fiscale est un vrai préjudice).
5. **La preuve** : qui a déposé quoi et quand (accusés de réception, journal).

## 2. Les attaquants

| Code | Attaquant | Capacités supposées |
|---|---|---|
| A1 | Anonyme sur Internet (rançongiciel, scan de masse) | connaît les CVE publiques, automatise, aucun compte |
| A2 | Utilisateur authentifié malveillant, ou compte d'un client volé | une clé SSH valide sur **un** compte |
| A3 | Attaquant qui contrôle le serveur (root) | suite à une faille du système, d'OpenSSH ou d'un hébergeur |
| A4 | Administrateur du serveur, de bonne foi mais curieux ou contraint | accès complet au serveur et à ses sauvegardes |
| A5 | Réseau : interception, ou enregistrement pour un déchiffrement futur (quantique) | voit et modifie le trafic |
| A6 | Chaîne d'approvisionnement : dépendance piégée, compte GitHub ou machine de build compromis | modifie le logiciel livré |
| A7 | Ingénierie sociale : faux destinataire, fausse clé, faux message « renvoyez-moi le fichier » | joue sur l'utilisateur, pas sur le code |
| A8 | Vol ou perte du poste d'un utilisateur | accès physique au disque |

## 3. Menaces et parades

| Code | Menace | Attaquant | Parade principale | Exigences |
|---|---|---|---|---|
| M-01 | Exécution de code avant authentification sur le service exposé | A1 | seul OpenSSH est exposé ; notre code ne s'exécute qu'après authentification | EXG-01, EXG-02 |
| M-02 | Contournement de l'authentification | A1 | authentification par clé uniquement (Ed25519, clés FIDO2 en option), aucune méthode alternative, pas de compte anonyme | EXG-03 |
| M-03 | Accès d'un compte aux fichiers d'un autre (traversée de chemin, lien symbolique, course) | A2 | un utilisateur système par compte, Landlock limité à son espace, accès par descripteurs de répertoire, liens symboliques refusés | EXG-05, EXG-06 |
| M-04 | Exécution d'un fichier déposé (autorun, script, archive) | A1, A2 | le serveur ne stocke que du chiffré opaque, sous un nom aléatoire ; aucune extraction ni prévisualisation | EXG-07 |
| M-05 | Vol des fichiers après compromission du serveur | A3, A4 | chiffrement à la réception vers les clés publiques du destinataire ; aucune clé privée sur le serveur | EXG-08, EXG-09 |
| M-06 | Lecture du clair pendant le dépôt (mode compatible) | A3 actif au moment du dépôt | limite assumée du mode « dépôt aveugle » : le clair transite en mémoire le temps du chiffrement. Pour l'éliminer : mode « plisur » (chiffrement chez l'expéditeur) | EXG-10 |
| M-07 | Substitution de la clé publique d'un destinataire par le serveur (homme du milieu) | A3, A4 | empreintes vérifiées hors bande (code court lu au téléphone), alerte si une clé change, annuaire signé par une clé d'organisation gardée hors ligne | EXG-11 |
| M-08 | Fichier falsifié ou expéditeur usurpé | A2, A3, A7 | mode plisur : manifeste signé par l'expéditeur, vérifié par le client du destinataire ; mode dépôt : accusé signé par le serveur (preuve plus faible, indiquée comme telle) | EXG-12 |
| M-09 | Déchiffrement futur du trafic enregistré | A5 | échange de clés hybride post-quantique obligatoire par défaut ; fichiers chiffrés avec des clés `age1pq` | EXG-13, EXG-14 |
| M-10 | Fuite par les métadonnées | A3, A4 | noms de fichiers chiffrés dans le manifeste (mode plisur), noms aléatoires sur disque, journaux sans noms de fichiers en clair | EXG-15 |
| M-11 | Déni de service (connexions, gros fichiers, disque plein) | A1, A2 | `PerSourcePenalties`, `MaxStartups`, taille maximale par dépôt, plafond et nombre de sessions par compte, place gardée libre sur la partition, arrêt propre. Reste : une session `plisur-sftp` détournée écrit dans l'espace de son compte sans ces contrôles (une partition à part protège le système) | EXG-16 |
| M-12 | Logiciel piégé à la livraison | A6 | dépendances contrôlées (`cargo-deny`, `cargo-vet`), versions figées, construction reproductible, versions signées, SBOM | EXG-20 à EXG-23 |
| M-13 | Modification ou effacement des traces | A3 | journal chaîné par hachage, copie vers une machine distincte (syslog), accusés détenus par les clients | EXG-17 |
| M-14 | Perte de la clé privée par une petite structure (fichiers illisibles à jamais) | — (accident) | kit de récupération imprimé obligatoire à la création du compte, test de récupération guidé | EXG-18 |
| M-15 | Fichier malveillant légitimement chiffré (virus dans une pièce jointe) | A7 | le serveur ne peut pas analyser du chiffré : le client marque les fichiers déchiffrés comme venant d'Internet (Mark-of-the-Web) pour qu'Office et Windows les ouvrent en mode protégé et que l'antivirus les analyse | EXG-19 |
| M-16 | Vol du poste d'un utilisateur | A8 | clé privée protégée (Windows : DPAPI lié au compte, TPM si disponible, ou clé matérielle) ; dossiers déchiffrés à durée de vie limitée | EXG-18 |
| M-17 | Compromission d'OpenSSH lui-même (type regreSSHion) | A1 | mises à jour automatiques de sécurité ; même root, l'attaquant ne trouve que du chiffré (M-05) ; supervision | EXG-02, EXG-08 |
| M-19 | Vol de la sauvegarde d'un serveur | A3, A4 | les données sauvegardées ne contiennent que du chiffré pour les destinataires, des parties publiques et le journal ; les secrets (clé privée des accusés, clés privées d'hôte SSH) sont dans une archive à part, à garder chiffrée sur un autre support : sans elle, impossible de se faire passer pour le serveur ou de signer un accusé | EXG-31 |
| M-20 | Restauration piégée : une archive retouchée qui écrit hors de Plisur (lien symbolique, `..`, chemin absolu) ou écrase un serveur en service | A3 | empreintes vérifiées d'abord ; seuls des fichiers et des dossiers, sous les chemins de Plisur ; restauration seulement sur un serveur neuf ; rien n'est touché si une vérification échoue | EXG-31 |
| M-21 | Effacement par la conservation : un faussaire écrit une ancre pour effacer le début du journal ; une passe efface un fichier encore attendu ou un accusé encore utile, suit un lien, ou tourne avec des réglages mal écrits | A3, A4 | une ancre ne se retouche pas sans casser la chaîne ; un accusé qui cite un maillon retiré est une faute (`verifier`, contrôle 7) : la conservation retire chaque accusé avec son maillon, jamais avant ; le retrait s'arrête au premier maillon dont le fichier attend encore ; seuls des fichiers ordinaires aux noms de Plisur, jamais un lien suivi ; sous l'UID du facteur, sans réseau, sous le verrou du journal ; réglages lus au moindre doute refusés, rien effacé alors ; `journal exporter` vers un SIEM pour une copie hors du serveur | EXG-32 |
| M-18 | Restes de dépôts interrompus qui remplissent le disque : un `plisur-sftp` tué net (coupure brutale, arrêt du serveur, déposant qui recommence exprès) laisse un `.age.partiel` qu'il n'a pas pu effacer | A2, accident | le facteur efface ces restes après une heure sans écriture, sans jamais suivre un lien ni toucher un autre nom ; quotas et taille maximale par dépôt (M-11) | EXG-30 |

## 4. Ce que le produit ne promet pas

Écrit noir sur blanc pour ne jamais le laisser croire :

- Un poste client déjà infecté peut lire les fichiers avant chiffrement ou après déchiffrement.
- En mode « dépôt aveugle », un attaquant qui contrôle le serveur **pendant** un dépôt peut lire ce dépôt-là
  (pas les précédents). Seul le mode « plisur » protège aussi ce cas.
- Les métadonnées de base restent visibles du serveur : quel compte se connecte, quand, quel volume.
- Les relations (qui peut écrire à qui) et la liste des comptes sont lisibles par tout utilisateur local du serveur et
  par le processus de chaque session : un compte ne les voit pas par SFTP, mais une session `plisur-sftp` détournée
  les lirait. Le contenu des fichiers n'est pas concerné. Raison dans `docs/decisions.md` (24/12/2026).
- Un `sftp` d'OpenSSH interrompu par Ctrl-C referme son fichier comme un envoi complet : le morceau est remis si le
  déposant ne l'efface pas avant de quitter (doc 17).
- La disponibilité ne peut pas être garantie face à une attaque réseau massive ; on la rend coûteuse, pas impossible.
- Une session `plisur-sftp` détournée garde, dans le seul espace de son compte, le droit d'effacer des fichiers et de
  changer leurs droits : elle peut effacer ses propres accusés ou retirer le bit setgid d'une boîte (Landlock ne règle
  pas `chmod`). `verifier` voit une boîte mal réglée ; le journal chaîné du serveur reste la référence des remises.
- Une sauvegarde n'est protégée contre la retouche que si elle est chiffrée (`gpg --symmetric`) : `empreintes.txt`,
  rangé à côté, ne détecte qu'une archive abîmée (guide de l'administrateur, § 10).

## 5. Revue

Ce modèle se met à jour à chaque nouvelle fonction (skill `nouvelle-fonction`) et à chaque faille publique dans le
domaine (skill `veille-failles-transfert`).
