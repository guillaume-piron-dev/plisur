# Revue de sécurité : durées de conservation (ticket #38), 22/12/2026

Skill `revue-securite`. Changement : retrait des fichiers jamais retirés, des maillons anciens du journal et de leurs
accusés sur le serveur ; rangement des accusés sur le poste, sur demande.

## 1. Périmètre

| Fichier | Composant |
|---|---|
| `crates/coffre_facteur/src/journal.rs` | facteur : ancre en tête du journal (`ancre <numéro> <empreinte>`), `lire`, `Lu`, `Journal::retirer_jusqu_a` (réécriture à côté puis renommage) |
| `crates/coffre_facteur/src/conservation.rs` (nouveau) | facteur : réglages `conservation.txt`, passe `appliquer` |
| `crates/coffre_facteur/src/main.rs`, `lib.rs`, `tournee.rs` | facteur : commande `coffre-facteur conservation` ; trois fonctions de la tournée partagées |
| `crates/coffre_admin/src/facteur.rs`, `verifier.rs`, `main.rs` | administration : contrôle 7 avec l'ancre, contrôle 8 bis (réglages, minuterie) |
| `crates/coffre_client/src/accuses.rs`, `main.rs` | client : `coffre accuses ranger <jours>`, `accuses_ranges.txt` |
| `paquet/systemd/coffre-conservation.{service,timer}`, `paquet/debian/{postinst,prerm}`, `paquet/rpm/coffre.spec` | paquets : unité durcie, minuterie quotidienne activée à l'installation, arrêtée au retrait |
| `banc/essais/essai_conservation.sh` (nouveau), `essai_client_coffre.sh`, `essai_paquet.sh`, `xtask` | essais |

## 2. Surface d'attaque

- **Aucun** protocole, port, appel réseau, commande externe, interpréteur, ni désérialisation générique. L'unité de la
  conservation est celle de la tournée sans la clé : `PrivateNetwork=yes`, `ProtectSystem=strict`, écriture seulement
  dans les boîtes et le journal, sous l'UID `coffre-facteur`, jamais root (refusé par le programme).
- **Nouveaux lecteurs** : `conservation.txt` (écrit par root, borné à 64 Kio, lien refusé, au moindre doute refusé :
  rien n'est effacé) ; la ligne d'ancre du journal (écrit par le facteur seul) ; `accuses_ranges.txt` sur le poste
  (dossier de l'utilisateur, borné à 4 Mio, ligne qui n'est pas un nom de fichier sautée).
- **Nouvelles suppressions** : seulement des fichiers ordinaires aux noms de Coffre (`<32 hex>.age`, `.manifeste.age`,
  `.transport`, `.accuse`) dans les boîtes ; un lien de ce nom est effacé lui-même, jamais suivi (test
  `un_lien_est_efface_jamais_suivi`) ; un dossier arrête l'effacement de ce dépôt.
- Menace ajoutée : **M-21** (doc 03) ; exigence : **EXG-32** (doc 06).

## 3. Règles du projet

- `#![forbid(unsafe_code)]` inchangé ; aucun `unwrap`, `expect`, indexation ni `panic!` hors des tests ; arithmétique
  saturée ou vérifiée (lints de l'espace de travail, clippy `-D warnings`).
- Journal réécrit en `.nouveau` (`O_NOFOLLOW`, `create_new`, 0640), synchronisé, renommé, dossier synchronisé : une
  coupure laisse l'ancien ou le nouveau. Le nouveau texte est relu et vérifié avant d'être écrit, et doit garder la
  même tête.
- Ordre sûr : accusés d'abord, journal ensuite (une coupure laisse des maillons sans accusé, jamais l'inverse) ; sur le
  poste, noms rangés d'abord, `depots.txt` ensuite, accusés enfin (un envoi ne revient jamais « en attente »).
- Aucun nom de fichier d'origine dans les sorties : identifiants de dépôt et noms de comptes seulement (EXG-15).

## 4. Outils

| Commande | Résultat |
|---|---|
| `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (Linux, WSL) | OK |
| `cargo test --workspace` (Linux) | 238 réussis, 0 échec |
| `cargo xtask verifier --sans-banc` (Windows 11 : formatage, clippy, tests, `cargo deny`) | 125 tests ; advisories, bans, licenses, sources : ok |
| `cargo xtask banc` | 164/164, dont `essai_conservation` 10/10 et `accuses_ranges_pas_retelecharges` |
| `cargo xtask paquets` | 48/48 : unités valides (`systemd-analyze verify`), exposition de la tournée et de la conservation ≤ 2,0 |
| Dépendances | aucune ajoutée (`Cargo.lock` inchangé) |
| Labo de Guillaume (`audit_repo.py`) | non relancé ; gitleaks et semgrep tournent dans le workflow « Sécurité » à la poussée |

## 5. Constats

| Gravité | Constat | Suite |
|---|---|---|
| Bloquant, corrigé avant la fusion | Première version : un accusé citant un maillon retiré était compté à part, sans faute. Une ancre écrite par un faussaire aurait alors effacé le début du journal sans que rien ne le trahisse. | Faute désormais (la conservation retire chaque accusé avec son maillon) ; test `debut_retire_par_la_conservation_avec_ses_accuses` |
| À corriger, corrigé avant la fusion | `coffre accuses ranger 0` ne rangeait rien si la remise datait de la même seconde (comparaison stricte) ; trouvé par le banc. | `<=` : « depuis au moins N jours » |
| À faire (26/12, 15 h 43) | Les nouveaux lecteurs (`journal::lire` avec ancre, `Reglages::depuis_texte`, `accuses_ranges.txt`) n'ont pas encore de cible de fuzzing. Entrées locales et de confiance (facteur, root, l'utilisateur lui-même) : non bloquant. | Ligne « fuzzing des nouveaux lecteurs » de la feuille de route ; ticket #9 |
| Remarque | Les durées par défaut s'appliquent dès l'installation, mise à jour comprise : un fichier jamais retiré depuis 30 jours est effacé. Aucun serveur n'est encore installé chez un client. | Dit dans les notes de version et le guide de l'administrateur (#36) |
| Remarque | L'écran Accusés du client graphique n'a pas encore de bouton pour ranger les accusés. | Ticket #13 |

## 6. Exigences

- **EXG-17** (journal chaîné) : toujours vérifiée ; l'ancre ne se retouche pas sans casser la chaîne (tests
  `ancre_retouchee_ou_mal_placee_refusee`, banc `ancre_retouchee_vue`).
- **EXG-32** (nouvelle) : vérifiée (tests `conservation::*`, `essais_ancre::*`, banc `essai_conservation`).
- **EXG-15** : sorties sans nom de fichier d'origine (lu dans le banc).

**Verdict : fusionnable.**
