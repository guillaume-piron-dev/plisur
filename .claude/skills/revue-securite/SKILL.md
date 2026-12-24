---
name: revue-securite
description: Revue de sécurité d'un changement du projet Plisur (transfert de fichiers sécurisé) avant de le considérer comme fini. Utiliser après toute modification de code, de configuration d'OpenSSH ou de dépendances, ou quand Guillaume demande « revue », « audit » ou « c'est sûr ? ».
---

# Revue de sécurité d'un changement

But : aucun changement ne passe sans avoir été confronté aux exigences `docs/06_exigences_de_securite.md` et aux
leçons de `docs/02_failles_des_logiciels_de_transfert.md`. Rendre un rapport écrit, pas une impression.

## Étapes

1. **Périmètre.** `git diff --stat` puis `git diff` sur la branche. Lister les fichiers touchés et, pour chacun, le
   composant (`plisur-sftp`, `plisur-facteur`, `plisur-admin`, client, configuration).
2. **Surface d'attaque.** Le changement ajoute-t-il : un protocole, un port, un appel réseau, une commande externe,
   un interpréteur, une désérialisation générique, un chemin de fichier construit à partir d'une entrée, une écriture
   en clair sur disque, un nouveau type d'entrée analysée ? Si oui, il faut une ligne dans le modèle de menaces
   (`docs/03_modele_de_menaces.md`) et une exigence, sinon le changement est refusé.
3. **Règles du projet** (`CLAUDE.md`). Vérifier une par une, en particulier : pas d'`unsafe`, pas de `unwrap`/`expect`
   sur une entrée externe, lecture bornée, chemins par descripteurs (`cap-std` / `openat2`), aucun secret ni nom de
   fichier d'origine dans les journaux, aucun fichier en clair sur le serveur.
4. **Outils** (depuis la racine du dépôt, une seule compilation à la fois) :
   ```
   cargo clippy --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::indexing_slicing -D clippy::panic
   cargo test --all
   cargo deny check
   cargo audit
   ```
   Puis l'outil d'audit local de l'auteur, s'il est là :
   (gitleaks, semgrep, trivy, grype, osv-scanner, syft, cargo-audit). Lire le rapport, trier chaque alerte.
5. **Lecteurs d'entrées.** Si un lecteur (paquet SFTP, enveloppe, en-tête age, configuration) a changé : lancer sa
   cible de fuzzing au moins 10 minutes (`cargo fuzz run <cible> -- -max_total_time=600`) et ajouter au corpus tout cas
   intéressant.
6. **Exigences.** Pour chaque `EXG-xx` touchée, dire comment elle est vérifiée après le changement (test existant,
   nouveau test, ou « non vérifiée » = bloquant).
7. **Rapport** dans `revues/AAAA_MM_JJ_<sujet>.md` : périmètre, constats classés (bloquant / à corriger / remarque),
   preuves (commandes et sorties), exigences vérifiées. Dire clairement si le changement peut être fusionné.

## Ne pas faire

- Annoncer « c'est sûr » sans les sorties des outils.
- Corriger en silence un constat trouvé pendant la revue : le noter, puis le corriger dans un changement distinct.
