//! `plisur-sftp` : shell de connexion des comptes Plisur (D8). Voir la documentation du crate `plisur_serveur`.

#[cfg(target_os = "linux")]
mod linux {
    use plisur_serveur::enfermement::enfermer;
    use plisur_serveur::{
        Chemins, Refus, compte_depuis_passwd, ouvrir_session_par, prendre_place, transport_depuis_env,
        uid_depuis_status, verifier_appel,
    };
    use plisur_sftp::{Session, servir};
    use plisur_stockage::StockageDisque;
    use std::fs::File;
    use std::io::{BufWriter, Write};
    use std::os::unix::net::UnixDatagram;
    use std::process::ExitCode;

    /// Le journal du système (`/dev/log`), ouvert avant l'enfermement, qui interdit ensuite toute socket. Une remise qui
    /// échoue en fin de session n'a plus personne à qui répondre : sans cette ligne, ni le déposant ni l'administrateur
    /// ne l'apprendraient. Absent (conteneur) : rien n'est écrit, la session se déroule quand même.
    struct JournalSysteme {
        socket: Option<UnixDatagram>,
        compte: String,
    }

    impl JournalSysteme {
        fn ouvrir(compte: String) -> Self {
            let socket = UnixDatagram::unbound().ok().filter(|s| {
                // Jamais bloquant : un journal engorgé ne retient pas la session.
                s.set_nonblocking(true).and_then(|()| s.connect("/dev/log")).is_ok()
            });
            JournalSysteme { socket, compte }
        }

        /// Le bilan de la session : des nombres, jamais un nom de fichier. Priorité : service (3), information (6) ou
        /// avertissement (4) si un dépôt complet n'a pas pu être remis.
        fn inscrire(&self, bilan: &plisur_sftp::Bilan) {
            let Some(socket) = &self.socket else { return };
            let priorite = if bilan.en_echec == 0 { 30 } else { 28 };
            let _ = socket.send(
                format!(
                    "<{priorite}>plisur-sftp[{}]: {} : {} dépôt(s) remis, {} abandonné(s), {} en échec",
                    std::process::id(),
                    self.compte,
                    bilan.remis,
                    bilan.abandonnes,
                    bilan.en_echec
                )
                .as_bytes(),
            );
        }
    }

    /// Toutes les vérifications, dans l'ordre, avant de lire quoi que ce soit du client.
    fn preparer() -> Result<(Session<StockageDisque>, JournalSysteme, File), Refus> {
        let commande_origine = std::env::var_os("SSH_ORIGINAL_COMMAND");
        verifier_appel(std::env::args_os(), commande_origine.as_deref())?;
        let status = std::fs::read_to_string("/proc/self/status").map_err(|_| Refus::Identite)?;
        let uid = uid_depuis_status(&status)?;
        let passwd = std::fs::read_to_string("/etc/passwd").map_err(|_| Refus::CompteInconnu)?;
        let compte = compte_depuis_passwd(&passwd, uid)?;
        let chemins = Chemins::production();
        let transport = transport_depuis_env(std::env::var_os("PLISUR_TRANSPORT").as_deref())?;
        let session = ouvrir_session_par(&compte, &chemins, transport)?;
        let place = prendre_place(&chemins.comptes.join(&compte))?;
        let journal = JournalSysteme::ouvrir(compte.clone());
        // EXG-05 : enfermé par Landlock avant de lire la première requête du client. Le programme n'a qu'un fil
        // d'exécution : la restriction, qui vaut pour le fil qui la pose et ses descendants, le couvre en entier.
        enfermer(&chemins.comptes.join(&compte), &chemins.config).map_err(|_| Refus::Enfermement)?;
        Ok((session, journal, place))
    }

    pub fn main() -> ExitCode {
        let (session, journal, _place) = match preparer() {
            Ok(prets) => prets,
            Err(refus) => {
                let _ = writeln!(std::io::stderr(), "{}", refus.message());
                return ExitCode::FAILURE;
            }
        };
        let mut entree = std::io::stdin().lock();
        let mut sortie = BufWriter::new(std::io::stdout().lock());
        let fin = servir(&mut entree, &mut sortie, session);
        journal.inscrire(&fin.bilan);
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
