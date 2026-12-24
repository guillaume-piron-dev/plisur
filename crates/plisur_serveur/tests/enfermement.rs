//! Enfermement réel par le noyau (EXG-01, EXG-05, contrôle 6 du doc 10).
//!
//! Landlock seul se teste dans un fil dédié. L'enfermement complet (Landlock puis seccomp) se teste dans un processus
//! enfant : ce binaire de test se relance lui-même sur `enfant_enferme`, qui s'enferme pour de bon puis fait ce que
//! dit `PLISUR_ESSAI_ROLE` ; seccomp tue le processus entier (`SIGSYS`) à la première violation.
//!
//! Linux seulement, comme le crate essayé.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use plisur_serveur::enfermement::{Enfermement, enfermer, landlock};
use std::io::ErrorKind;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

const ROLE: &str = "PLISUR_ESSAI_ROLE";

/// Un espace de compte, celui d'un autre compte et une configuration, dans un dossier temporaire.
fn decor() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let espace = d.path().join("comptes/dupont");
    let autre = d.path().join("comptes/cabinet");
    let config = d.path().join("etc/plisur");
    for dossier in [&espace, &autre, &config] {
        std::fs::create_dir_all(dossier).unwrap();
    }
    std::fs::write(config.join("relations.txt"), b"cabinet\n").unwrap();
    std::fs::write(autre.join("recu.age"), b"chiffre de cabinet").unwrap();
    (d, espace, autre, config)
}

#[test]
fn landlock_refuse_tout_hors_de_l_espace_et_de_la_configuration() {
    let (_d, espace, autre, config) = decor();
    let (e, a, c) = (espace.clone(), autre.clone(), config.clone());
    let resultats = std::thread::spawn(move || {
        let niveau = landlock(&e, &c).expect("Landlock doit être disponible sur ce noyau");
        let ecrire_espace = std::fs::write(e.join("sortie.age"), b"x").map_err(|x| x.kind());
        let renommer_espace = std::fs::rename(e.join("sortie.age"), e.join("final.age")).map_err(|x| x.kind());
        let lire_config = std::fs::read(c.join("relations.txt")).map(|_| ()).map_err(|x| x.kind());
        let ecrire_config = std::fs::write(c.join("relations.txt"), b"pirate\n").map_err(|x| x.kind());
        let lire_autre = std::fs::read(a.join("recu.age")).map(|_| ()).map_err(|x| x.kind());
        let lire_passwd = std::fs::read("/etc/passwd").map(|_| ()).map_err(|x| x.kind());
        let tcp = std::net::TcpStream::connect("127.0.0.1:9").map(|_| ()).map_err(|x| x.kind());
        (niveau, ecrire_espace, renommer_espace, lire_config, ecrire_config, lire_autre, lire_passwd, tcp)
    })
    .join()
    .unwrap();
    let (niveau, ecrire_espace, renommer_espace, lire_config, ecrire_config, lire_autre, lire_passwd, tcp) = resultats;
    assert_eq!(ecrire_espace, Ok(()), "écrire dans son espace");
    assert_eq!(renommer_espace, Ok(()), "renommer dans son espace (fin d'un dépôt)");
    assert_eq!(lire_config, Ok(()), "lire la configuration");
    assert_eq!(ecrire_config, Err(ErrorKind::PermissionDenied), "configuration en lecture seule");
    assert_eq!(lire_autre, Err(ErrorKind::PermissionDenied), "espace d'un autre compte");
    assert_eq!(lire_passwd, Err(ErrorKind::PermissionDenied), "reste du système");
    if niveau == Enfermement::Complet {
        assert_eq!(tcp, Err(ErrorKind::PermissionDenied), "réseau TCP refusé par le noyau");
    }
    // Le fil du test, lui, n'a pas été enfermé.
    assert!(std::fs::read(autre.join("recu.age")).is_ok());
}

