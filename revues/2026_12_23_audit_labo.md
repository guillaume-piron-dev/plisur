# Audit du dépôt par le labo cyber, 23/12/2026 (#16)

`audit_repo.py` du labo cyber de Guillaume, lancé sur le dépôt de travail entier (fichiers suivis **et** fichiers locaux
ignorés par git : banc, cibles de compilation, corpus de fuzzing), sans ouvrir de rapport. Outils : gitleaks 8.30.1
(arbre et historique git), semgrep 1.189.0 (règles `p/default`, en conteneur), trivy 0.77.0, grype 0.124.0,
osv-scanner 2.8.0, syft 1.58.0, cargo-audit. Durée : 6 min 26 s. Le rapport brut reste sur le poste, hors du dépôt.

Résumé de l'outil : secrets 28, analyse de code 1, dépendances 9 (aucune critique, une élevée), configuration 7,
inventaire 1 449 composants. Chaque constat, examiné :

| Constat | Où | Verdict |
|---|---|---|
| 28 « secrets » (gitleaks, arbre) | `banc/cles_essai/`, `banc/resultats/` (clés SSH d'essai créées par le banc), `banc/outils/rclone/` (documentation de rclone), `target/` (métadonnées de compilation de crates qui contiennent des clés de test) | **aucun dans le dépôt** : tous ces dossiers sont ignorés par git ; l'historique git est vide de secrets (gitleaks `git` : 0) |
| `dynamic-urllib-use-detected` (semgrep) | `revues/outils/relecture.py`, l'outil de relecture qui interroge LanguageTool | **corrigé** : le serveur doit être `http` ou `https` vers ce poste (`localhost`, `127.0.0.1`, `::1`) ; ni `file:`, ni serveur distant, les documents ne partent nulle part |
| CVE-2026-97044, `golang.org/x/net` 0.62.0 (élevée, grype) | le binaire de rclone 1.76.1 téléchargé pour l'essai de compatibilité du banc (`banc/outils/`, ignoré par git) | **hors de Plisur** (outil d'essai, jamais livré) ; à mettre à jour avec le prochain rclone qui embarque `x/net` 0.64 |
| 8 avis « non maintenu » (osv) | `basic-toml`, `bincode`, `chrono`, `pin-utils`, `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive` | **connus**, aucune faille ; déjà dans `deny.toml` avec leur raison, sauf `bincode` (compilation de l'interface par Slint seulement, `cargo deny` ne le relève pas) ; `chrono` est devenu une dépendance directe le jour même (heure du poste, #13) : voir `decisions.md` |
| `DS-0002` (trivy) : image lancée en root | `conteneur/Dockerfile`, `banc/image/Dockerfile`, `publication/client_graphique.Dockerfile` | **voulu** : sshd démarre en root pour séparer ses privilèges et passer sous l'UID de chaque compte (doc 04, D1 et D5), exception déjà déclarée dans `.trivyignore.yaml` (que le labo ne lit pas) ; les deux autres images servent aux essais et à la compilation, jamais en service |
| `DS-0026` (trivy) : pas de `HEALTHCHECK` | les quatre Dockerfile | **écarté, raison écrite** : l'image en service s'arrête d'elle-même dès qu'OpenSSH s'arrête (`conteneur/demarrage.sh`), ce que voient `docker ps` et une règle de redémarrage ; un contrôle qui ouvrirait une connexion SSH chaque minute, sans s'authentifier, tomberait sous les pénalités d'OpenSSH 10 (`PerSourcePenalties`, « noauth ») et pourrait ralentir de vrais clients quand le relais de ports les fait venir de `127.0.0.1` (Podman sans root) ; la santé du service, elle, est l'affaire de `plisur-admin verifier` (chaque heure) et de la sonde (EXG-27) ; sans objet pour les images d'essai et de compilation |

`cargo deny check` relancé après l'ajout de `chrono` : avis, interdits, licences et sources en ordre (doublons
seulement en avertissement).

## `cargo-vet` (EXG-20), mis en place le même jour

`cargo vet init`, puis les audits publiés de six organisations qui relisent le code des crates qu'elles utilisent
(`cargo vet import` : Mozilla, Google, Bytecode Alliance, ISRG, Zcash, Embark), puis les exemptions réduites à ce
qu'aucun audit ne couvre (`cargo vet regenerate exemptions`). Critère : `safe-to-deploy`. Résultat : **105 crates
auditées, 1 en partie, 585 en exemption** (691 au départ). `cargo vet --locked` passe sans réseau (audits figés dans
`supply-chain/imports.lock`).

Les exemptions sont une dette, pas un audit : elles disent « l'arbre du 23/12, tel quel ». Tout le chemin
cryptographique y est (`age`, `age-core`, `russh`, `russh-sftp`, `aws-lc-rs`, `aws-lc-sys`, `ed25519-dalek`,
`curve25519-dalek`, `ml-dsa`, `ml-kem`, `sha2`, `zeroize`), avec `landlock`, `rustix`, `tokio`, `serde_json` et
Slint. Ce que `cargo-vet` change dès aujourd'hui : une crate ou une version nouvelle n'entre plus sans décision
(audit ou exemption écrite). Reste à faire, par ordre de risque : auditer nous-mêmes le chemin cryptographique et
l'enfermement (`landlock`, `rustix`), version par version, dans `supply-chain/audits.toml`, ou les faire auditer
(#20, audit externe).
