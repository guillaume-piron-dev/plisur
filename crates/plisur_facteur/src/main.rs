//! `plisur-facteur` : une tournée de remise (lot 1.6), ou une passe des durées de conservation (ticket #38). Lancé
//! par une minuterie systemd sous l'UID `plisur-facteur`, sans réseau ; jamais en root.
//!
//! ```text
//! plisur-facteur tournee [--config /etc/plisur] [--comptes /srv/plisur/comptes]
//!                        [--journal /var/lib/plisur/journal/journal.txt] [--cle <fichier>]
//! plisur-facteur conservation [--config …] [--comptes …] [--journal …]
//! ```
//!
//! Clé de signature des accusés : `--cle`, sinon `$CREDENTIALS_DIRECTORY/cle_accuses` (systemd `LoadCredential=`),
//! sinon `/etc/plisur/facteur/cle_accuses`. Si systemd annonce un dossier d'identifiants qui ne contient pas la clé
//! (essai du paquet du 22/12 : conteneur où systemd ne peut pas monter ce dossier), le facteur lit le fichier de
//! `/etc/plisur/facteur` et le dit par une ligne `AVIS` au lieu de s'arrêter. Code de sortie : 0 si tout ce qui pouvait être remis l'a été, 1 sinon.

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use plisur_facteur::Erreur;
    use plisur_facteur::cle::Publique;
    use plisur_facteur::tournee::{Chemins, tournee};

    const AIDE: &str = "usage : plisur-facteur tournee [--config <dossier>] [--comptes <dossier>] [--journal <fichier>] \
                    [--cle <fichier>]\n        plisur-facteur conservation [--config <dossier>] [--comptes <dossier>] \
                    [--journal <fichier>]";

    /// Refuse root : le facteur a son propre UID, sans privilège (doc 04 § 3).
    fn verifier_identite() -> Result<(), Erreur> {
        let status = std::fs::read_to_string("/proc/self/status")
            .map_err(|e| Erreur::new(format!("identité illisible (/proc/self/status : {e})")))?;
        let ligne =
            status.lines().find_map(|l| l.strip_prefix("Uid:")).ok_or_else(|| Erreur::new("identité illisible"))?;
        if ligne.split_whitespace().any(|u| u == "0") {
            return Err(Erreur::new(
                "plisur-facteur ne tourne jamais en root : lancez-le sous l'utilisateur plisur-facteur",
            ));
        }
        Ok(())
    }

    /// Clé dans `/etc/plisur`, réservée à l'utilisateur `plisur-facteur` (0400, `plisur-admin facteur preparer`).
    const CLE_ETC: &str = "/etc/plisur/facteur/cle_accuses";

    /// Choisit la clé : celle que systemd a passée si elle est là, sinon celle de `/etc/plisur`. Rend aussi l'avis à
    /// afficher quand systemd annonçait un dossier d'identifiants sans la clé dedans.
    fn cle_par_defaut(dossier_identifiants: Option<&std::ffi::OsStr>) -> (PathBuf, Option<String>) {
        match dossier_identifiants {
            Some(d) => {
                let p = PathBuf::from(d).join("cle_accuses");
                if std::fs::symlink_metadata(&p).is_ok() {
                    (p, None)
                } else {
                    let avis = format!(
                        "AVIS     {} absent (identifiants systemd indisponibles ici) : clé lue dans {CLE_ETC}",
                        p.display()
                    );
                    (PathBuf::from(CLE_ETC), Some(avis))
                }
            }
            None => (PathBuf::from(CLE_ETC), None),
        }
    }

    /// La clé publique que `plisur-admin` annonce (`<config>/facteur/cle_accuses.pub`), si elle se lit.
    fn publique_annoncee(config: &Path) -> Option<Publique> {
        let texte = std::fs::read_to_string(config.join("facteur").join("cle_accuses.pub")).ok()?;
        Publique::depuis_texte(&texte).ok()
    }

    fn chemins_par_defaut() -> Chemins {
        Chemins {
            config: PathBuf::from("/etc/plisur"),
            comptes: PathBuf::from("/srv/plisur/comptes"),
            journal: PathBuf::from("/var/lib/plisur/journal/journal.txt"),
        }
    }

    fn maintenant() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    /// Attente du verrou du journal pour une passe de conservation : le temps qu'une tournée en cours finisse.
    const ATTENTE_VERROU: Duration = Duration::from_secs(120);

    /// `jours` jours, ou « jamais » pour 0.
    fn duree(jours: u32) -> String {
        if jours == 0 { "jamais effacés".to_owned() } else { format!("{jours} jour(s)") }
    }

    /// Une passe des durées de conservation (ticket #38).
    fn conservation(args: &[String]) -> Result<bool, Erreur> {
        let mut chemins = chemins_par_defaut();
        let mut iter = args.iter();
        while let Some(option) = iter.next() {
            let valeur = iter.next().ok_or_else(|| Erreur::new(AIDE)).map(PathBuf::from)?;
            match option.as_str() {
                "--config" => chemins.config = valeur,
                "--comptes" => chemins.comptes = valeur,
                "--journal" => chemins.journal = valeur,
                _ => return Err(Erreur::new(AIDE)),
            }
        }
        verifier_identite()?;
        let (reglages, du_fichier) = plisur_facteur::conservation::lire(&chemins.config)
            .map_err(|e| Erreur::new(format!("{e} : rien effacé tant qu'il n'est pas corrigé")))?;
        let dossier_journal = chemins.journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
        let debut = Instant::now();
        let _verrou = loop {
            if let Some(v) = plisur_facteur::journal::verrouiller(dossier_journal)? {
                break v;
            }
            if debut.elapsed() >= ATTENTE_VERROU {
                return Err(Erreur::new(format!(
                    "une tournée ou une rotation tient le verrou du journal depuis plus de {} s : rien effacé",
                    ATTENTE_VERROU.as_secs()
                )));
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let maintenant = maintenant();
        if let Some(raison) = plisur_facteur::conservation::heure_douteuse(&chemins, maintenant)? {
            let _ = writeln!(std::io::stdout(), "AVIS     {raison} : rien effacé cette fois");
            return Ok(true);
        }
        let bilan = plisur_facteur::conservation::appliquer(&chemins, reglages, maintenant)?;
        let mut sortie = std::io::stdout().lock();
        if let Some(r) = &bilan.journal_repare {
            let _ = writeln!(sortie, "REPARE   {r}");
        }
        let _ = writeln!(
            sortie,
            "REGLAGES fichiers jamais retirés : {} ; journal et accusés : {} ({})",
            duree(reglages.fichiers),
            duree(reglages.traces),
            if du_fichier { "conservation.txt" } else { "valeurs par défaut" }
        );
        for (compte, id) in &bilan.entrees {
            let _ = writeln!(
                sortie,
                "EFFACE   {id} chez {compte} : remis depuis plus de {} jour(s), jamais retiré",
                reglages.fichiers
            );
        }
        for (deposant, destinataire, id) in &bilan.retenus {
            let _ = writeln!(
                sortie,
                "EFFACE   {id} {deposant} → {destinataire} : retenu depuis plus de {} jour(s), jamais remis",
                reglages.fichiers
            );
        }
        if let Some((premier, dernier)) = bilan.maillons {
            let _ = writeln!(
                sortie,
                "RETIRE   maillons {premier} à {dernier} du journal (plus de {} jour(s)) et {} accusé(s)",
                reglages.traces, bilan.accuses
            );
        }
        if let Some((numero, destinataire)) = &bilan.garde {
            let _ = writeln!(
                sortie,
                "GARDE    maillon {numero} et suivants : le fichier qu'il inscrit attend encore chez {destinataire}"
            );
        }
        for e in &bilan.erreurs {
            let _ = writeln!(sortie, "ERREUR   {e}");
        }
        let retires = bilan.maillons.map_or(0, |(a, b)| b.saturating_sub(a).saturating_add(1));
        let _ = writeln!(
            sortie,
            "BILAN    {} fichier(s) effacé(s), {retires} maillon(s) et {} accusé(s) retirés ; ancre : {}",
            bilan.entrees.len().saturating_add(bilan.retenus.len()),
            bilan.accuses,
            bilan.ancre.as_ref().map_or_else(|| "aucune".to_owned(), |(n, e)| format!("maillon {n}, {e}"))
        );
        Ok(bilan.erreurs.is_empty())
    }

    fn executer(args: &[String]) -> Result<bool, Erreur> {
        if args.first().map(String::as_str) == Some("conservation") {
            return conservation(args.get(1..).unwrap_or_default());
        }
        let mut iter = args.iter();
        if iter.next().map(String::as_str) != Some("tournee") {
            return Err(Erreur::new(AIDE));
        }
        let mut chemins = chemins_par_defaut();
        let (mut fichier_cle, mut avis) = cle_par_defaut(std::env::var_os("CREDENTIALS_DIRECTORY").as_deref());
        while let Some(option) = iter.next() {
            let valeur = iter.next().ok_or_else(|| Erreur::new(AIDE)).map(PathBuf::from)?;
            match option.as_str() {
                "--config" => chemins.config = valeur,
                "--comptes" => chemins.comptes = valeur,
                "--journal" => chemins.journal = valeur,
                "--cle" => {
                    fichier_cle = valeur;
                    avis = None;
                }
                _ => return Err(Erreur::new(AIDE)),
            }
        }
        verifier_identite()?;
        // Le verrou avant la clé : une rotation en cours finit d'abord, et la tournée lit alors la nouvelle clé.
        let dossier_journal = chemins.journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
        let Some(_verrou) = plisur_facteur::journal::verrouiller(dossier_journal)? else {
            let _ = writeln!(
                std::io::stdout(),
                "AVIS     une autre tournée ou une rotation de la clé est en cours : rien fait cette fois"
            );
            return Ok(true);
        };
        let cle = plisur_facteur::cle::lire(&fichier_cle)?;
        // systemd copie la clé au démarrage du service (LoadCredential=), donc avant le verrou : si une rotation est
        // passée entre-temps, cette copie est l'ancienne clé, qui ne doit plus rien signer.
        if publique_annoncee(&chemins.config).is_some_and(|p| p != cle.publique()) {
            let _ = writeln!(
                std::io::stdout(),
                "AVIS     la clé reçue n'est plus celle du serveur (rotation récente) : rien fait, la tournée suivante \
                 prendra la nouvelle"
            );
            return Ok(true);
        }
        let bilan = tournee(&chemins, &cle, maintenant())?;
        let mut sortie = std::io::stdout().lock();
        if let Some(a) = &avis {
            let _ = writeln!(sortie, "{a}");
        }
        if let Some(r) = &bilan.journal_repare {
            let _ = writeln!(sortie, "REPARE   {r}");
        }
        for v in &bilan.remis {
            let _ = writeln!(sortie, "REMIS    {} {} → {}", v.id, v.deposant, v.destinataire);
        }
        for (v, raison) in &bilan.retenus {
            let _ = writeln!(sortie, "RETENU   {} {} → {} : {raison}", v.id, v.deposant, v.destinataire);
        }
        for (v, raison) in &bilan.erreurs {
            let _ = writeln!(sortie, "ERREUR   {} {} → {} : {raison}", v.id, v.deposant, v.destinataire);
        }
        for d in &bilan.dossiers_illisibles {
            let _ = writeln!(sortie, "ERREUR   {d}");
        }
        for (deposant, destinataire, nom) in &bilan.balayes {
            let _ = writeln!(
                sortie,
                "BALAYE   {nom} {deposant} → {destinataire} : dépôt interrompu, sans écriture depuis une heure"
            );
        }
        let _ = writeln!(
            sortie,
            "BILAN    {} remis, {} retenus, {} en erreur ; journal : {} maillon(s) inscrit(s), tête {}",
            bilan.remis.len(),
            bilan.retenus.len(),
            bilan.erreurs.len().saturating_add(bilan.dossiers_illisibles.len()),
            bilan.tete.0,
            bilan.tete.1
        );
        Ok(bilan.erreurs.is_empty() && bilan.dossiers_illisibles.is_empty())
    }

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match executer(&args) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "ERREUR   {e}");
                ExitCode::FAILURE
            }
        }
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        use super::*;

        #[test]
        fn cle_de_systemd_si_elle_est_la_sinon_celle_de_etc_avec_un_avis() {
            let d = tempfile::tempdir().unwrap();
            // pas de dossier d'identifiants : /etc, sans avis
            assert_eq!(cle_par_defaut(None), (PathBuf::from(CLE_ETC), None));
            // dossier annoncé mais vide : /etc, avec un avis
            let (p, avis) = cle_par_defaut(Some(d.path().as_os_str()));
            assert_eq!(p, PathBuf::from(CLE_ETC));
            assert!(avis.unwrap().starts_with("AVIS     "));
            // clé présente dans le dossier : celle-là, sans avis
            std::fs::write(d.path().join("cle_accuses"), b"x").unwrap();
            assert_eq!(cle_par_defaut(Some(d.path().as_os_str())), (d.path().join("cle_accuses"), None));
        }

        #[test]
        fn cle_annoncee_lue_si_elle_est_la() {
            let d = tempfile::tempdir().unwrap();
            assert_eq!(publique_annoncee(d.path()), None);
            std::fs::create_dir(d.path().join("facteur")).unwrap();
            let p = plisur_facteur::cle::Cle::depuis_graines(&[1; 32], Some(&[2; 32])).unwrap().publique();
            std::fs::write(d.path().join("facteur/cle_accuses.pub"), format!("{}\n", p.texte())).unwrap();
            assert_eq!(publique_annoncee(d.path()), Some(p));
            std::fs::write(d.path().join("facteur/cle_accuses.pub"), "abimée\n").unwrap();
            assert_eq!(publique_annoncee(d.path()), None, "illisible : la tournée n'est pas bloquée pour autant");
        }
    }
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    linux::main()
}

/// Sur un autre système : Plisur côté serveur repose sur Landlock, seccomp et les comptes Unix (doc 19).
#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("plisur-facteur : Linux seulement (Landlock, seccomp, comptes Unix) ; voir CONTRIBUTING.md");
    std::process::ExitCode::FAILURE
}