/// Relecture du 23/12, M2 : dans son espace, un compte ne crée ni lien symbolique, ni dossier, ni socket, et ne
/// déplace, ne remplace ni n'efface ses boîtes. Root (`relation ajouter`, `migrer`) et le facteur n'y trouvent donc
/// aucun lien posé par un `plisur-sftp` détourné. Le travail ordinaire, lui, continue : déposer, effacer un fichier.
#[test]
fn landlock_ni_lien_ni_dossier_ni_boite_deplacee() {
    let (_d, espace, _autre, config) = decor();
    for boite in ["sortie", "entree"] {
        std::fs::create_dir(espace.join(boite)).unwrap();
    }
    std::fs::write(espace.join("sortie/a.age"), b"x").unwrap();
    let (e, c) = (espace.clone(), config.clone());
    let (niveau, refus, ordinaire) = std::thread::spawn(move || {
        let niveau = landlock(&e, &c).expect("Landlock doit être disponible sur ce noyau");
        let k = |r: std::io::Result<()>| r.map_err(|x| x.raw_os_error());
        let refus = [
            ("lien symbolique", k(std::os::unix::fs::symlink("/etc/shadow", e.join("sortie/vers_root")))),
            ("dossier", k(std::fs::create_dir(e.join("neuf")))),
            ("socket", k(std::os::unix::net::UnixListener::bind(e.join("sortie/s")).map(|_| ()))),
            ("boîte renommée", k(std::fs::rename(e.join("sortie"), e.join("ailleurs")))),
            ("boîte effacée", k(std::fs::remove_dir(e.join("entree")))),
            ("fichier sorti de sa boîte", k(std::fs::rename(e.join("sortie/a.age"), e.join("a.age")))),
        ];
        let tronquer =
            k(std::fs::OpenOptions::new().write(true).truncate(true).open(e.join("sortie/a.age")).map(|_| ()));
        let ordinaire = [
            ("dépôt dans une boîte", k(std::fs::write(e.join("sortie/b.age"), b"y"))),
            ("effacement d'un dépôt", k(std::fs::remove_file(e.join("sortie/b.age")))),
            ("lecture", k(std::fs::read(e.join("sortie/a.age")).map(|_| ()))),
        ];
        (niveau, refus.into_iter().chain([("troncature", tronquer)]).collect::<Vec<_>>(), ordinaire)
    })
    .join()
    .unwrap();
    for (quoi, resultat) in refus {
        // La troncature n'est réglable qu'à partir de l'ABI 3 de Landlock (noyau 6.2).
        if quoi != "troncature" || niveau == Enfermement::Complet {
            assert!(resultat.is_err(), "{quoi} : accepté dans l'espace du compte");
        }
    }
    for (quoi, resultat) in ordinaire {
        assert_eq!(resultat, Ok(()), "{quoi}");
    }
    assert!(std::fs::symlink_metadata(espace.join("sortie/vers_root")).is_err());
    assert!(std::fs::symlink_metadata(espace.join("entree")).is_ok_and(|m| m.is_dir()));
}

#[test]
fn espace_absent_aucune_session() {
    let d = tempfile::tempdir().unwrap();
    let config = d.path().join("etc");
    std::fs::create_dir_all(&config).unwrap();
    let absent = d.path().join("pas-la");
    let r = std::thread::spawn(move || landlock(&absent, &config).is_err()).join().unwrap();
    assert!(r, "un espace absent empêche l'enfermement, donc la session");
}

/// Relance ce binaire sur `enfant_enferme` avec `role`.
fn enfant(role: &str, espace: &Path, config: &Path) -> ExitStatus {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "enfant_enferme", "--test-threads=1", "--quiet"])
        .env(ROLE, role)
        .env("PLISUR_ESSAI_ESPACE", espace)
        .env("PLISUR_ESSAI_CONFIG", config)
        .status()
        .unwrap()
}

