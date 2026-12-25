# Contribuer à Plisur / Contributing to Plisur

*English below.*

## Français

Plisur est un logiciel libre sous AGPL-3.0-or-later, sans version commerciale. Les contributions sont
ouvertes. Une faille de sécurité ne se signale jamais dans un ticket public : voir [SECURITY.md](SECURITY.md).

### Ce que nous traitons, et comment

Plisur est un projet bénévole, tenu par une petite entreprise. Tout se passe par écrit : rien ne se demande ni ne
se décide au téléphone.

| Votre demande | Notre réponse |
|---|---|
| Une faille de sécurité | traitée gratuitement, toujours, par la voie privée de [SECURITY.md](SECURITY.md) |
| Un défaut qui touche tout le monde | un ticket ; corrigé dès que possible, sans délai promis |
| Une correction ou une fonction proposée | relue si elle sert à tous les utilisateurs ; sinon fermée, avec la raison |
| Un besoin propre à votre organisation (adaptation, installation, suivi) | une prestation : écrire à untelec.pro@gmail.com ; devis écrit, accepté avant le début du travail |

La licence vous laisse utiliser et modifier Plisur chez vous sans rien demander. Si vous le redistribuez, ou si vous
en ouvrez une version modifiée à des utilisateurs par le réseau, elle vous oblige à garder les mentions d'auteur et à
donner le code source.

### En cinq minutes

1. Installer un compilateur C (`sudo apt install gcc` sous Debian et Ubuntu, `sudo dnf install gcc` sous Fedora,
   `xcode-select --install` sous macOS, les outils de génération Visual Studio C++ sous Windows : AWS-LC est en C), puis
   Rust avec [rustup](https://rustup.rs) (version 1.95 ou plus récente, pour le client graphique ; le projet est essayé
   avec la 1.99, celle des images de construction, épinglées par empreinte), puis les deux composants de contrôle : `rustup component add rustfmt clippy`. Sous Linux,
   le client graphique demande aussi fontconfig : `sudo apt install pkg-config libfontconfig1-dev` (Debian, Ubuntu),
   `sudo dnf install fontconfig-devel` (Fedora) ; `cargo xtask verifier` le rappelle s'il manque.
2. Pour le banc de bout en bout (facultatif) : Docker, démarré.
3. Cloner, puis vérifier tout le dépôt d'une seule commande, la même sous Windows, Linux et macOS :

```sh
git clone https://github.com/guillaume-piron-dev/plisur.git plisur
cd plisur
cargo xtask verifier
```

`cargo xtask verifier` lance le format, clippy, les tests, `cargo-deny` s'il est installé
(`cargo install cargo-deny --locked`), puis le banc : 217 vérifications sur un vrai OpenSSH 10, dans Docker. Il dit
ce qu'il saute et pourquoi, et finit par « tout est vert » ou par l'étape en échec. `cargo xtask verifier --sans-banc`
s'arrête avant le banc ; `cargo xtask banc` ne lance que lui ; `cargo xtask conteneur` construit l'image du
serveur (`conteneur/`) et l'essaie de bout en bout ; `cargo xtask paquets` construit le `.deb` et le `.rpm` et les
essaie sur Debian 13, Ubuntu 26.04 et Fedora 43, puis les copie dans `target/paquets/`. Les images des essais sont épinglées par empreinte ; `--dernieres`
prend les dernières (essai de chaque semaine). `cargo xtask versions` reporte les environnements mesurés par les
essais dans `docs/versions_essayees.md`, que `plisur-admin verifier` compare au serveur. `cargo xtask gros [Mio]` dépose, remet et
déchiffre un fichier de 10 Gio par défaut : en local seulement (disque et durée), jamais en intégration continue.

### Selon votre système

| Système | Compilé et testé sur la machine | Passe par Docker |
|---|---|---|
| Linux | tout l'espace de travail | le banc |
| Windows, macOS | les crates portables (`plisur_protocole`, `plisur_signature`, `plisur_sftp`, `plisur_stockage`, `plisur_client`) | les crates du serveur, compilées et testées dans `rust:1.99-slim-trixie`, puis le banc |

Les crates du serveur reposent sur Landlock, seccomp et les comptes Unix : elles n'existent que sous Linux. Ailleurs,
elles se compilent vides et leurs programmes s'arrêtent en le disant.

Mesuré le 25/12/2026 : sous Linux, 435 tests ; sous Windows 11, 269 tests sur la machine, les 435 dans le conteneur et
le banc à 217 sur 217 ; pour macOS, l'intégration continue lance formatage, clippy et tests sur un vrai Mac (machine
de GitHub), verte le 22/12 avec le client. Depuis Linux, la vérification de macOS n'est plus possible : AWS-LC (ML-DSA, du C) demande le SDK
d'Apple. Il faut un compilateur C : gcc ou clang sous Linux et macOS, MSVC sous Windows (celui de Rust).

