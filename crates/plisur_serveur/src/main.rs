//! `plisur-sftp` : shell de connexion des comptes Plisur (D8). Voir la documentation du crate `plisur_serveur`.

#[cfg(target_os = "linux")]
mod linux {
    use plisur_serveur::enfermement::enfermer;
    use plisur_serveur::{
        Chemins, Refus, compte_depuis_passwd, ouvrir_session_par, transport_depuis_env, uid_depuis_status,
        verifier_appel,
    };
    use plisur_sftp::{Session, servir};
    use plisur_stockage::StockageDisque;
    use std::io::{BufWriter, Write};
    use std::process::ExitCode;

    /// Toutes les vérifications, dans l'ordre, avant de lire quoi que ce soit du client.
    fn preparer() -> Result<Session<StockageDisque>, Refus> {
        let commande_origine = std::env::var_os("SSH_ORIGINAL_COMMAND");
        verifier_appel(std::env::args_os(), commande_origine.as_deref())?;
        let status = std::fs::read_to_string("/proc/self/status").map_err(|_| Refus::Identite)?;
        let uid = uid_depuis_status(&status)?;
        let passwd = std::fs::read_to_string("/etc/passwd").map_err(|_| Refus::CompteInconnu)?;
        let compte = compte_depuis_passwd(&passwd, uid)?;
        let chemins = Chemins::production();
        let transport = transport_depuis_env(std::env::var_os("PLISUR_TRANSPORT").as_deref())?;
        let session = ouvrir_session_par(&compte, &chemins, transport)?;
        // EXG-05 : enfermé par Landlock avant de lire la première requête du client. Le programme n'a qu'un fil
        // d'exécution : la restriction, qui vaut pour le fil qui la pose et ses descendants, le couvre en entier.
        enfermer(&chemins.comptes.join(&compte), &chemins.config).map_err(|_| Refus::Enfermement)?;
        Ok(session)
    }

    pub fn main() -> ExitCode {
        let session = match preparer() {
            Ok(session) => session,
            Err(refus) => {
                let _ = writeln!(std::io::stderr(), "{}", refus.message());
                return ExitCode::FAILURE;
            }
        };
        let mut entree = std::io::stdin().lock();
        let mut sortie = BufWriter::new(std::io::stdout().lock());
        let fin = servir(&mut entree, &mut sortie, session);
        if fin.arret.is_none() && fin.bilan.en_echec == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

/// Sur un autre système : Plisur côté serveur repose sur Landlock, seccomp et les comptes Unix (doc 19).
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("plisur-sftp : Linux seulement (Landlock, seccomp, comptes Unix) ; voir CONTRIBUTING.md");
    std::process::ExitCode::FAILURE
}
