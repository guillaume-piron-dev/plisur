//! `cargo xtask` : une seule entrée pour contribuer, identique sous Windows, Linux et macOS (doc 19 § 5).
//!
//! ```text
//! cargo xtask verifier [--sans-banc]   format, clippy, tests, cargo-deny, cargo-vet, puis le banc si Docker est là
//! cargo xtask banc                     les vérifications de bout en bout, dans Docker
//! cargo xtask conteneur                l'image du serveur (conteneur/), construite puis essayée de bout en bout, avec
//!                                      le client statique (musl) depuis Debian 11, Ubuntu 20.04, AlmaLinux 8, Alpine
//! cargo xtask paquets                  le .deb et le .rpm, construits puis essayés sur Debian 13, Ubuntu 26.04, Fedora 43
//! cargo xtask versions                 reporte dans docs/versions_essayees.md les environnements mesurés par les essais
//! ```
//!
//! Les images sont épinglées par empreinte : un essai rejoue exactement ce qui a été essayé. Avec `--dernieres`, `banc`,
//! `conteneur` et `paquets` prennent la dernière image de chaque étiquette (essai hebdomadaire, doc 19 § 7) : une mise
//! à jour qui casse Plisur se voit avant les utilisateurs.
//!
//! Rien d'autre à installer que Rust, et Docker pour le banc : ni PowerShell, ni bash, ni make. Sous Windows et macOS,
//! les programmes du serveur (Linux seulement) sont compilés et essayés dans un conteneur Linux ; les fichiers des
//! essais passent par des volumes Docker, pour que les droits Unix y soient les mêmes sur tous les systèmes.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const AIDE: &str = "usage : cargo xtask verifier [--sans-banc] | banc | conteneur | paquets [--dernieres] | versions | gros [Mio] \
     | security-txt <contact> <politique> <adresse canonique> <fichier>";
/// Image du banc, construite depuis `banc/image` (Debian 13 épinglée par empreinte).
const IMAGE: &str = "plisur-banc:xtask";
/// Image qui compile les programmes Linux sous Windows et macOS (même Debian que le banc : même glibc).
const IMAGE_RUST: &str =
    "rust:1.99-slim-trixie@sha256:f6c4a35d21dbb3c89d7a8d056c193e94fc09037f2b58dd858b09c39a47dd02d7";
const VOL_BIN: &str = "plisur_xtask_bin";
const VOL_CIBLE: &str = "plisur_xtask_cible";
const VOL_REGISTRE: &str = "plisur_xtask_registre";
const VOL_CLES: &str = "plisur_xtask_cles";
const VOL_SECRET: &str = "plisur_xtask_secret";
const VOL_DONNEES: &str = "plisur_xtask_donnees";
const VOL_SORTIE: &str = "plisur_xtask_sortie";
const SERVEUR: &str = "plisur_xtask_banc";
/// Image du serveur construite depuis les sources (`conteneur/Dockerfile`).
const IMAGE_SERVEUR: &str = "plisur-serveur:xtask";
const RESEAU: &str = "plisur_xtask_reseau";
const SERVEUR_A: &str = "plisur_xtask_serveur";
const SERVEUR_B: &str = "plisur_xtask_serveur_b";
const VOL_K: &str = "plisur_xtask_k";
const VOL_K2: &str = "plisur_xtask_k2";
const VOL_PAQUETS: &str = "plisur_xtask_paquets";
/// Debian 13 épinglée par empreinte, la même que l'image du banc.
const IMAGE_DEBIAN: &str = "debian:13@sha256:db311a288aef4e4e0a3c2c1de9a948150774c7a16ac449fc117c899faff8902c";
/// Systèmes des essais (clients d'avant OpenSSH 10, paquets), épinglés eux aussi.
const IMAGE_DEBIAN_12: &str = "debian:12@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6";
const IMAGE_UBUNTU_24: &str = "ubuntu:24.04@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09";
const IMAGE_UBUNTU_26: &str = "ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd";
const IMAGE_FEDORA: &str = "fedora:43@sha256:f01112b9a1f1d0504ad962d9adfa401425033f8ab067e0a821904ebdde5b8ca5";
/// Systèmes d'avant OpenSSH 10 où le client statique (musl) est essayé contre le serveur (doc 19 § 2), épinglés.
const IMAGE_DEBIAN_11: &str = "debian:11@sha256:6f519a81440354a85eb592c5f32109ab80605f6b892455983a6f618bf87fabe9";
const IMAGE_UBUNTU_20: &str = "ubuntu:20.04@sha256:8feb4d8ca5354def3d8fce243717141ce31e2c428701f6682bd2fafe15388214";
const IMAGE_ALMA_8: &str = "almalinux:8@sha256:768bedc30fe0a536adb0a65d2eddb7caad364e514fbddd0ae9e026975f590342";
const IMAGE_ALPINE: &str = "alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2";
/// Cible du client statique.
const CIBLE_MUSL: &str = "x86_64-unknown-linux-musl";
const VOL_CIBLE_MUSL: &str = "plisur_xtask_cible_musl";
/// Dossiers des clients (« postes ») des essais du client statique.
const VOL_POSTES: &str = "plisur_xtask_postes";
/// Essais avec la dernière image de chaque étiquette (`--dernieres`).
static DERNIERES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
/// Capacités du serveur en conteneur (conteneur/lisez_moi.md). FSETID : sans elle, root perd le bit setgid des boîtes
/// de relation et le facteur ne peut plus lire les dépôts (trouvé par cet essai le 22/12).
const CAPACITES_SERVEUR: [&str; 10] = [
    "CHOWN",
    "DAC_OVERRIDE",
    "FOWNER",
    "FSETID",
    "SETUID",
    "SETGID",
    "SYS_CHROOT",
    "NET_BIND_SERVICE",
    "KILL",
    "AUDIT_WRITE",
];
/// Volumes d'un serveur en conteneur : ce qui fait le serveur (conteneur/lisez_moi.md).
const DOSSIERS_SERVEUR: [(&str, &str); 4] =
    [("ssh", "/etc/ssh"), ("config", "/etc/plisur"), ("comptes", "/srv/plisur"), ("journal", "/var/lib/plisur")];
/// Vérifications attendues : sftp, administration, facteur, réseau, noyau sans Landlock.
const TOTAL_ATTENDU: usize = 217;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let racine = racine();
    let _ = DERNIERES.set(args.iter().any(|a| a == "--dernieres"));
    let resultat = match args.first().map(String::as_str) {
        Some("verifier") => verifier(&racine, args.iter().any(|a| a == "--sans-banc")),
        Some("banc") => banc(&racine),
        Some("conteneur") => conteneur(&racine),
        Some("paquets") => paquets(&racine),
        Some("versions") => versions(&racine),
        Some("gros") => gros(&racine, args.get(1).map(String::as_str)),
        Some("security-txt") => security_txt(args.get(1..).unwrap_or_default()),
        _ => {
            eprintln!("{AIDE}");
            return ExitCode::from(2);
        }
    };
    match resultat {
        Ok(()) => {
            println!("\nxtask : tout est vert");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("\nxtask : ÉCHEC : {e}");
            ExitCode::FAILURE
        }
    }
}

/// Un très gros fichier (10 Gio par défaut) déposé, remis et déchiffré : en local seulement, jamais dans
/// l'intégration continue (disque et minutes). `cargo xtask gros [Mio]`.
fn gros(racine: &Path, mio: Option<&str>) -> Result<(), String> {
    let mio = match mio {
        Some(m) if !m.is_empty() && m.len() <= 7 && m.bytes().all(|b| b.is_ascii_digit()) => m,
        Some(m) => return Err(format!("taille en Mio attendue, pas « {m} »")),
        None => "10240",
    };
    etape("image du banc");
    construire_image_du_banc(racine)?;
    etape("programmes Linux");
    programmes_linux(racine)?;
    let essais = racine.join("banc").join("essais");
    etape("essai_gros_fichier.sh");
    let mut c = docker();
    c.args(["run", "--rm", "--network", "none"]);
    c.arg("-v").arg(format!("{VOL_BIN}:/b:ro")).arg("-v").arg(montage(&essais, "/e:ro"));
    c.args([IMAGE, "sh", "/e/essai_gros_fichier.sh", mio]);
    let texte = sortie_affichee(&mut c, "essai_gros_fichier.sh")?;
    compter(&texte, "essai_gros_fichier.sh", 2).map(|_| ())
}

/// Racine du dépôt : le dossier parent de `xtask/`. `cargo xtask` la donne au lancement ; celle de la compilation ne sert
/// qu'à un `xtask` lancé sans cargo (deux copies du dépôt peuvent partager le même dossier de compilation).
fn racine() -> PathBuf {
    let ici = std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(|| env!("CARGO_MANIFEST_DIR").into(), PathBuf::from);
    ici.parent().map(Path::to_path_buf).unwrap_or(ici)
}