**Sans rien installer d'autre que Docker** : le dossier `.devcontainer/` ouvre un environnement prêt (Debian 13, Rust
1.99 avec clippy et rustfmt, Docker pour le banc) dans VS Code (« Reopen in Container »), GitHub Codespaces ou la CLI
`devcontainer` (`devcontainer up --workspace-folder .`, puis `devcontainer exec --workspace-folder . cargo xtask
verifier`). Essayé le 22/12 avec la CLI depuis Windows : « tout est vert », quand le banc comptait 84 vérifications ; à refaire
avec le banc d'aujourd'hui.

### Installeurs Windows

`installeur\windows\construire.ps1` construit le MSI par utilisateur (WiX 5.0.2 : `dotnet tool install --global wix
--version 5.0.2` met `wix` dans le chemin ; sinon `-Wix <chemin de wix.exe>`), `installeur\windows\msix\construire_msix.ps1` le paquet MSIX du Store (SDK Windows). Chacun
écrit son empreinte SHA-256 à côté. Un essai à la main : `msiexec /i Plisur-<version>-x64.msi`, sans droits
d'administrateur. Sur un Windows neuf : `installeur\windows\sandbox\essayer.ps1 -Msi <msi>` (Windows Sandbox, sans
réseau, compte neutre) installe, lance `plisur diagnostic`, désinstalle et prend les images des écrans. Les
programmes Windows embarquent le runtime C (`+crt-static`, `.cargo/config.toml`) : un Windows neuf n'a pas
`vcruntime140.dll`. Le même fichier pose `--cfg curve25519_dalek_backend="serial"` (moteur série de curve25519-dalek,
le seul relu) ; une variable `RUSTFLAGS` remplace ces drapeaux et doit le reprendre, sinon `plisur_signature` refuse de
compiler.

### Carte du code

| Dossier | Contenu |
|---|---|
| `crates/plisur_protocole` | lecture et écriture **bornées** des paquets SFTP v3, sans entrée ni sortie |
| `crates/plisur_sftp` | cœur du sous-système SFTP : vue virtuelle, règles de dépôt et de lecture, refus du reste |
| `crates/plisur_stockage` | chiffrement à la réception vers des clés `age` post-quantiques, manifeste séparé |
| `crates/plisur_serveur` | programme `plisur-sftp`, enfermé par Landlock et seccomp (Linux) |
| `crates/plisur_facteur` | programme `plisur-facteur` : remise, accusés signés, journal chaîné (Linux) |
| `crates/plisur_admin` | programme `plisur-admin` : comptes, configuration d'OpenSSH, `verifier`, diagnostic (Linux) |
| `crates/plisur_signature` | signature hybride Ed25519 + ML-DSA-65 (accusés, identités), les deux exigées |
| `crates/plisur_client` | bibliothèque et ligne de commande `plisur` du poste : identité, contacts vérifiés, envoi, réception, accusés, kit |
| `crates/plisur_interface` | le client à l'écran (Slint), Windows, Linux et macOS |
| `crates/plisur_dpapi` | protection des secrets du client par Windows (DPAPI) |
| `xtask/` | `cargo xtask` |
| `banc/` | essais de bout en bout dans Docker (`banc/essais/*.sh` tournent dans les conteneurs) |
| `fuzz/` | fuzzing, les longues séances en local (résultats : [`fuzz/resultats.md`](fuzz/resultats.md)) : cibles `paquet`, `session`, `lecteurs`, `agent_ia` et `enveloppe_age` ; `sh fuzz/graines_lecteurs.sh` puis `sh fuzz/fuzz_long.sh` (chaîne nightly) |
| `paquet/` | paquets `.deb` et `.rpm`, unités systemd |
| `conteneur/` | image du serveur pour tout Linux avec Docker ou Podman (aucune clé dedans) |
| `installeur/` | MSI et MSIX de Windows, essai dans Windows Sandbox |
| `site/` | le site (pages statiques, `python site/construire.py`) |
| `sonde/` | sonde externe : vérifie le serveur depuis l'extérieur, sans le croire sur parole |
| `publication/` | clé et signature des versions, préparation d'une version |
| `docs/` | conception et décisions (en français) ; commencer par `docs/04_architecture.md` |

### Écrire un test

- Test unitaire : dans le module, sous `#[cfg(test)]`. Test d'intégration : dans `crates/<crate>/tests/`.
- Essai de bout en bout : un script dans `banc/essais/` qui écrit une ligne `VERIF <nom> OK <détail>` ou
  `VERIF <nom> ECHEC <détail>` par vérification ; mettre à jour le nombre attendu dans `xtask/src/main.rs`.

### Règles

- Pas d'`unsafe` (interdit dans l'espace de travail, à deux exceptions près : `plisur_dpapi`, seul crate qui appelle
  Windows, trois blocs justifiés sur place ; `plisur_interface` en `deny`, pour le code que génère Slint) ; clippy refuse `unwrap`, `expect`, l'indexation directe,
  `panic!` et l'arithmétique qui peut déborder.
