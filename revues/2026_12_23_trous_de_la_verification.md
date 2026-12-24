# Ce que la vérification des branches ne compilait pas (23/12/2026)

> Note de Claude, agent d'IA, pour le projet Plisur. Remarque de Guillaume, le 23/12 à 21 h 02 : le logiciel n'est
> peut-être pas compilé en entier (« un léger oubli »), et tout piloter depuis Windows peut cacher des bogues entre
> Windows et WSL. Contrôle fait avant la chaîne 110, qui compile et essaie les branches du soir réunies dans un dépôt
> annexe (git worktree) hors du dépôt.

## Constats

| # | Constat | Effet | Suite |
|---|---|---|---|
| 1 | Le git de WSL ne lit pas le dépôt annexe : créé par le git de Windows, son fichier `.git` pointe vers un chemin Windows (`C:/…`) | la comparaison de `Cargo.lock` à main, dans le script WSL, ne tournait pas ; son erreur était jetée avec la sortie d'erreur | comparaison faite côté Windows, par le script de la chaîne |
| 2 | Le crate de fuzzing (`fuzz/`) est hors de l'espace de travail : `--workspace` ne le compile pas | une branche qui change l'API de plisur_protocole, plisur_sftp, plisur_client ou plisur_admin peut casser les cibles de fuzzing sans qu'aucun essai le voie ; seule la nuit de fuzzing suivante le découvrirait | `cargo check` du crate avec la nightly de `fuzz/fuzz_long.sh` |
| 3 | Rien n'était construit avec le profil livré (`overflow-checks = true`, `panic = "abort"`) | clippy et les essais passent en profil de mise au point seulement | `cargo build --release --workspace --locked`, sous Linux et sous Windows |
| 4 | Les versions minimales de Rust déclarées (`rust-version` : 1.89 pour l'espace, 1.95 pour plisur_interface) n'étaient vérifiées nulle part : ni le poste ni l'intégration continue n'avaient ces chaînes | une API ou une dépendance plus récente passerait sans être vue ; quelqu'un qui compile avec Rust 1.89 tomberait dessus | chaînes 1.89.0 et 1.95.0 installées dans WSL ; `cargo check` des bibliothèques et des programmes (pas des essais) ; tâche d'intégration continue à ajouter, légère, une fois le dépôt public |
| 5 | `cargo vet` n'était pas dans la chaîne ; cargo-deny n'est pas installé dans WSL (`cargo xtask verifier` le saute, l'intégration continue le passe) | une dépendance nouvelle serait vue plus tard | `cargo vet --locked` ajouté ; cargo-deny reste à l'intégration continue |
| 6 | La documentation n'était pas construite | des liens cassés dans la doc de l'API ne seraient pas vus | `cargo doc --workspace --no-deps`, avertissements en erreurs, pour information |

Vérifié sans rien trouver : aucun crate n'a de *features* (`--all-features` ne changerait rien) ; les 15 fichiers
du dépôt annexe en fin de ligne CRLF sont les scripts `.ps1`, comme le veut `.gitattributes`.

## État du poste au même moment (lecture seule)

- Machines Hyper-V du banc de Plisur : toutes éteintes.
- WSL : ni processus bloqué ni zombie, aucun processus tué par manque de mémoire, aucun verrou de cargo tenu ; mémoire
  et disque avec de la marge.
- Docker Desktop : son mode d'économie a arrêté le moteur après une période sans usage (son journal le note) ; depuis,
  `docker` lancé dans la distribution WSL répond « Input/output error » au lieu de réveiller le moteur. Le banc de
  Plisur appelle `docker.exe` côté Windows, ce qui réveille le moteur : à revérifier depuis WSL après le prochain banc.