fn verifier(racine: &Path, sans_banc: bool) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        prerequis_linux()?;
    }
    etape("format");
    lancer(cargo().current_dir(racine).args(["fmt", "--all", "--check"]), "cargo fmt")?;
    etape("clippy");
    lancer(
        cargo().current_dir(racine).args([
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]),
        "cargo clippy",
    )?;
    etape("tests");
    lancer(cargo().current_dir(racine).args(["test", "--workspace", "--locked"]), "cargo test")?;
    etape("cargo-deny");
    if reussit(cargo().args(["deny", "--version"])) {
        lancer(cargo().current_dir(racine).args(["deny", "check"]), "cargo deny")?;
    } else {
        println!("sauté : cargo-deny absent (cargo install cargo-deny --locked) ; l'intégration continue le passe");
    }
    etape("cargo-vet");
    if reussit(cargo().args(["vet", "--version"])) {
        lancer(cargo().current_dir(racine).args(["vet", "--locked"]), "cargo vet")?;
    } else {
        println!("sauté : cargo-vet absent (cargo install cargo-vet --locked)");
    }
    if !cfg!(target_os = "linux") {
        println!(
            "note : sur ce système, les crates du serveur (Linux seulement) sont vides ; le banc les compile et les \
             essaie dans un conteneur Linux"
        );
    }
    if sans_banc {
        println!("\nbanc : sauté (--sans-banc)");
        return Ok(());
    }
    if !reussit(docker().arg("version")) {
        println!("\nbanc : sauté : {}", docker_injoignable());
        return Ok(());
    }
    banc(racine)
}

fn banc(racine: &Path) -> Result<(), String> {
    etape("image du banc");
    construire_image_du_banc(racine)?;
    etape("programmes Linux");
    programmes_linux(racine)?;
    let essais = racine.join("banc").join("essais");
    let mut total = essai_sftp(&essais)?;
    for (script, attendues, reseau) in [
        ("essai_plisur_admin.sh", 42, false),
        ("essai_plisur_facteur.sh", 43, false),
        ("essai_client_plisur.sh", 17, false),
        ("essai_mcp.sh", 10, false),
        ("essai_derogation.sh", 10, false),
        ("essai_autorite.sh", 12, false),
        ("essai_reseau.sh", 9, true),
        ("essai_reseau_nat.sh", 6, true),
        ("essai_agent.sh", 4, true),
        ("essai_attaques.sh", 12, false),
        ("essai_charge_disque.sh", 10, false),
        ("essai_sauvegarde.sh", 9, false),
        ("essai_conservation.sh", 10, false),
        ("essai_sonde.sh", 5, false),
    ] {
        etape(script);
        let mut c = docker();
        c.args(["run", "--rm", "--network", "none"]);
        if reseau {
            // netem sur l'interface locale : il faut NET_ADMIN, et seulement elle.
            c.args(["--cap-add", "NET_ADMIN"]);
        }
        if script == "essai_reseau_nat.sh" {
            // Poste et serveur dans leurs propres espaces réseau (SYS_ADMIN), le conteneur en routeur qui traduit les
            // adresses et oublie une connexion muette après 30 s, comme une box pressée.
            c.args(["--cap-add", "SYS_ADMIN", "--sysctl", "net.ipv4.ip_forward=1"]);
            c.args(["--sysctl", "net.netfilter.nf_conntrack_tcp_timeout_established=30"]);
            c.args(["--sysctl", "net.netfilter.nf_conntrack_tcp_loose=0"]);
        }
        if script == "essai_charge_disque.sh" {
            // Un petit disque à remplir : /srv/plisur sur un tmpfs de 96 Mio (disque plein).
            c.args(["--tmpfs", "/srv/plisur:rw,size=96m,mode=0755"]);
        }
        c.arg("-v").arg(format!("{VOL_BIN}:/b:ro")).arg("-v").arg(montage(&essais, "/e:ro"));
        if script == "essai_sonde.sh" {
            // La sonde externe telle qu'elle est livrée (sonde/plisur-sonde.sh), essayée contre un vrai serveur.
            c.arg("-v").arg(montage(&racine.join("sonde"), "/s:ro"));
        }
        c.args([IMAGE, "sh", &format!("/e/{script}")]);
        let texte = sortie_affichee(&mut c, script)?;
        total = total.saturating_add(compter(&texte, script, attendues)?);
    }
    // Noyau sans Landlock, simulé par un profil seccomp qui répond ENOSYS : l'installation doit être refusée.
    etape("essai_sans_landlock.sh");
    let mut c = docker();
    c.args(["run", "--rm", "--network", "none", "--security-opt"]);
    c.arg(format!("seccomp={}", essais.join("seccomp_sans_landlock.json").display()));
    c.arg("-v").arg(format!("{VOL_BIN}:/b:ro")).arg("-v").arg(montage(&essais, "/e:ro"));
    c.args([IMAGE, "sh", "/e/essai_sans_landlock.sh"]);
    let texte = sortie_affichee(&mut c, "sans Landlock")?;
    total = total.saturating_add(compter(&texte, "essai_sans_landlock.sh", 2)?);
    println!("\nbanc : {total} vérifications réussies, {TOTAL_ATTENDU} attendues");
    if total == TOTAL_ATTENDU { Ok(()) } else { Err(format!("banc : {total} sur {TOTAL_ATTENDU}")) }
}

/// Réglages d'une construction reproductible (EXG-21, `publication/verifier_reproductible.sh`, qui reprend les mêmes) :
/// les chemins de construction du conteneur remplacés dans les binaires, pour Rust et pour le C d'aws-lc. RUSTFLAGS
/// remplace les rustflags de `.cargo/config.toml` : le drapeau du moteur série y est repris.
const REPRODUCTIBLE: &str = "export RUSTFLAGS='--cfg curve25519_dalek_backend=\"serial\" --remap-path-prefix=/src=/plisur \
     --remap-path-prefix=/usr/local/cargo=/cargo' CFLAGS='-ffile-prefix-map=/src=/plisur \
     -ffile-prefix-map=/usr/local/cargo=/cargo'";

/// Met `plisur-sftp`, `plisur-admin`, `plisur-facteur`, le client `plisur`, `plisur-agent`, `plisur-mcp` et `age_essai`
/// (Linux) dans le volume des programmes. Sous Windows et macOS, et sous Linux avec `PLISUR_CONTENEUR` (la
/// publication), ils sont compilés dans l'image Rust épinglée, de façon reproductible : quiconque refait la
/// construction du même commit obtient les mêmes octets (`publication/verifier_reproductible.sh`).
fn programmes_linux(racine: &Path) -> Result<(), String> {
    let construire = [
        "build",
        "--release",
        "--locked",
        "-p",
        "plisur_serveur",
        "-p",
        "plisur_admin",
        "-p",
        "plisur_facteur",
        "-p",
        "plisur_client",
        "--bins",
        "--example",
        "age_essai",
    ];
    let copier = "cp /r/plisur-sftp /r/plisur-admin /r/plisur-facteur /r/plisur /r/plisur-agent /r/plisur-mcp /r/examples/age_essai /b/";
    recreer_volume(VOL_BIN)?;
    if cfg!(target_os = "linux") && std::env::var_os("PLISUR_CONTENEUR").is_none() {
        lancer(cargo().current_dir(racine).args(construire), "compilation des programmes")?;
        let cible = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| racine.join("target"));
        let cible = if cible.is_absolute() { cible } else { racine.join(cible) };
        lancer(
            docker()
                .args(["run", "--rm", "--network", "none", "-v", &format!("{VOL_BIN}:/b")])
                .arg("-v")
                .arg(montage(&cible.join("release"), "/r:ro"))
                .args([IMAGE, "sh", "-c", copier]),
            "copie des programmes",
        )
    } else {
        println!(
            "compilés dans {IMAGE_RUST} (tests de tout l'espace de travail compris) ; la première fois est longue"
        );
        // fontconfig : le client graphique (Slint) la lie à la compilation sous Linux ; l'image slim ne l'a pas.
        let script = format!(
            "apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq pkg-config libfontconfig1-dev \
             >/dev/null && {REPRODUCTIBLE} && cargo test --workspace --locked && cargo {} && ln -sfn /cible/release /r \
             && {copier}",
            construire.join(" ")
        );
        lancer(
            docker()
                .args(["run", "--rm"])
                .arg("-v")
                .arg(montage(racine, "/src:ro"))
                .args([
                    "-v",
                    &format!("{}:/cible", volume_de_la_copie(VOL_CIBLE, racine)),
                    "-v",
                    &format!("{VOL_REGISTRE}:/usr/local/cargo/registry"),
                ])
                .args([
                    "-v",
                    &format!("{VOL_BIN}:/b"),
                    "-e",
                    "CARGO_TARGET_DIR=/cible",
                    "-e",
                    &format!("SOURCE_DATE_EPOCH={}", date_du_commit(racine)),
                    "-w",
                    "/src",
                    &image(IMAGE_RUST),
                ])
                .args(["sh", "-c", &script]),
            "compilation dans le conteneur Linux",
        )
    }
}