- Toute nouvelle dépendance est justifiée dans `docs/dependances.md` ; `cargo-deny` vérifie licences et avis de
  sécurité ; `cargo vet --locked` (`cargo install cargo-vet --locked`) refuse une crate ou une version qui n'est ni
  auditée (audits importés, ou les nôtres dans `supply-chain/audits.toml`) ni inscrite en exemption.
- Rien de lourd sur l'intégration continue de GitHub : aucun fuzzing automatique (le workflow « Fuzzing » ne se lance
  qu'à la main) ; les longues séances tournent en local (`fuzz/fuzz_long.sh`).
- Chaque commit porte un `Signed-off-by` (`git commit -s`, obligatoire ; signé avec `-S` si vous avez une clé), qui certifie le
  [Developer Certificate of Origin](https://developercertificate.org/) : vous avez le droit de proposer ce code sous
  la licence du projet.
- Noms de fichiers en `snake_case` ; code, messages et documentation en français.

## English

Plisur is free software under AGPL-3.0-or-later, with no commercial edition. Contributions are
welcome. Never report a security issue in a public ticket: see [SECURITY.md](SECURITY.md).

### What we handle, and how

Plisur is a volunteer project run by a small company. Everything happens in writing; nothing is asked or decided over
the phone. Security issues are always handled free of charge, through the private channel in [SECURITY.md](SECURITY.md).
Bugs that affect everyone go in a ticket and are fixed when possible, with no promised date. Proposed changes are
reviewed if they serve all users; otherwise they are closed, with the reason. Needs specific to your organisation
(adaptation, installation, follow-up) are paid work: write to
untelec.pro@gmail.com; a written quote is accepted before work starts.

The license lets you use and modify Plisur in-house without asking. If you redistribute it, or offer a modified version
to users over a network, you must keep the author notices and provide the source code.

### Five minutes

1. Install Rust with [rustup](https://rustup.rs) (1.95 or newer, for the desktop client; tested with 1.99), then
   `rustup component add rustfmt clippy`. On Linux the desktop client also needs fontconfig:
   `sudo apt install pkg-config libfontconfig1-dev` (Debian, Ubuntu), `sudo dnf install fontconfig-devel` (Fedora);
   `cargo xtask verifier` says so if it is missing.
2. For the end-to-end bench (optional): Docker, running.
3. Clone, then check the whole repository with one command, the same on Windows, Linux and macOS:

```sh
git clone https://github.com/guillaume-piron-dev/plisur.git plisur
cd plisur
cargo xtask verifier
```

It runs formatting, clippy, tests, `cargo-deny` if installed, then the bench (217 checks against a real OpenSSH 10, in
Docker). It says what it skips and why. `--sans-banc` stops before the bench; `cargo xtask banc` runs only the bench.
Test images are pinned by digest; `--dernieres` takes the latest ones (weekly run). `cargo xtask versions` records
the environments measured by the tests in `docs/versions_essayees.md`, which `plisur-admin verifier` checks the
server against.

### Per system

On Linux, everything builds and runs natively. On Windows and macOS, the portable crates build and run natively;
the server crates (Landlock, seccomp, Unix accounts: Linux only) compile empty there, and `cargo xtask` builds and
tests them inside `rust:1.99-slim-trixie`, then runs the bench. Measured on 2026-12-25: Linux, 435 tests; Windows 11,
269 native tests, 435 in the container, bench 217/217; macOS: on 2026-12-22 the CI ran formatting,
clippy and tests on a real macOS machine (GitHub): green. A C compiler is needed for AWS-LC (ML-DSA): gcc or
clang on Linux and macOS, MSVC on Windows (the one Rust uses). macOS can no longer be checked from Linux (Apple SDK).

With nothing but Docker installed: `.devcontainer/` opens a ready environment (Debian 13, Rust 1.99 with clippy and
rustfmt, Docker for the bench) in VS Code ("Reopen in Container"), GitHub Codespaces or the `devcontainer` CLI
(`devcontainer up --workspace-folder .`, then `devcontainer exec --workspace-folder . cargo xtask verifier`). Tried on
2026-12-22 with the CLI from Windows: all green, when the bench had 84 checks; to be done again with today's bench.

### Rules

No `unsafe` (two named exceptions: `plisur_dpapi`, the only crate calling Windows, three justified blocks;
`plisur_interface` set to `deny` for Slint's generated code); clippy denies `unwrap`, `expect`, direct indexing, `panic!` and overflowing arithmetic. Every new
dependency is justified in `docs/dependances.md`. Nothing heavy on GitHub Actions: no automatic fuzzing (the "Fuzzing" workflow only runs
by hand); long sessions run locally. Every commit
carries `Signed-off-by` (`-s`, required, [Developer Certificate of Origin](https://developercertificate.org/)); also sign with `-S` if you have a key.
The code, messages and design documents are in French; the map of the code is in the French section above.
