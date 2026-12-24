# Dépendances prévues et leur justification

Toute dépendance ajoutée doit figurer ici avec son rôle et ses risques (skill `nouvelle-fonction`). Moins il y en
a, mieux c'est.

Depuis le 23/12, `cargo vet --locked` (EXG-20, `supply-chain/`) refuse toute crate ou version nouvelle qui n'est ni
couverte par un audit importé (Mozilla, Google, Bytecode Alliance, ISRG, Zcash, Embark) ni inscrite en exemption : une
mise à jour de dépendance se décide donc, elle n'arrive plus seule. Point de départ : 105 crates auditées par ces
organisations, 1 en partie, 585 en exemption (tout l'arbre du 23/12).

Audits faits par nous dans `supply-chain/audits.toml`, chacun avec ce qui a été lu et comparé, le 23/12 :
`hkdf` 0.13.0 (RFC 5869), `hmac` 0.13.0 (RFC 2104), `zeroize` 1.9.2 (chaque bloc unsafe), `age-core` 0.13.0
(primitives, format, greffons), `seccompiler` 0.5.0 (programme BPF produit, instruction par instruction),
`chacha20poly1305` 0.11.0 (RFC 8439), `x25519-dalek` 3.0.0, `secrecy` 0.10.3, `aead` 0.6.1, `base64ct` 1.8.3 (tous
ses unsafe), `ed25519-dalek` 3.0.0 (RFC 8032), `kem` 0.3.0, `universal-hash` 0.6.1, `shake` 0.1.0 (FIPS 202), `signature` 3.0.0, `ed25519`
3.0.0, `x-wing` 0.1.1 (brouillon X-Wing 06), `hpke` 0.15.3 (RFC 9180, le chemin des clés `age1pq`), `ml-kem` 0.3.7 et
`module-lattice` 0.2.7 (FIPS 203 ; arithmétique refaite et comparée, `revues/outils/emulation_ml_kem_*.py`), `keccak`
0.2.2, `sponge-cursor` 0.1.0 et `sha3` 0.12.0 (FIPS 202 ; permutation, éponge et remplissage refaits et comparés,
`revues/outils/emulation_keccak_sha3.py`), `cpufeatures` 0.3.2 (détection des fonctions du processeur qui choisit les
chemins AVX2, SHA et AES ; table comparée au SDM d'Intel, `revues/outils/verification_cpufeatures.py`), `poly1305` 0.9.1
(RFC 8439 ; moteurs logiciel et AVX2 refaits et comparés, `revues/outils/emulation_poly1305_*.py`), `getrandom` 0.4.4
(l'aléa de toutes nos clés : ses 26 moteurs relus, dont ceux de Linux et de Windows), `sha2` 0.11.3 (FIPS 180-4 ;
moteurs logiciels, SHA-NI, AVX2, aarch64 et loongarch64 refaits et comparés, `revues/outils/emulation_sha2_*.py`),
`block-buffer` 0.12.3 (tampon et remplissage des fonctions de hachage, `revues/outils/emulation_block_buffer.py`),
`salsa20` 0.11.0, `pbkdf2` 0.13.0 et `scrypt` 0.12.0 (phrases de passe d'age ; comparés à hashlib,
`revues/outils/emulation_scrypt_pbkdf2.py` ; un débordement dans `scrypt::Params::new`, déjà corrigé en amont et pas
encore publié, sans effet sur Plisur), `inout` 0.2.6 (tampons d'entrée et de sortie du chiffrement sur place, relu). Il
en reste 553 en exemption,
dont le reste du chemin cryptographique. En relisant `landlock` 0.4.8, un point trouvé, déjà signalé en amont (#151, correctif #153 en attente) et sans effet sur Plisur ; `landlock` reste donc en exemption jusqu'à la version qui contiendra #153 :
[revues/2026_12_23_landlock_erratum.md](../revues/2026_12_23_landlock_erratum.md). Et dans `crypto-common` 0.2.2, une panique
sur une API que Plisur n'utilise pas, déjà corrigée en amont mais pas encore publiée : [revues/2026_12_23_crypto_common_u128.md](../revues/2026_12_23_crypto_common_u128.md).

Relectures sans attestation (décision du 23/12) : `age` 0.13.0, destinataire post-quantique et lecture de l'en-tête,
avec un déni de service possible sur le client, à borner dans Plisur (#60) :
[revues/2026_12_24_age_pq.md](../revues/2026_12_24_age_pq.md). `rustix` 1.1.6, les deux appels que Plisur fait lui-même
(vidages mémoire interdits, EXG-08) : [revues/2026_12_24_rustix_vidages.md](../revues/2026_12_24_rustix_vidages.md). `aws-lc-rs` 1.20.0, l'enveloppe de ML-DSA-65
telle que `plisur_signature` l'appelle, avec un essai sur des vecteurs du NIST :
[revues/2026_12_24_aws_lc_mldsa.md](../revues/2026_12_24_aws_lc_mldsa.md). `libc` 0.2.192 : les 86 numéros
d'appels système du filtre seccomp, identiques à ceux de linux-raw-sys sur x86_64 et aarch64 :
[revues/2026_12_24_libc_appels_systeme.md](../revues/2026_12_24_libc_appels_systeme.md). Trois exemptions ne couvrent aucun code livré : `aes`,
`aes-gcm` et `ml-dsa` sont dans `Cargo.lock` comme dépendances facultatives de `ssh-cipher` et de `ssh-key` (par
`russh`), mais aucun programme de Plisur ne les compile (`cargo tree --target all`, toutes les fonctions de
l'espace de travail, dépendances normales, de construction et de développement ; 24/12).

## Ajoutées (état au 22/12/2026)

| Crate | Version | Rôle | Composant | Points de vigilance |
|---|---|---|---|---|
| `age` | 0.13.0, **sans** la fonction `legacy` | chiffrement au fil de l'eau vers `age1pq1…`, manifeste | `plisur_stockage` | tire environ 190 crates, surtout pour la traduction des messages (`i18n-embed`, `fluent`) ; `basic-toml` (non maintenu, RUSTSEC-2026-0374) n'est utilisé que par des macros à la compilation, exception justifiée dans `deny.toml`. À réévaluer : demander en amont une fonction qui retire la traduction, ou se limiter à `age-core` |
| `sha2` | 0.11 | empreinte du clair pour le manifeste | `plisur_stockage` | RustCrypto, très répandue |
| `getrandom` | 0.4 | identifiants aléatoires des dépôts | `plisur_stockage` | lit l'aléa du système, rien d'autre |
| `proptest`, `tempfile` | 1, 3 | tests seulement | tests | hors binaires livrés |
| `ed25519-dalek` | 3.0 (`fast`, `zeroize`), donc `curve25519-dalek` 5.1 | signature et vérification des accusés du facteur, vérification stricte (d'abord retenue le 21/12 pour les licences, retirées le 22/12) | `plisur_facteur` | la 2.2 tirait `curve25519-dalek` 4.1.3, touchée par RUSTSEC-2026-0620 (calcul faux sur le moteur AVX-512 avec nightly, que nos cibles de fuzzing utilisent) : refusée par cargo-deny, passage à la 3.0 le 21/12 ; prévue aussi pour les manifestes et les accusés. Moteur série seul depuis le 23/12 (`--cfg curve25519_dalek_backend="serial"`, `.cargo/config.toml`, exigé par `plisur_signature`) : le seul relu, sans `curve25519-dalek-derive` ni les unsafe vectoriels (`revues/2026_12_23_curve25519_dalek.md`) |
| `base64` | 0.23 | écriture des clés en base64url | `plisur_admin`, `plisur_facteur` | — |
| `zeroize` | 1.8 | effacement de la clé des accusés | `plisur_facteur` | — |
| `getrandom` | 0.4 | graines des clés de signature | `plisur_signature`, `plisur_stockage` | même version partout |
| `ed25519-dalek`, `base64`, `sha2`, `getrandom`, `zeroize` | mêmes versions | accusés signés, empreintes du journal, clé des accusés | `plisur_facteur` | déjà retenues ; aucune nouvelle bibliothèque de cryptographie |
| `sha2` | 0.11, même version | empreintes des archives de sauvegarde (`plisur-admin sauvegarde`, `restaurer`) | `plisur_admin` | déjà retenue ; aucune bibliothèque nouvelle |
| `age`, `plisur_sftp` | mêmes versions (`age` sans `legacy`) | dépôt témoin du contrôle 6 par le vrai stockage, chiffré pour une identité éphémère | `plisur_admin` | aucune bibliothèque nouvelle |
| `aws-lc-rs` | 1.20, sans les fonctions par défaut (`aws-lc-sys`, `alloc` seulement), donc `aws-lc-sys` 0.48 | ML-DSA-65 (FIPS 204) : la moitié post-quantique des signatures hybrides (accusés du facteur, identité et envois du client ; doc 05, révision du 22/12) | `plisur_signature`, seul crate qui en dépend (utilisé par `plisur_facteur` et `plisur_client`) | bibliothèque C (AWS-LC) compilée par `build.rs` : il faut un compilateur C (gcc ou clang ; MSVC sous Windows, essayé le 22/12) ; depuis le client, compilée sur les trois systèmes, donc plus de vérification de macOS depuis Linux (il faudrait le SDK d'Apple) : macOS est vérifié par l'intégration continue sur un vrai Mac ; licences ISC, Apache-2.0, MIT, BSD-3-Clause, aucune licence OpenSSL ; compilée hors mode FIPS ; RustCrypto `ml-dsa` 0.1 écartée (non auditée de son propre aveu, deux avis en 2026) ; Rust 1.89 au minimum depuis (`File::try_lock`, verrou du journal) |
| `age`, `base64`, `sha2`, `zeroize` | mêmes versions (`age` sans `legacy`) | identité du client (`age1pq`), cartes de contact, empreintes et numéros de sécurité | `plisur_client` | aucune bibliothèque nouvelle : le client reprend celles du serveur |
| `russh` | 0.66.2, sans les fonctions par défaut (`aws-lc-rs`, `kex-mlkem`, `cipher-aes-gcm` seulement) | SSH du client : échange `mlkem768x25519-sha256` seul, Ed25519, ChaCha20-Poly1305 ou AES-256-GCM | `plisur_client` | indépendant de l'OpenSSH du système (doc 19 § 2) ; RSA, DH, ECDSA et SHA-1 non compilés ; même AWS-LC que les signatures ; 58 crates de plus dans `Cargo.lock` (surtout `russh` et RustCrypto) ; `cargo deny check` vert le 22/12 (doublons `syn`, `thiserror` signalés, sans effet) ; à suivre : avis RustSEC de `russh`, projet actif |
| `russh-sftp` | 4.0.0 | SFTP v3 du client : dépôt, liste et lecture | `plisur_client` | `fsync@openssh.com` envoyé par `flush` quand le serveur l'annonce : remise au `CLOSE` (doc 04) ; délai par requête porté à 60 s |
| `tokio` | 1.55, fonctions `rt`, `net`, `time`, `io-util` seulement | moteur de `russh`, à un fil, derrière une façade synchrone | `plisur_client` | déjà exigé par `russh` ; pas de moteur à plusieurs fils |
| `slint` | 1.19.1, sans les fonctions par défaut (`std`, `compat-1-2`, `backend-winit`, `renderer-software`, `accessibility`, `unstable-winit-030` pour le glisser-déposer) | client à l'écran : fenêtre, champs, boutons ; accessibilité par AccessKit (UI Automation sous Windows, AT-SPI sous Linux, NSAccessibility sous macOS) | `plisur_interface` | prise sous **GPL-3.0** (compatible avec l'AGPL-3.0, § 13 de chacune), admise pour ses seules crates dans `deny.toml` ; environ 440 crates de plus (winit, rendu logiciel, polices) ; six crates « non maintenues » dans son arbre, aucune faille, ignorées une par une avec leur raison ; Rust 1.95 au moins ; sous Linux, fontconfig liée à la compilation (`libfontconfig1-dev`) |
| `windows-sys` | 0.61.2, fonctions `Win32_Foundation`, `Win32_Security_Cryptography` seulement, Windows seulement | DPAPI : protéger et rouvrir l'identité et la clé SSH | `plisur_dpapi` | déjà dans l'arbre (par `tokio`, `winit`…) ; liaisons de Microsoft, sans code à elles |
| `png` | 0.18 | images des écrans sans affichage (`examples/rendu_ecrans.rs`) | `plisur_interface` (outil de développement seulement) | déjà dans l'arbre par Slint ; rien dans le binaire livré (23/12) |
| `slint-build`, `i-slint-backend-testing` | 1.19.1 | compilation de `ui/plisur.slint` ; tests d'écran sans affichage | `plisur_interface` (compilation, tests) | rien dans le binaire livré ; le code généré garde ses informations de débogage en profil `debug` seulement (les tests en ont besoin) |
| `winresource` | 0.1 | icône de Plisur et nom du programme dans `plisur-interface.exe` (barre des tâches, explorateur) | `plisur_interface` (compilation seulement, Windows) | rien dans le binaire hormis la ressource ; appelle `rc.exe` du SDK Windows (présent sur les machines Windows de GitHub et avec Visual Studio) ; licence MIT ; tire `toml`, déjà dans l'arbre (23/12) |
| `chrono` | 0.4.46, sans les fonctions par défaut, `clock` seulement | dates de l'écran à l'heure de ce poste, heure d'été comprise (fuseau du système : base de Windows, `/etc/localtime` et `TZ` ailleurs) (#13) | `plisur_interface` | déjà dans l'arbre par Slint avec la même fonction : aucun crate de plus ; licence MIT ou Apache-2.0 ; le calcul de la date reste celui du client (algorithme de Hinnant), seul le décalage vient de `chrono` (23/12) |
| `libc` | 0.2 | constante `O_NOFOLLOW` seulement (ouvrir sans suivre un lien symbolique) ; aucun appel, aucun code `unsafe` | `plisur_facteur` | déjà dans l'arbre (par `getrandom`, `tempfile`) |
| `landlock` | 0.4.8 (projet Landlock, MIT ou Apache-2.0), tire `enumflags2` et `thiserror` 2 | enfermement de `plisur-sftp` dans l'espace du compte (EXG-05) | `plisur_serveur` | ABI 6 demandée au mieux ; sa fonction d'aide `path_beneath_rules` ignore les chemins absents : on ouvre les dossiers nous-mêmes |
| `seccompiler` | 0.5.0 (Firecracker, Apache-2.0 ou BSD-3-Clause), seulement `libc` | compilation de la liste de refus seccomp et pose des filtres sans `unsafe` chez nous (EXG-01, EXG-07) | `plisur_serveur` | ne bloque pas l'ABI x32 : garde écrite à côté ; liste à revoir à chaque nouvel appel système dangereux du noyau |
| `libc` | 0.2 | numéros d'appels système (`SYS_*`) et valeurs `SECCOMP_RET_*` ; aucun appel, aucun code `unsafe` | `plisur_serveur` | déjà dans l'arbre |

Format du manifeste : texte ligne à ligne (`plisur-manifeste v1`), chiffré age ; pas de CBOR (choix du 21/12 : rien
à analyser côté serveur, le manifeste n'est lu que par le destinataire).

## Prévues

| Crate | Rôle | Composant | Pourquoi elle | Points de vigilance |
|---|---|---|---|---|
| `age` (projet rage, str4d) | chiffrement et déchiffrement au format age, destinataires `age1pq` | tous | implémentation Rust de référence, interopérable avec age (Go) | figer la version alignée sur rage ≥ 0.13 ; suivre ses avis |
| `cap-std` | accès aux fichiers par capacités (descripteurs de répertoire), sans traversée possible | `plisur-sftp`, facteur | évite toute la famille de failles de chemins (EXG-06) | Linux et Windows ; vérifier le comportement des liens symboliques |
| `zeroize`, `subtle` | effacement des secrets, comparaisons en temps constant | tous | hygiène de base des secrets | — |
| `russh` | SSH **côté client** seulement | client `plisur` | Rust, post-quantique, maintenu | au moins 11 avis de sécurité publiés à l'été 2026, d'autres depuis, surtout des dénis de service : épingler la version, suivre chaque avis, délais et limites stricts côté client |
| `ed25519-dalek` | signature des manifestes (mode B) et des accusés | client, facteur | bibliothèque auditée et répandue | accusés hybrides avec ML-DSA-65 depuis le 22/12 (`aws-lc-rs`) ; manifestes : à faire avec le client |
| `proptest`, `cargo-fuzz` (outils de test) | tests de propriété et fuzzing | tests | exigés pour chaque lecteur d'entrée | hors binaires livrés |

Format du manifeste de l'enveloppe signée du mode B (côté client, phase 2) : décision à prendre entre un format
binaire maison à champs bornés et CBOR strict (`ciborium` ou `minicbor`). Critère : le plus simple à fuzzer et à
spécifier par écrit.

## Outillage de fuzzing (`fuzz/`, hors de l'espace de travail, jamais livré) — 21/12/2026

| Composant | Version | Rôle | Pourquoi celui-là |
|---|---|---|---|
| `libfuzzer-sys` | 0.4.13 | lie les cibles à libFuzzer (LLVM) | projet rust-fuzz, standard de fait ; Apache-2.0 / MIT (libFuzzer : NCSA) |
| `cargo-fuzz` | 0.13.2, installé en CI avec `--locked` | compile les cibles avec l'instrumentation et AddressSanitizer | idem ; exige une chaîne nightly (`nightly-2026-12-14`, épinglée dans le workflow) |

`fuzz/Cargo.lock` n'est pas versionné : il est recalculé à chaque exécution (outil de test, pas de binaire livré).