/// Le banc SFTP (anciennement `banc/essais/banc_ci.sh`) : un vrai OpenSSH 10, `plisur-sftp` en shell de connexion,
/// un dépôt en mode A, puis le disque du serveur examiné et le fichier déchiffré par son destinataire, hors serveur.
fn essai_sftp(essais: &Path) -> Result<usize, String> {
    etape("banc SFTP");
    for v in [VOL_CLES, VOL_SECRET, VOL_DONNEES, VOL_SORTIE] {
        recreer_volume(v)?;
    }
    let e = montage(essais, "/e:ro");
    let bin = format!("{VOL_BIN}:/b:ro");
    lancer(
        docker()
            .args(["run", "--rm", "--network", "none", "-v", &format!("{VOL_CLES}:/k"), "-v", &e, IMAGE])
            .args(["sh", "/e/generer_cles.sh"]),
        "clés d'essai",
    )?;
    let marque = format!("PLISUR-CLAIR-{}", aleatoire_hex());
    let preparer = format!(
        "chmod 0755 /k /d && /b/age_essai cle /s/cabinet_age /k/cabinet_age.pub && chmod 0644 /k/cabinet_age.pub \
         && printf 'Facture de décembre\\n%s\\n' '{marque}' > /d/facture.txt && chmod 0644 /d/facture.txt"
    );
    lancer(
        docker()
            .args([
                "run",
                "--rm",
                "--network",
                "none",
                "-v",
                &format!("{VOL_CLES}:/k"),
                "-v",
                &format!("{VOL_SECRET}:/s"),
            ])
            .args(["-v", &format!("{VOL_DONNEES}:/d"), "-v", &bin, IMAGE, "sh", "-c", &preparer]),
        "clé du destinataire et fichier à déposer",
    )?;
    let _serveur = Conteneur::lancer(&e)?;
    lancer(docker().args(["exec", SERVEUR, "sh", "/e/preparer_plisur_sftp.sh"]), "préparation des comptes")?;
    let mut c = docker();
    c.args(["run", "--rm", "--network", &format!("container:{SERVEUR}"), "--cap-drop", "ALL", "--cap-add", "CHOWN"]);
    c.args(["--cap-add", "DAC_OVERRIDE", "--cap-add", "FOWNER", "--security-opt", "no-new-privileges"]);
    c.args(["-v", &format!("{VOL_CLES}:/banc/cles:ro"), "-v", &format!("{VOL_DONNEES}:/donnees:ro"), "-v", &e]);
    c.args([IMAGE, "sh", "/e/client_plisur_sftp.sh"]);
    let mut resultats = sortie_affichee(&mut c, "client")?;
    // Copie du dépôt et de tout le disque du serveur : le conteneur n'a pas le droit de lire l'espace 0700 d'un compte.
    vers_sortie(
        docker().args(["cp", &format!("{SERVEUR}:/srv/plisur/comptes/dupont/sortie/cabinet/."), "-"]),
        "mkdir -p /r/depot && tar -x -C /r/depot",
    )?;
    vers_sortie(docker().args(["export", SERVEUR]), "cat > /r/fs.tar")?;
    let uid = sortie(docker().args(["exec", SERVEUR, "id", "-u", "dupont"]), "UID de dupont")?;
    let mut c = docker();
    c.args(["run", "--rm", "--network", "none", "-v", &format!("{VOL_SORTIE}:/r"), "-v", &e, IMAGE]);
    c.args(["sh", "/e/verifier_disque.sh", "/r/fs.tar", "/r/depot", &marque, uid.trim()]);
    resultats.push_str(&sortie_affichee(&mut c, "disque du serveur")?);
    let dechiffrer = "v() { if [ \"$2\" = 0 ]; then echo \"VERIF $1 OK $3\"; else echo \"VERIF $1 ECHEC $3\"; fi; }
C=$(find /r/depot -name '*.age' ! -name '*.manifeste.age' | head -n 1)
M=$(find /r/depot -name '*.manifeste.age' | head -n 1)
r=1; [ -n \"$C\" ] && /b/age_essai dechiffrer /s/cabinet_age \"$C\" | cmp -s - /d/facture.txt && r=0
v dechiffrement_identique \"$r\" \"le destinataire retrouve le fichier octet pour octet\"
r=1; [ -n \"$M\" ] && /b/age_essai dechiffrer /s/cabinet_age \"$M\" | grep -qx 'nom: facture.txt' && r=0
v manifeste_nom_d_origine \"$r\" \"le nom d'origine n'existe que dans le manifeste chiffré\"";
    let mut c = docker();
    c.args([
        "run",
        "--rm",
        "--network",
        "none",
        "-v",
        &format!("{VOL_SORTIE}:/r:ro"),
        "-v",
        &format!("{VOL_SECRET}:/s:ro"),
    ]);
    c.args(["-v", &format!("{VOL_DONNEES}:/d:ro"), "-v", &bin, IMAGE, "sh", "-c", dechiffrer]);
    resultats.push_str(&sortie_affichee(&mut c, "déchiffrement par le destinataire")?);
    compter(&resultats, "banc SFTP", 16)
}

/// Image du serveur (doc 19 § 6, `conteneur/`) : construite depuis les sources, puis essayée de bout en bout.
fn conteneur(racine: &Path) -> Result<(), String> {
    etape("image du banc (client) et programmes (age_essai)");
    construire_image_du_banc(racine)?;
    programmes_linux(racine)?;
    etape("image du serveur, depuis les sources");
    lancer(
        docker()
            .args(["build", "-t", IMAGE_SERVEUR, "--build-arg"])
            .arg(format!("RUST={}", image(IMAGE_RUST)))
            .arg("--build-arg")
            .arg(format!("BASE={}", image(IMAGE_DEBIAN)))
            .arg("-f")
            .arg(racine.join("conteneur").join("Dockerfile"))
            .arg(racine),
        "docker build du serveur",
    )?;
    let essais = racine.join("banc").join("essais");
    let _nettoyage = Nettoyage;
    nettoyer_conteneurs();
    sortie(docker().args(["network", "create", RESEAU]), "réseau Docker")?;
    recreer_volume(VOL_K)?;
    etape("essai de l'image");
    let mut r = String::new();
    let n = sortie(
        docker()
            .args(["run", "--rm", "--network", "none", "--entrypoint", "sh", IMAGE_SERVEUR, "-c"])
            .arg("ls /etc/ssh/ssh_host_* /etc/plisur/facteur/cle_accuses* 2> /dev/null | wc -l"),
        "contenu de l'image",
    )?;
    r.push_str(&verif("image_sans_cle", n.trim() == "0", &format!("{} clé(s) dans l'image", n.trim())));
    demarrer_serveur(SERVEUR_A, Some(&essais))?;
    let cles = sortie(
        docker()
            .args(["exec", SERVEUR_A, "sh", "-c"])
            .arg("test -s /etc/ssh/ssh_host_ed25519_key && test -s /etc/plisur/facteur/cle_accuses && echo oui"),
        "clés",
    )
    .unwrap_or_default();
    r.push_str(&verif("cles_creees_au_premier_demarrage", cles.trim() == "oui", "clé d'hôte SSH et clé des accusés"));
    let empreinte_a = empreinte(SERVEUR_A)?;
    if let Ok(env) = sortie(docker().args(["exec", SERVEUR_A, "plisur-admin", "environnement"]), "environnement") {
        noter_environnements(&format!("ENV contexte=conteneur;{}", env.trim().replace('\n', ";")));
    }
    demarrer_serveur(SERVEUR_B, None)?;
    let empreinte_b = empreinte(SERVEUR_B)?;
    let _ = docker().args(["rm", "-f", SERVEUR_B]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    r.push_str(&verif(
        "deux_serveurs_deux_cles",
        empreinte_a != empreinte_b,
        &format!("{empreinte_a} / {empreinte_b}"),
    ));
    let o = docker()
        .args(["exec", SERVEUR_A, "sh", "/e/essai_conteneur_preparer.sh"])
        .output()
        .map_err(|e| format!("préparation : {e}"))?;
    let texte = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let pret = o.status.success() && texte.contains("Landlock et seccomp appliqués");
    if !pret {
        print!("{texte}");
    }
    r.push_str(&verif("comptes_et_openssh", pret, "comptes, relation, ssh installer (essai d'enfermement compris)"));
    let mut c = docker();
    c.args(["run", "--rm", "--network", RESEAU, "-v", &format!("{VOL_K}:/k:ro")])
        .arg("-v")
        .arg(montage(&essais, "/e:ro"));
    c.args([IMAGE, "sh", "/e/essai_conteneur_client.sh"]);
    r.push_str(&sortie_affichee(&mut c, "client")?);
    // Des systèmes qui n'ont pas OpenSSH 10 : leur client ne connaît que sntrup761 (sous ses deux noms, doc 19 § 2).
    for (image, nom) in
        [(image(IMAGE_DEBIAN_12), "client_openssh_debian_12"), (image(IMAGE_UBUNTU_24), "client_openssh_ubuntu_24_04")]
    {
        let mut c = docker();
        c.args(["run", "--rm", "--network", RESEAU, "-v", &format!("{VOL_K}:/k:ro")])
            .arg("-v")
            .arg(montage(&essais, "/e:ro"));
        c.args([image.as_str(), "sh", "/e/essai_conteneur_client.sh", nom]);
        r.push_str(&sortie_affichee(&mut c, nom)?);
    }
    let mut remis = false;
    for _ in 0..100 {
        let n = sortie(
            docker()
                .args(["exec", SERVEUR_A, "sh", "-c"])
                .arg("ls /srv/plisur/comptes/cabinet/entree 2> /dev/null | grep -c '[.]age$' || true"),
            "entrée de cabinet",
        )
        .unwrap_or_default();
        if n.trim().parse::<u32>().map(|n| n >= 1).unwrap_or(false) {
            remis = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    r.push_str(&verif("remise_par_le_facteur", remis, "le facteur du conteneur a remis le dépôt à cabinet"));
    if !remis {
        println!("{}", journal_de(SERVEUR_A));
        let _ = docker().args(["exec", SERVEUR_A, "ls", "-laR", "/srv/plisur/comptes"]).status();
    }
    // Sans journal système, chaque remise sort en JSON sur la sortie du conteneur, pour le collecteur de l'hôte.
    r.push_str(&verif(
        "remise_sur_la_sortie_du_conteneur",
        attendre_journal(SERVEUR_A, "\"evenement\":\"remise\"", 1).is_ok(),
        "une ligne JSON par maillon dans docker logs",
    ));
    // Sans systemd, demarrage.sh applique les durées de conservation au premier tour, puis chaque jour.
    r.push_str(&verif(
        "conservation_dans_le_conteneur",
        attendre_journal(SERVEUR_A, "REGLAGES ", 1).is_ok(),
        "plisur-facteur conservation lancé par demarrage.sh au premier tour",
    ));
    let clair = sortie(
        docker().args(["exec", SERVEUR_A, "sh", "-c"]).arg(
            "f=$(ls /srv/plisur/comptes/cabinet/entree/*.age | grep -v manifeste | head -n 1); \
             /b/age_essai dechiffrer /k/cabinet_age \"$f\"",
        ),
        "déchiffrement",
    )
    .unwrap_or_default();
    r.push_str(&verif("dechiffrement_identique", clair == "Facture du conteneur\n", "cabinet retrouve le fichier"));
    let v = docker()
        .args(["exec", SERVEUR_A, "plisur-admin", "verifier", "--sans-fermer"])
        .output()
        .map_err(|e| format!("verifier : {e}"))?;
    let bulletin = String::from_utf8_lossy(&v.stdout).into_owned();
    let code = v.status.code().unwrap_or(-1);
    if code == 2 {
        print!("{bulletin}");
    }
    let oks = bulletin.lines().filter(|l| l.starts_with("OK")).count();
    r.push_str(&verif("verifier_sans_critique", code != 2, &format!("code {code} ; {oks} contrôles OK")));
    r.push_str(&clients_anciens(racine, &essais, &empreinte_a)?);
    // Sans CAP_FSETID, la relation doit être refusée en le disant, au lieu de créer une boîte que le facteur ne lit pas.
    recreer_volume(VOL_K2)?;
    let mut c = docker();
    c.args(["run", "--rm", "--network", "none"]);
    capacites(&mut c, &CAPACITES_SERVEUR.iter().copied().filter(|k| *k != "FSETID").collect::<Vec<_>>());
    c.args(["-v", &format!("{VOL_BIN}:/b:ro"), "-v", &format!("{VOL_K2}:/k")]).arg("-v").arg(montage(&essais, "/e:ro"));
    c.args(["--entrypoint", "sh", IMAGE_SERVEUR, "/e/essai_conteneur_preparer.sh"]);
    let o = c.output().map_err(|e| format!("essai sans FSETID : {e}"))?;
    let texte = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let refuse = !o.status.success() && texte.contains("CAP_FSETID");
    if !refuse {
        print!("{texte}");
    }
    r.push_str(&verif("sans_fsetid_relation_refusee", refuse, "boîte de relation sans setgid : refus expliqué"));
    lancer(docker().args(["restart", SERVEUR_A]).stdout(Stdio::null()), "redémarrage du serveur")?;
    attendre_journal(SERVEUR_A, "OpenSSH démarré", 2)?;
    let apres = empreinte(SERVEUR_A)?;
    r.push_str(&verif("cles_gardees_au_redemarrage", apres == empreinte_a, &apres));
    // Mise à jour de l'image (guide de l'administrateur, § 11) : l'ancien conteneur retiré, un neuf lancé sur les mêmes
    // volumes. Son /etc/passwd est celui de l'image : demarrage.sh lance migrer, qui recrée chaque compte avec l'UID de
    // son espace.
    let uids = || {
        sortie(docker().args(["exec", SERVEUR_A, "sh", "-c", "id -u dupont && id -u cabinet"]), "UID des comptes")
            .unwrap_or_default()
    };
    let avant = uids();
    lancer(docker().args(["rm", "-f", SERVEUR_A]).stdout(Stdio::null()), "retrait du conteneur")?;
    lancer_serveur(SERVEUR_A, Some(&essais), false)?;
    let apres = uids();
    let v = docker()
        .args(["exec", SERVEUR_A, "plisur-admin", "verifier", "--sans-fermer"])
        .output()
        .map_err(|e| format!("verifier : {e}"))?;
    let code = v.status.code().unwrap_or(-1);
    if code == 2 {
        print!("{}", String::from_utf8_lossy(&v.stdout));
        println!("{}", journal_de(SERVEUR_A));
    }
    let cles = empreinte(SERVEUR_A)? == empreinte_a;
    let gardes = avant.lines().count() == 2 && avant == apres && code != 2 && cles;
    r.push_str(&verif(
        "comptes_gardes_par_un_conteneur_neuf",
        gardes,
        &format!("UID {} puis {} ; verifier code {code} ; clés gardées : {cles}", avant.trim(), apres.trim())
            .replace('\n', ","),
    ));
    let mut c = docker();
    c.args(["run", "--rm", "--network", RESEAU, "-v", &format!("{VOL_K}:/k:ro")])
        .arg("-v")
        .arg(montage(&essais, "/e:ro"));
    c.args([IMAGE, "sh", "/e/essai_conteneur_client.sh", "depot_apres_conteneur_neuf"]);
    r.push_str(&sortie_affichee(&mut c, "client du conteneur neuf")?);
    compter(&r, "conteneur", 23).map(|_| ())
}

/// Le client `plisur` statique (musl), sans l'OpenSSH ni la glibc du système, sur Debian 11, Ubuntu 20.04,
/// AlmaLinux 8 et Alpine : chacun crée son identité, se fait créer un compte, vérifie bureau et lui envoie un fichier
/// ; le facteur du serveur remet ; bureau, sur Alpine, reçoit tout, vérifie et ouvre.
fn clients_anciens(racine: &Path, essais: &Path, empreinte_serveur: &str) -> Result<String, String> {
    etape("client statique (musl) sur des systèmes d'avant OpenSSH 10");
    // Mêmes réglages que les autres programmes publiés (REPRODUCTIBLE) : ce client est livré tel quel, et sans eux il
    // gardait « /usr/local/cargo » de ce conteneur (pentest du 24/12).
    let script = format!(
        "{REPRODUCTIBLE} && export DEBIAN_FRONTEND=noninteractive && apt-get update -qq > /dev/null \
         && apt-get install -y -qq --no-install-recommends musl-tools > /dev/null \
         && rustup target add {CIBLE_MUSL} > /dev/null 2>&1 \
         && cargo build --release --locked -p plisur_client --bin plisur --target {CIBLE_MUSL} \
         && cp /cible/{CIBLE_MUSL}/release/plisur /b/plisur-musl && {{ ldd /b/plisur-musl 2>&1 || true; }}"
    );
    let ldd = sortie(
        docker()
            .args(["run", "--rm"])
            .arg("-v")
            .arg(montage(racine, "/src:ro"))
            .args([
                "-v",
                &format!("{}:/cible", volume_de_la_copie(VOL_CIBLE_MUSL, racine)),
                "-v",
                &format!("{VOL_REGISTRE}:/usr/local/cargo/registry"),
            ])
            .args(["-v", &format!("{VOL_BIN}:/b"), "-e", "CARGO_TARGET_DIR=/cible", "-w", "/src"])
            .args([image(IMAGE_RUST).as_str(), "sh", "-c", &script])
            .stderr(Stdio::inherit()),
        "compilation du client statique",
    )?;
    let statique = ldd.contains("statically linked") || ldd.contains("not a dynamic executable");
    let mut r = verif("client_compile_statique", statique, ldd.trim());
    // L'identité naît sur le poste, sans aucun réseau (doc 05 § 5) : conteneur sans réseau, création de l'identité,
    // de la clé SSH et de la carte ; la fenêtre crée l'identité par la même fonction.
    let sans_reseau = sortie(
        docker().args(["run", "--rm", "--network", "none", "-v", &format!("{VOL_BIN}:/b:ro")]).args([
            image(IMAGE_ALPINE).as_str(),
            "sh",
            "-c",
            "/b/plisur-musl --dossier /tmp/i identite creer --nom Essai > /dev/null \
             && /b/plisur-musl --dossier /tmp/i identite cle-ssh > /dev/null \
             && head -1 /tmp/i/identite.txt && /b/plisur-musl --dossier /tmp/i identite carte | head -1",
        ]),
        "identité réseau coupé",
    )
    .unwrap_or_default();
    r.push_str(&verif(
        "identite_nee_reseau_coupe",
        sans_reseau.lines().eq(["plisur-identite v1", "plisur-carte v1"]),
        "conteneur sans réseau : identité, clé SSH et carte créées",
    ));
    recreer_volume(VOL_POSTES)?;
    let ip = sortie(
        docker().args(["inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", SERVEUR_A]),
        "adresse du serveur",
    )?
    .trim()
    .to_owned();
    let poste = |image: &str, args: &[&str]| -> Command {
        let mut c = docker();
        c.args([
            "run",
            "--rm",
            "--network",
            RESEAU,
            "-v",
            &format!("{VOL_POSTES}:/p"),
            "-v",
            &format!("{VOL_BIN}:/b:ro"),
        ])
        .arg("-v")
        .arg(montage(essais, "/e:ro"))
        .args([image, "sh", "/e/essai_conteneur_plisur.sh"])
        .args(args);
        c
    };
    // Un compte créé par l'administrateur avec la clé SSH née sur le poste (et ses clés age pour bureau).
    let compte = |nom: &str, options: &[&str]| -> Result<(), String> {
        for f in ["cle_ssh.pub", "age.pub"] {
            let contenu = sortie(
                docker()
                    .args(["run", "--rm", "--network", "none", "-v", &format!("{VOL_POSTES}:/p:ro"), IMAGE, "cat"])
                    .arg(format!("/p/{nom}/{f}")),
                "lecture du poste",
            )?;
            ecrire_dans_le_serveur(&format!("/tmp/{nom}_{f}"), &contenu)?;
        }
        let cle = format!("/tmp/{nom}_cle_ssh.pub");
        sortie(
            docker().args(["exec", SERVEUR_A, "plisur-admin", "compte", "creer", nom, "--cle-ssh", &cle]).args(options),
            &format!("compte {nom}"),
        )
        .map(|_| ())
    };
    let bureau_age = "/tmp/bureau_age.pub";
    lancer(&mut poste(&image(IMAGE_ALPINE), &["poste", "bureau"]), "poste de bureau")?;
    compte("bureau", &["--reception", "--destinataires", bureau_age])?;
    let systemes = [
        (image(IMAGE_DEBIAN_11), "expdebian11"),
        (image(IMAGE_UBUNTU_20), "expubuntu2004"),
        (image(IMAGE_ALMA_8), "expalma8"),
        (image(IMAGE_ALPINE), "expalpine"),
    ];
    for (img, nom) in &systemes {
        lancer(&mut poste(img, &["poste", nom]), &format!("poste {nom}"))?;
        compte(nom, &["--plisur"])?;
        sortie(docker().args(["exec", SERVEUR_A, "plisur-admin", "relation", "ajouter", nom, "bureau"]), "relation")?;
    }
    let noms: Vec<&str> = systemes.iter().map(|(_, n)| *n).collect();
    let mut verifier = vec!["verifier_contacts", "bureau"];
    verifier.extend(&noms);
    lancer(&mut poste(&image(IMAGE_ALPINE), &verifier), "bureau vérifie ses correspondants")?;
    for (img, nom) in &systemes {
        lancer(&mut poste(img, &["verifier_contacts", nom, "bureau"]), &format!("{nom} vérifie bureau"))?;
        r.push_str(&sortie_affichee(&mut poste(img, &["envoyer", nom, &ip, empreinte_serveur]), nom)?);
    }
    // Le facteur du conteneur remet : un morceau et un manifeste par envoi.
    let attendus = systemes.len().saturating_mul(2);
    for _ in 0..120 {
        let n = sortie(
            docker().args(["exec", SERVEUR_A, "sh", "-c"]).arg(
                "ls /srv/plisur/comptes/bureau/entree 2> /dev/null | grep -v manifeste | grep -c '[.]age$' || true",
            ),
            "entrée de bureau",
        )
        .unwrap_or_default();
        if n.trim().parse::<usize>().map(|n| n >= attendus).unwrap_or(false) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let mut recevoir = vec!["recevoir", ip.as_str(), empreinte_serveur];
    recevoir.extend(&noms);
    r.push_str(&sortie_affichee(&mut poste(&image(IMAGE_ALPINE), &recevoir), "bureau reçoit")?);
    Ok(r)
}

/// Écrit `contenu` dans `chemin` à l'intérieur du serveur en conteneur (par l'entrée standard de `docker exec`).
fn ecrire_dans_le_serveur(chemin: &str, contenu: &str) -> Result<(), String> {
    let mut enfant = docker()
        .args(["exec", "-i", SERVEUR_A, "sh", "-c", &format!("umask 022 && cat > {chemin}")])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("{chemin} : {e}"))?;
    if let Some(mut entree) = enfant.stdin.take() {
        entree.write_all(contenu.as_bytes()).map_err(|e| format!("{chemin} : {e}"))?;
    }
    let s = enfant.wait().map_err(|e| format!("{chemin} : {e}"))?;
    if s.success() { Ok(()) } else { Err(format!("{chemin} : écriture dans le serveur refusée ({s})")) }
}

/// Toutes les capacités retirées, sauf `garder` ; jamais de nouveaux privilèges.
fn capacites(c: &mut Command, garder: &[&str]) {
    c.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
    for cap in garder {
        c.args(["--cap-add", cap]);
    }
}

/// Les paquets (doc 19 § 6) : le .deb et le .rpm construits dans des conteneurs à partir des mêmes programmes, puis
/// installés et essayés sur des systèmes propres (installation, mise en service, dépôt, remise, retrait sans perte).
fn paquets(racine: &Path) -> Result<(), String> {
    etape("image du banc et programmes Linux");
    construire_image_du_banc(racine)?;
    programmes_linux(racine)?;
    recreer_volume(VOL_PAQUETS)?;
    let source = montage(racine, "/src:ro");
    let volumes = [format!("{VOL_BIN}:/b:ro"), format!("{VOL_PAQUETS}:/p")];
    etape("paquet Debian");
    lancer(
        docker()
            .args(["run", "--rm", "-v", &volumes[0], "-v", &volumes[1], "-v", &source, &image(IMAGE_DEBIAN), "sh", "-c"])
            .arg("apt-get update -qq > /dev/null && apt-get install -y -qq binutils > /dev/null && sh /src/paquet/construire.sh /b /p"),
        "construction du .deb",
    )?;
    etape("paquet RPM");
    lancer(
        docker()
            .args(["run", "--rm", "-v", &volumes[0], "-v", &volumes[1], "-v", &source, &image(IMAGE_FEDORA)])
            .args(["sh", "/src/paquet/construire_rpm.sh", "/b", "/p"]),
        "construction du .rpm",
    )?;
    let essais = racine.join("banc").join("essais");
    let mut total = 0usize;
    for (systeme, nom) in [(IMAGE_DEBIAN, "Debian 13"), (IMAGE_UBUNTU_26, "Ubuntu 26.04"), (IMAGE_FEDORA, "Fedora 43")]
    {
        etape(&format!("essai du paquet sur {nom}"));
        let mut c = docker();
        c.args(["run", "--rm", "-v", &format!("{VOL_PAQUETS}:/p:ro"), "-v", &format!("{VOL_BIN}:/b:ro")]);
        c.arg("-v").arg(montage(&essais, "/e:ro")).args([image(systeme).as_str(), "sh", "/e/essai_paquet.sh"]);
        let texte = sortie_affichee(&mut c, nom)?;
        total = total.saturating_add(compter(&texte, nom, 17)?);
    }
    println!("\npaquets : {total} vérifications réussies, 51 attendues");
    if total != 51 {
        return Err(format!("paquets : {total} sur 51"));
    }
    sortir_paquets(racine)
}

/// Copie les paquets essayés, et leurs empreintes, du volume Docker vers `paquets/` dans le dossier de compilation.
fn sortir_paquets(racine: &Path) -> Result<(), String> {
    let volume = format!("{VOL_PAQUETS}:/p");
    lancer(
        docker().args(["run", "--rm", "--network", "none", "-v", &volume, IMAGE, "sh", "-c"]).arg(
            "cd /p && rm -f SHA256SUMS && sha256sum *.deb *.rpm > /tmp/s && mv /tmp/s SHA256SUMS && chmod 0644 SHA256SUMS",
        ),
        "empreintes des paquets",
    )?;
    let cible = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| racine.join("target"), |d| racine.join(d));
    let dossier = cible.join("paquets");
    // Rien que les paquets de cette construction : ceux d'avant ne sont plus dans SHA256SUMS.
    if dossier.exists() {
        std::fs::remove_dir_all(&dossier).map_err(|e| format!("{} : {e}", dossier.display()))?;
    }
    std::fs::create_dir_all(&dossier).map_err(|e| format!("{} : {e}", dossier.display()))?;
    // `docker cp` lit un volume par un conteneur jamais lancé : les fichiers arrivent au nom de qui lance la commande.
    let id = sortie(docker().args(["create", "-v", &volume, IMAGE]), "conteneur de copie")?;
    let id = id.trim();
    let copie = lancer(docker().args(["cp", "-q", &format!("{id}:/p/.")]).arg(&dossier), "copie des paquets");
    let _ = docker().args(["rm", id]).stdout(Stdio::null()).status();
    copie?;
    println!("\npaquets copiés dans {}", dossier.display());
    for e in std::fs::read_dir(&dossier).map_err(|e| format!("{} : {e}", dossier.display()))?.flatten() {
        println!("  {}", e.file_name().to_string_lossy());
    }
    Ok(())
}

/// Lance un serveur depuis l'image, avec ses volumes neufs ; `essais` ajoute de quoi l'essayer (jamais en vrai).
fn demarrer_serveur(nom: &str, essais: Option<&Path>) -> Result<(), String> {
    lancer_serveur(nom, essais, true)
}

/// Lance le serveur `nom`, sur des volumes neufs ou sur ceux qu'a laissés un conteneur retiré (`neufs` faux).
fn lancer_serveur(nom: &str, essais: Option<&Path>, neufs: bool) -> Result<(), String> {
    let mut c = docker();
    c.args(["run", "-d", "--name", nom, "--network", RESEAU]);
    capacites(&mut c, &CAPACITES_SERVEUR);
    for (v, d) in DOSSIERS_SERVEUR {
        let volume = format!("{nom}_{v}");
        if neufs {
            recreer_volume(&volume)?;
        }
        c.args(["-v", &format!("{volume}:{d}")]);
    }
    if let Some(essais) = essais {
        c.args(["--network-alias", "plisur", "-v", &format!("{VOL_BIN}:/b:ro"), "-v", &format!("{VOL_K}:/k")]);
        c.arg("-v").arg(montage(essais, "/e:ro"));
    }
    c.arg(IMAGE_SERVEUR);
    sortie(&mut c, nom)?;
    attendre_journal(nom, "OpenSSH démarré", 1)
}

fn attendre_journal(nom: &str, motif: &str, fois: usize) -> Result<(), String> {
    for _ in 0..90 {
        if journal_de(nom).matches(motif).count() >= fois {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    println!("{}", journal_de(nom));
    Err(format!("{nom} : « {motif} » attendu dans le journal"))
}

fn empreinte(nom: &str) -> Result<String, String> {
    let s =
        sortie(docker().args(["exec", nom, "ssh-keygen", "-lf", "/etc/ssh/ssh_host_ed25519_key.pub"]), "empreinte")?;
    s.split_whitespace().nth(1).map(str::to_owned).ok_or_else(|| format!("{nom} : empreinte illisible"))
}

fn verif(nom: &str, ok: bool, detail: &str) -> String {
    let ligne = format!("VERIF {nom} {} {detail}\n", if ok { "OK" } else { "ECHEC" });
    print!("{ligne}");
    ligne
}

/// Retire les conteneurs, le réseau et les volumes de l'essai de l'image, même après une erreur.
struct Nettoyage;

impl Drop for Nettoyage {
    fn drop(&mut self) {
        nettoyer_conteneurs();
    }
}

fn nettoyer_conteneurs() {
    let silence = |c: &mut Command| {
        let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status();
    };
    silence(docker().args(["rm", "-f", SERVEUR_A, SERVEUR_B]));
    silence(docker().args(["network", "rm", RESEAU]));
    for nom in [SERVEUR_A, SERVEUR_B] {
        for (v, _) in DOSSIERS_SERVEUR {
            silence(docker().args(["volume", "rm", "-f", &format!("{nom}_{v}")]));
        }
    }
    silence(docker().args(["volume", "rm", "-f", VOL_K, VOL_K2, VOL_POSTES]));
}

fn journal_de(nom: &str) -> String {
    docker()
        .args(["logs", nom])
        .output()
        .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default()
}

/// Le serveur du banc ; retiré quand il sort de portée, même après une erreur.
struct Conteneur;

impl Conteneur {
    fn lancer(essais: &str) -> Result<Self, String> {
        retirer_serveur();
        let mut c = docker();
        c.args(["run", "-d", "--name", SERVEUR, "--cap-drop", "ALL"]);
        for cap in ["CHOWN", "SETUID", "SETGID", "SYS_CHROOT", "NET_BIND_SERVICE", "KILL", "AUDIT_WRITE"] {
            c.args(["--cap-add", cap]);
        }
        c.args(["--security-opt", "no-new-privileges", "--pids-limit", "256", "--memory", "256m"]);
        c.args(["-v", &format!("{VOL_CLES}:/banc/cles:ro"), "-v", essais]);
        c.args(["-v", &format!("{VOL_BIN}:/usr/libexec/plisur:ro"), IMAGE]);
        sortie(&mut c, "serveur du banc")?;
        let serveur = Conteneur;
        for _ in 0..30 {
            let journal = journal_serveur();
            if journal.contains("commande forcée") {
                for l in journal.lines().filter(|l| l.starts_with("banc:")) {
                    println!("{l}");
                }
                if journal.contains("commande forcée « /usr/libexec/plisur/plisur-sftp »") {
                    return Ok(serveur);
                }
                return Err("le serveur du banc n'a pas plisur-sftp en commande forcée".into());
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        println!("{}", journal_serveur());
        Err("le serveur du banc n'a pas démarré en 30 secondes".into())
    }
}

impl Drop for Conteneur {
    fn drop(&mut self) {
        retirer_serveur();
    }
}

fn retirer_serveur() {
    let _ = docker().args(["rm", "-f", SERVEUR]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

fn journal_serveur() -> String {
    docker()
        .args(["logs", SERVEUR])
        .output()
        .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_default()
}

/// Envoie la sortie de `source` (un flux tar ou une archive) dans le volume de sortie, par `commande`.
fn vers_sortie(source: &mut Command, commande: &str) -> Result<(), String> {
    let mut producteur = source.stdout(Stdio::piped()).spawn().map_err(|e| format!("docker : {e}"))?;
    let flux = producteur.stdout.take().ok_or("docker : pas de sortie")?;
    let statut = docker()
        .args([
            "run",
            "--rm",
            "-i",
            "--network",
            "none",
            "-v",
            &format!("{VOL_SORTIE}:/r"),
            IMAGE,
            "sh",
            "-c",
            commande,
        ])
        .stdin(Stdio::from(flux))
        .status()
        .map_err(|e| format!("docker : {e}"))?;
    let fin = producteur.wait().map_err(|e| format!("docker : {e}"))?;
    if statut.success() && fin.success() { Ok(()) } else { Err(format!("copie vers la sortie : {commande}")) }
}

fn compter(texte: &str, nom: &str, attendues: usize) -> Result<usize, String> {
    noter_environnements(texte);
    let verifs = texte.lines().filter(|l| l.starts_with("VERIF "));
    let ok = verifs.clone().filter(|l| l.contains(" OK")).count();
    let ko = verifs.filter(|l| l.contains(" ECHEC")).count();
    println!("{nom} : {ok} réussies, {ko} en échec, {attendues} attendues");
    if ko == 0 && ok == attendues { Ok(ok) } else { Err(format!("{nom} : {ok} réussies, {ko} en échec")) }
}

fn recreer_volume(nom: &str) -> Result<(), String> {
    let _ = docker().args(["volume", "rm", "-f", nom]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    sortie(docker().args(["volume", "create", nom]), "volume Docker").map(|_| ())
}

/// Volume de compilation propre à cette copie de travail. Cargo juge la fraîcheur à la date des fichiers : deux copies
/// montées au même endroit (`/src`) dans un même volume se relisaient leurs objets (24/12, une chaîne a lancé les essais
/// d'une autre branche). Empreinte FNV-1a du chemin : stable d'une version de Rust à l'autre, sans dépendance.
fn volume_de_la_copie(base: &str, racine: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for o in racine.to_string_lossy().as_bytes() {
        h ^= u64::from(*o);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{base}_{h:016x}")
}

/// La date du dernier commit, en secondes (SOURCE_DATE_EPOCH d'une construction reproductible) ; 0 sans git.
fn date_du_commit(racine: &Path) -> String {
    sortie(Command::new("git").arg("-C").arg(racine).args(["log", "-1", "--format=%ct"]), "date du commit")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_else(|| "0".to_owned())
}

/// Un montage `chemin:cible` ; Docker comprend aussi les chemins Windows (`C:\…`).
fn montage(chemin: &Path, cible: &str) -> String {
    format!("{}:{cible}", chemin.display())
}

/// 128 bits pour la marque du clair déposé : assez pour ne pas la trouver par hasard sur le disque.
fn aleatoire_hex() -> String {
    use std::hash::{BuildHasher, Hasher};
    let maintenant =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let mut s = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(maintenant);
        h.write_u32(std::process::id());
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

/// Sous Linux, le client graphique (Slint) lie fontconfig à la compilation : il faut son paquet de développement. Sur
/// une machine de GitHub Actions, dont l'image ne l'a pas, il est installé ici ; ailleurs, la commande à lancer est dite.
fn prerequis_linux() -> Result<(), String> {
    if reussit(Command::new("pkg-config").args(["--exists", "fontconfig"])) {
        return Ok(());
    }
    if std::env::var_os("GITHUB_ACTIONS").is_some_and(|v| v == "true") {
        etape("fontconfig pour le client graphique (machine de l'intégration continue)");
        lancer(Command::new("sudo").args(["apt-get", "update", "-qq"]), "apt-get update")?;
        return lancer(
            Command::new("sudo").args(["apt-get", "install", "-y", "-qq", "libfontconfig1-dev"]),
            "apt-get install libfontconfig1-dev",
        );
    }
    Err("le client graphique demande fontconfig pour compiler : sudo apt install pkg-config libfontconfig1-dev \
         (Debian, Ubuntu), sudo dnf install fontconfig-devel (Fedora), sudo apk add fontconfig-dev (Alpine)"
        .into())
}

fn etape(nom: &str) {
    println!("\n== {nom}");
    let _ = std::io::stdout().flush();
}

fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn docker() -> Command {
    Command::new("docker")
}

/// Pourquoi Docker ne répond pas. Sous WSL, `docker` peut exister sans moteur joignable alors que Docker Desktop
/// tourne sous Windows : la distribution n'est pas reliée à Docker Desktop. Le dire, avec les deux façons d'en sortir,
/// plutôt que « absent ou arrêté ».
fn docker_injoignable() -> String {
    let wsl = cfg!(target_os = "linux") && std::env::var_os("WSL_DISTRO_NAME").is_some();
    if wsl && reussit(Command::new("docker.exe").arg("version")) {
        "Docker Desktop répond sous Windows, mais pas dans cette distribution WSL : activez pour elle l'intégration WSL \
         de Docker Desktop (dans ses réglages : WSL integration), ou lancez cargo xtask depuis Windows"
            .to_owned()
    } else {
        "Docker ne répond pas (docker version) : absent, arrêté, ou moteur en veille qui ne se réveille pas".to_owned()
    }
}

/// Arrête avant tout travail si Docker ne répond pas, avec la raison.
fn docker_pret() -> Result<(), String> {
    if reussit(docker().arg("version")) { Ok(()) } else { Err(docker_injoignable()) }
}

fn reussit(c: &mut Command) -> bool {
    c.stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn lancer(c: &mut Command, quoi: &str) -> Result<(), String> {
    let s = c.status().map_err(|e| format!("{quoi} : impossible de lancer ({e})"))?;
    if s.success() { Ok(()) } else { Err(format!("{quoi} a échoué ({s})")) }
}

fn sortie(c: &mut Command, quoi: &str) -> Result<String, String> {
    let o = c.output().map_err(|e| format!("{quoi} : impossible de lancer ({e})"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!("{quoi} a échoué : {}", String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// Lance, affiche la sortie, et la rend pour le compte des `VERIF` (le code de sortie des essais ne compte pas :
/// seules comptent les vérifications attendues, comme dans l'intégration continue).
fn sortie_affichee(c: &mut Command, quoi: &str) -> Result<String, String> {
    let o = c.stderr(Stdio::inherit()).output().map_err(|e| format!("{quoi} : impossible de lancer ({e})"))?;
    let texte = String::from_utf8_lossy(&o.stdout).into_owned();
    print!("{texte}");
    Ok(texte)
}

/// L'image à utiliser : épinglée par empreinte, ou la dernière de son étiquette avec `--dernieres`.
fn image(epinglee: &str) -> String {
    if DERNIERES.get().copied().unwrap_or(false) {
        epinglee.split('@').next().unwrap_or(epinglee).to_owned()
    } else {
        epinglee.to_owned()
    }
}

/// Image du banc, sur la Debian épinglée (ou la dernière Debian 13 avec `--dernieres`).
fn construire_image_du_banc(racine: &Path) -> Result<(), String> {
    docker_pret()?;
    lancer(
        docker()
            .args(["build", "-q", "-t", IMAGE, "--build-arg"])
            .arg(format!("BASE={}", image(IMAGE_DEBIAN)))
            .arg(racine.join("banc").join("image")),
        "docker build",
    )
}

/// Dossier des environnements mesurés par les essais (hors dépôt) : un fichier par contexte et distribution.
fn dossier_versions() -> PathBuf {
    racine().join("banc").join("resultats").join("versions")
}

/// Garde les lignes `ENV contexte=…;distribution=…;…` écrites par les essais (doc 19 § 7), datées du jour.
fn noter_environnements(texte: &str) {
    for ligne in texte.lines().filter_map(|l| l.strip_prefix("ENV ")) {
        let champs: Vec<(&str, &str)> = ligne.split(';').filter_map(|c| c.split_once('=')).collect();
        let valeur = |cle: &str| champs.iter().find(|(c, _)| *c == cle).map(|(_, v)| v.trim()).unwrap_or("");
        if valeur("contexte").is_empty() || valeur("distribution").is_empty() {
            eprintln!("environnement incomplet, ignoré : {ligne}");
            continue;
        }
        let nom: String = format!("{}_{}", valeur("contexte"), valeur("distribution"))
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' })
            .collect();
        let d = dossier_versions();
        let contenu = format!("date={};{}\n", date_du_jour(), ligne.trim().trim_end_matches(';'));
        if std::fs::create_dir_all(&d).and_then(|()| std::fs::write(d.join(format!("{nom}.txt")), contenu)).is_err() {
            eprintln!("environnement non gardé : {ligne}");
        }
    }
}

/// Date du jour (UTC), `AAAA-MM-JJ`, sans dépendance (jours civils de H. Hinnant).
fn date_du_jour() -> String {
    let secondes = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    date_civile(secondes).unwrap_or_else(|| "?".to_owned())
}

/// `cargo xtask security-txt <contact> <politique> <adresse canonique> <fichier>` : le `security.txt` du site
/// (RFC 9116, doc 20), à servir en `https://<site>/.well-known/security.txt`. Il expire dans 364 jours (la RFC veut
/// moins d'un an) : le régénérer à chaque publication du site. Contact : le signalement privé du dépôt (`https://…`)
/// ou une adresse (`mailto:…`).
fn security_txt(args: &[String]) -> Result<(), String> {
    let [contact, politique, canonique, fichier] = args else {
        return Err("usage : cargo xtask security-txt <contact> <politique> <adresse canonique> <fichier>".to_owned());
    };
    let maintenant =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let texte = texte_security_txt(contact, politique, canonique, maintenant)?;
    std::fs::write(fichier, texte).map_err(|e| format!("{fichier} : {e}"))?;
    println!("security.txt écrit dans {fichier}");
    Ok(())
}

/// Le texte du `security.txt`, adresses contrôlées : HTTPS seulement (ou `mailto:` pour le contact), une seule ligne
/// chacune, l'adresse canonique à sa place.
fn texte_security_txt(contact: &str, politique: &str, canonique: &str, maintenant: u64) -> Result<String, String> {
    let propre = |u: &str| !u.is_empty() && !u.chars().any(|c| c.is_control() || c.is_whitespace());
    if !propre(contact) || !(contact.starts_with("https://") || contact.starts_with("mailto:")) {
        return Err(format!("contact refusé : {contact:?} (https://… ou mailto:…)"));
    }
    if !propre(politique) || !politique.starts_with("https://") {
        return Err(format!("politique refusée : {politique:?} (https://…)"));
    }
    if !propre(canonique) || !canonique.starts_with("https://") || !canonique.ends_with("/.well-known/security.txt") {
        return Err(format!("adresse canonique refusée : {canonique:?} (https://…/.well-known/security.txt)"));
    }
    let expire = maintenant
        .checked_add(31_449_600) /* 364 jours */
        .and_then(date_civile)
        .ok_or("date d'expiration incalculable")?;
    Ok(format!(
        "# Plisur : signaler une faille de sécurité, en privé. / Plisur: report a security vulnerability, privately.\n\
         Contact: {contact}\nExpires: {expire}T00:00:00.000Z\nPreferred-Languages: fr, en\nPolicy: {politique}\n\
         Canonical: {canonique}\n"
    ))
}

fn date_civile(secondes: u64) -> Option<String> {
    let z = secondes.checked_div(86_400)?.checked_add(719_468)?;
    let ere = z.checked_div(146_097)?;
    let jour_ere = z.checked_sub(ere.checked_mul(146_097)?)?;
    let annee_ere = jour_ere
        .checked_sub(jour_ere.checked_div(1_460)?)?
        .checked_add(jour_ere.checked_div(36_524)?)?
        .checked_sub(jour_ere.checked_div(146_096)?)?
        .checked_div(365)?;
    let debut_annee =
        annee_ere.checked_mul(365)?.checked_add(annee_ere.checked_div(4)?)?.checked_sub(annee_ere.checked_div(100)?)?;
    let jour_annee = jour_ere.checked_sub(debut_annee)?;
    let mois_mars = jour_annee.checked_mul(5)?.checked_add(2)?.checked_div(153)?;
    let jour = jour_annee.checked_sub(mois_mars.checked_mul(153)?.checked_add(2)?.checked_div(5)?)?.checked_add(1)?;
    let mois = if mois_mars < 10 { mois_mars.checked_add(3)? } else { mois_mars.checked_sub(9)? };
    let mut annee = annee_ere.checked_add(ere.checked_mul(400)?)?;
    if mois <= 2 {
        annee = annee.checked_add(1)?;
    }
    Some(format!("{annee:04}-{mois:02}-{jour:02}"))
}

/// En-tête de `docs/versions_essayees.md`, réécrit à chaque fois.
const ENTETE_VERSIONS: &str = "# Versions essayées

Produit par le banc (doc 19 § 7) : chaque essai de bout en bout écrit l'environnement où il a tourné, et
`cargo xtask versions` reporte ici la dernière mesure de chacun. Ne pas modifier à la main. Ce tableau est livré dans
`plisur-admin` : `verifier` compare le serveur à ces lignes et signale, en avertissement, ce qui n'a jamais été
essayé (distribution, OpenSSH, glibc, niveau de Landlock). Le noyau est noté, pas comparé : c'est le niveau de
Landlock qui compte.

Le noyau des essais en conteneur est celui de la machine qui les lance (Windows 11 avec WSL 2, ou l'intégration
continue) ; la ligne `machine` est une vraie machine virtuelle (Hyper-V, `banc/machine.ps1`).

| Contexte | Distribution | Noyau | OpenSSH | glibc | Landlock | Essayé le |
|---|---|---|---|---|---|---|
";

/// Colonnes du tableau, dans l'ordre (sans la date).
const COLONNES: [&str; 6] = ["contexte", "distribution", "noyau", "openssh", "glibc", "landlock"];

/// `cargo xtask versions` : reporte les mesures de `banc/resultats/versions/` dans `docs/versions_essayees.md`. Une
/// ligne par contexte et distribution ; la dernière mesure remplace la précédente ; les autres lignes restent.
fn versions(racine: &Path) -> Result<(), String> {
    let fichier = racine.join("docs").join("versions_essayees.md");
    let existant = std::fs::read_to_string(&fichier).unwrap_or_default();
    let mut lignes: Vec<Vec<String>> = existant
        .lines()
        .filter_map(|l| {
            let c: Vec<String> =
                l.trim().strip_prefix('|')?.strip_suffix('|')?.split('|').map(|x| x.trim().to_owned()).collect();
            (c.len() == 7 && c.first().is_some_and(|x| x != "Contexte" && !x.starts_with("---"))).then_some(c)
        })
        .collect();
    let mut mesures: Vec<PathBuf> = std::fs::read_dir(dossier_versions())
        .map(|e| e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect())
        .unwrap_or_default();
    mesures.sort();
    if mesures.is_empty() {
        return Err("aucune mesure dans banc/resultats/versions : lancer d'abord banc, conteneur ou paquets".to_owned());
    }
    for m in &mesures {
        let texte = std::fs::read_to_string(m).map_err(|e| format!("{} : {e}", m.display()))?;
        let champs: Vec<(&str, &str)> = texte.trim().split(';').filter_map(|c| c.split_once('=')).collect();
        let valeur = |cle: &str| {
            champs.iter().find(|(c, _)| *c == cle).map(|(_, v)| v.trim().replace('|', "/")).unwrap_or_default()
        };
        let mut ligne: Vec<String> = COLONNES.iter().map(|c| valeur(c)).collect();
        ligne.push(valeur("date"));
        lignes.retain(|l| l.get(..2) != ligne.get(..2));
        lignes.push(ligne);
    }
    lignes.sort();
    let mut texte = ENTETE_VERSIONS.to_owned();
    for l in &lignes {
        texte.push_str(&format!("| {} |\n", l.join(" | ")));
    }
    std::fs::write(&fichier, &texte).map_err(|e| format!("{} : {e}", fichier.display()))?;
    print!("{texte}");
    println!("\n{} mesure(s) reportée(s) dans {}", mesures.len(), fichier.display());
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn security_txt_conforme() {
        let t = texte_security_txt(
            "https://github.com/exemple/plisur/security/advisories/new",
            "https://github.com/exemple/plisur/blob/main/SECURITY.md",
            "https://plisur.exemple.fr/.well-known/security.txt",
            1_797_984_000,
        );
        assert!(t.is_ok(), "{t:?}");
        let t = t.unwrap_or_default();
        assert!(t.contains("\nExpires: 2027-12-22T00:00:00.000Z\n"), "{t}");
        for champ in ["Contact: https://", "Preferred-Languages: fr, en", "Policy: https://", "Canonical: https://"] {
            assert!(t.contains(champ), "{champ}");
        }
        let site = "https://plisur.exemple.fr/.well-known/security.txt";
        assert!(texte_security_txt("http://x", "https://p", site, 0).is_err());
        assert!(texte_security_txt("https://x\nContact: https://y", "https://p", site, 0).is_err());
        assert!(
            texte_security_txt("mailto:securite@exemple.fr", "https://p", "https://plisur.exemple.fr/", 0).is_err()
        );
    }

    #[test]
    fn dates_civiles() {
        assert_eq!(date_civile(0).unwrap(), "1970-01-01");
        assert_eq!(date_civile(1_797_897_600).unwrap(), "2026-12-22");
        assert_eq!(date_civile(951_782_400).unwrap(), "2000-02-29");
    }

    #[test]
    fn image_epinglee_par_defaut() {
        assert_eq!(image(IMAGE_FEDORA), IMAGE_FEDORA);
        assert!(IMAGE_FEDORA.split_once('@').is_some_and(|(e, d)| e == "fedora:43" && d.starts_with("sha256:")));
    }
}
