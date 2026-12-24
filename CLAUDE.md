# Projet Plisur — transfert de fichiers sécurisé (règles pour Claude)

Projet de Guillaume Piron (Untelec). Serveur SFTP dont la partie exposée est OpenSSH seul et qui ne stocke jamais un
fichier en clair, plus un client simple pour les petites structures. Lire d'abord `docs/maintenance_et_reprise.md`, puis les docs dans
l'ordre de leur numéro.

## Règles non négociables

1. **Rien de simulé.** Pas de fonction factice, pas de valeur « en dur » qui fait semblant, pas de bouton qui affiche
   « actif » sans rien faire. Une fonction est entièrement faite et testée, ou elle n'existe pas. Vérifier avant
   d'annoncer qu'une chose marche, et montrer la preuve (commande et sortie).
2. **Architecture figée par les décisions D1 à D7** (`docs/04_architecture.md`) : OpenSSH seul exposé, aucun fichier
   en clair ni clé privée d'utilisateur sur le serveur, SFTP uniquement, administration locale, un utilisateur système
   par compte, Rust, format age. Toute entorse est une question pour Guillaume, pas une initiative.
3. **Jamais** : HTTP ou autre écoute réseau dans nos composants, exécution ou interprétation d'un fichier reçu,
   `std::process::Command` avec une donnée venue d'un client, désérialisation générique d'une entrée, clé ou secret
   écrit dans le code, nom de fichier d'origine dans un journal.
4. **Rust** : `#![forbid(unsafe_code)]` dans nos crates (exceptions nommées : `plisur_dpapi`, `plisur_interface` en
   `deny` ; voir `docs/04_architecture.md`, D6) ; pas de `unwrap`, `expect`, indexation non vérifiée ni
   `panic!` sur un chemin qui traite une entrée externe ; lectures bornées ; erreurs typées.
5. **Cryptographie** : uniquement ce qui est décrit dans `docs/05_choix_cryptographiques.md`. Aucune primitive ni
   construction inventée.
6. **Chaque nouvelle fonction** passe par la skill `nouvelle-fonction` (modèle de menaces d'abord) et chaque
   changement par la skill `revue-securite`.
7. **Dépendances** : chacune justifiée dans `docs/dependances.md` ; `cargo deny check` et `cargo audit` propres.

## Règles de travail de Guillaume

- Langue : français pour la documentation et les échanges ; noms de fichiers en `snake_case`, composants et types en
  `PascalCase`. Le code (identifiants, messages) en français, comme la documentation (`CONTRIBUTING.md`).
- Ne jamais exposer de clé, jeton ou mot de passe, même dans un exemple.
- Ne rien envoyer sur le réseau sans son accord (push, publication, signalement, mail). Préparer, puis demander.
- Demander avant toute suppression et toute action irréversible.
- Dire où se trouve chaque fichier créé.

## Où sont les choses

- `docs/maintenance_et_reprise.md` : reprendre le projet, les clés, l'entretien après publication. À lire en premier
  dans une nouvelle session, après ce fichier.

- `docs/` : conception (état de l'art, failles, menaces, architecture, crypto, exigences, conformité, plan, questions,
  dépendances, sources).
- `.claude/skills/` : `revue-securite`, `nouvelle-fonction`, `veille-failles-transfert`, `publication`.
- `revues/` (créé à la première revue) : rapports de revue datés.
