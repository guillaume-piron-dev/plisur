//! Le vrai programme `plisur-sftp`, lancé comme sshd le lance : tout appel qui n'est pas une demande SFTP
//! légitime d'un compte Plisur est refusé, sans rien lire du client ni rien lui envoyer sur la sortie standard.
//!
//! Linux seulement, comme le crate essayé.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic, missing_docs)]

use plisur_serveur::{COMMANDE_FORCEE, Refus, SOUS_SYSTEME_SFTP};
use std::io::Write;
use std::process::{Command, Stdio};

const PROGRAMME: &str = env!("CARGO_BIN_EXE_plisur-sftp");

/// Lance le programme avec `args`, `SSH_ORIGINAL_COMMAND` = `origine`, et un paquet SSH_FXP_INIT sur l'entrée.
fn lancer(args: &[&str], origine: Option<&str>) -> (bool, Vec<u8>, String) {
    let mut commande = Command::new(PROGRAMME);
    commande.args(args).env_remove("SSH_ORIGINAL_COMMAND");
    if let Some(o) = origine {
        commande.env("SSH_ORIGINAL_COMMAND", o);
    }
    let mut enfant = commande.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // SSH_FXP_INIT version 3 ; le programme peut être déjà sorti (tuyau fermé) : ce n'est pas une erreur.
    let _ = enfant.stdin.take().unwrap().write_all(&[0, 0, 0, 5, 1, 0, 0, 0, 3]);
    let sortie = enfant.wait_with_output().unwrap();
    (sortie.status.success(), sortie.stdout, String::from_utf8(sortie.stderr).unwrap())
}

#[test]
fn shell_interactif_refuse() {
    let appels: [&[&str]; 5] = [&[], &["-c"], &["-c", "/bin/sh"], &["-c", "id"], &["-c", COMMANDE_FORCEE, "-x"]];
    for args in appels {
        let (ok, stdout, stderr) = lancer(args, Some(SOUS_SYSTEME_SFTP));
        assert!(!ok, "{args:?}");
        assert!(stdout.is_empty(), "{args:?}");
        assert_eq!(stderr.trim_end(), Refus::Appel.message(), "{args:?}");
    }
}

#[test]
fn commande_distante_refusee() {
    for origine in [None, Some("ls -la"), Some("scp -t /tmp"), Some("rsync --server . /")] {
        let (ok, stdout, stderr) = lancer(&["-c", COMMANDE_FORCEE], origine);
        assert!(!ok, "{origine:?}");
        assert!(stdout.is_empty(), "{origine:?}");
        assert_eq!(stderr.trim_end(), Refus::PasSftp.message(), "{origine:?}");
    }
}

/// L'utilisateur qui lance les tests n'est pas un compte Plisur (et `/etc/plisur` n'existe pas en CI) : refus,
/// avec le même message que pour root, pour ne rien dire de la cause au client.
#[test]
fn utilisateur_qui_n_est_pas_un_compte_plisur_refuse() {
    let (ok, stdout, stderr) = lancer(&["-c", COMMANDE_FORCEE], Some(SOUS_SYSTEME_SFTP));
    assert!(!ok);
    assert!(stdout.is_empty());
    assert_eq!(stderr.trim_end(), Refus::CompteInconnu.message());
    assert_eq!(Refus::Root.message(), Refus::CompteInconnu.message());
}