/// Ne fait rien dans un lancement ordinaire ; dans l'enfant, s'enferme puis joue son rôle.
#[test]
fn enfant_enferme() {
    let Some(role) = std::env::var_os(ROLE) else { return };
    let espace = PathBuf::from(std::env::var_os("PLISUR_ESSAI_ESPACE").unwrap());
    let config = PathBuf::from(std::env::var_os("PLISUR_ESSAI_CONFIG").unwrap());
    if role.to_str() == Some("alea_repli") {
        refuser_getrandom();
    }
    enfermer(&espace, &config).unwrap();
    match role.to_str().unwrap() {
        // execve dans ce processus même (pas de fork) : seccomp le tue
        "lancer" => {
            let erreur = Command::new("/bin/true").exec();
            panic!("execve n'a pas tué le processus : {erreur}");
        }
        "socket_tcp" => {
            let r = std::net::TcpStream::connect("127.0.0.1:9");
            panic!("socket TCP non refusée : {r:?}");
        }
        "socket_locale" => {
            let r = std::os::unix::net::UnixStream::connect("/run/inexistant.sock");
            panic!("socket locale non refusée : {r:?}");
        }
        // un signal vers un autre processus (ici le parent), ou vers tous (kill(-1, …)) : seccomp le tue, même quand
        // Landlock est partiel (portée des signaux à partir du noyau 6.12 seulement)
        "signal_parent" => {
            let r = rustix::process::test_kill_process(rustix::process::getppid().unwrap());
            panic!("signal vers le parent non refusé : {r:?}");
        }
        "signal_tous" => {
            let r = rustix::process::test_kill_process_group(rustix::process::Pid::from_raw(1).unwrap());
            panic!("signal vers tous les processus non refusé : {r:?}");
        }
        // le travail de plisur-sftp continue normalement
        "ordinaire" => {
            std::fs::write(espace.join("depot.partiel"), b"chiffre").unwrap();
            std::fs::rename(espace.join("depot.partiel"), espace.join("depot.age")).unwrap();
            assert_eq!(std::fs::read(espace.join("depot.age")).unwrap(), b"chiffre");
            std::fs::remove_file(espace.join("depot.age")).unwrap();
            assert_eq!(std::fs::read(config.join("relations.txt")).unwrap(), b"cabinet\n");
            assert_eq!(std::fs::read("/etc/passwd").map_err(|e| e.kind()).err(), Some(ErrorKind::PermissionDenied));
            // le hasard du noyau reste disponible (getrandom : noms de stockage aléatoires)
            let _ = std::collections::hash_map::RandomState::new();
            // un signal vers soi reste permis (raise, abort)
            rustix::process::test_kill_process(rustix::process::getpid()).unwrap();
        }
        // #55 : l'appel getrandom est refusé (EPERM) depuis avant l'enfermement ; le repli sur /dev/urandom, ouvert par
        // l'amorçage d'enfermer, sert encore une fois Landlock posé
        "alea_repli" => {
            let mut a = [0u8; 32];
            getrandom::fill(&mut a).unwrap();
            assert_ne!(a, [0u8; 32]);
        }
        autre => panic!("rôle inconnu : {autre}"),
    }
}

/// Fait répondre EPERM à l'appel système getrandom, comme le filtre seccomp d'un conteneur restrictif. Les clés de
/// hachage de la bibliothèque standard sont tirées avant, sur ce fil, pour qu'elle n'ait pas à se replier elle-même.
fn refuser_getrandom() {
    use seccompiler::{BpfProgram, SeccompAction, SeccompFilter};
    let _ = std::collections::hash_map::RandomState::new();
    let regles = std::collections::BTreeMap::from([(libc::SYS_getrandom, vec![])]);
    let filtre = SeccompFilter::new(
        regles,
        SeccompAction::Allow,
        SeccompAction::Errno(u32::try_from(libc::EPERM).unwrap()),
        std::env::consts::ARCH.try_into().unwrap(),
    )
    .unwrap();
    let programme: BpfProgram = filtre.try_into().unwrap();
    seccompiler::apply_filter(&programme).unwrap();
}

const SIGSYS: i32 = 31;

#[test]
fn seccomp_tue_le_processus_qui_lance_un_programme() {
    let (_d, espace, _, config) = decor();
    assert_eq!(enfant("lancer", &espace, &config).signal(), Some(SIGSYS));
}

#[test]
fn seccomp_tue_le_processus_qui_ouvre_une_socket() {
    let (_d, espace, _, config) = decor();
    assert_eq!(enfant("socket_tcp", &espace, &config).signal(), Some(SIGSYS));
    assert_eq!(enfant("socket_locale", &espace, &config).signal(), Some(SIGSYS));
}

#[test]
fn seccomp_tue_le_processus_qui_signale_un_autre() {
    let (_d, espace, _, config) = decor();
    assert_eq!(enfant("signal_parent", &espace, &config).signal(), Some(SIGSYS));
    assert_eq!(enfant("signal_tous", &espace, &config).signal(), Some(SIGSYS));
}

#[test]
fn alea_disponible_quand_getrandom_est_refuse_par_un_conteneur() {
    let (_d, espace, _, config) = decor();
    let s = enfant("alea_repli", &espace, &config);
    assert!(s.success(), "sans getrandom, l'enfant enfermé n'a plus d'aléa : {s:?}");
}

#[test]
fn enferme_le_travail_ordinaire_continue() {
    let (_d, espace, _, config) = decor();
    let s = enfant("ordinaire", &espace, &config);
    assert!(s.success(), "l'enfant enfermé a échoué : {s:?}");
}
