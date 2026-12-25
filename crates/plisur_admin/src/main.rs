//! `plisur-admin` : administration locale d'un serveur Plisur, en root (doc 04 D4).
//!
//! ```text
//! plisur-admin compte creer <nom> --cle-ssh <fichier> | --certificat [--reception --destinataires <fichier>] [--plisur]
//!                                 [--taille-max <octets>] [--quota <octets>]
//! plisur-admin compte importer <fichier.csv> [--essai]
//! plisur-admin compte lister
//! plisur-admin compte connexion <nom> --adresse <hôte> [--port <n>]
//! plisur-admin relation ajouter|retirer <de> <vers>
//! plisur-admin relation lister <de>
//! plisur-admin ssh generer|installer [--port <n>] [--groupe-admin <groupe>]
//! plisur-admin autorite installer <ac.pub> | revoquer <cle.pub> | voir
//! plisur-admin verifier [--sans-fermer] [--json] [--syslog] [--alerter]
//! plisur-admin rouvrir
//! plisur-admin facteur preparer|rotation
//! plisur-admin journal verifier [--copie <fichier> [--restauration <heure>]]
//! plisur-admin journal exporter [--depuis <n>] | --syslog
//! plisur-admin accuse verifier <fichier>
//! plisur-admin diagnostic [--journal-sshd <fichier>]
//! plisur-admin environnement
//! ```
//!
//! `verifier` sort avec 0 (conforme), 1 (avertissements) ou 2 (critique : le service est fermé au groupe Plisur).

#[cfg(target_os = "linux")]
mod linux {
    use std::io::Write as _;
    use std::process::ExitCode;

    use plisur_admin::compte::{self, NouveauCompte, Racines, TAILLE_MAX_PAR_DEFAUT};
    use plisur_admin::copie_journal;
    use plisur_admin::facteur;
    use plisur_admin::ssh::{self, ReglagesSsh};
    use plisur_admin::systeme::SystemeReel;
    use plisur_admin::verifier::{self, Niveau};
    use plisur_admin::{Erreur, valider_nom};
    use plisur_stockage::Configuration;

    const AIDE: &str = "usage :
  plisur-admin compte creer <nom> --cle-ssh <fichier> [--reception --destinataires <fichier>] [--plisur] [--taille-max <octets>] [--quota <octets>]
                            (--certificat au lieu de --cle-ssh : certificats de l'autorité seulement)
  plisur-admin compte importer <fichier.csv> [--essai]   (export de l'annuaire : nom;cle_ssh;certificat;reception;destinataires;plisur;taille_max)
  plisur-admin compte lister
  plisur-admin compte connexion <nom> --adresse <hôte> [--port <n>] > connexion_<nom>.txt
                            (tout ce que Plisur demande du serveur, en un fichier à lui remettre ; l'empreinte, de vive voix)
  plisur-admin compte quota <nom> <octets>   (plafond de ce qui attend, à l'envoi et à la réception)
  plisur-admin compte cle-ssh <nom> <fichier> [--ajouter]   (remplace ses clés et coupe ses sessions ; --ajouter : garde les autres)
  plisur-admin compte destinataires <nom> <fichier>   (remplace ses clés de réception, pour les dépôts suivants)
  plisur-admin relation ajouter|retirer <de> <vers>
  plisur-admin relation lister <de>
  plisur-admin ssh generer|installer [--port <n>] [--groupe-admin <groupe>]
  plisur-admin autorite installer <ac.pub>   (certificats SSH de courte durée signés par cette autorité, gardée hors ligne)
  plisur-admin autorite revoquer <cle.pub>   (clé refusée dès la connexion suivante, avec ou sans certificat)
  plisur-admin autorite voir
  plisur-admin verifier [--sans-fermer] [--json] [--syslog] [--alerter]   (--alerter : journal système et courriel à root, une fois par situation et par jour)
  plisur-admin rouvrir
  plisur-admin facteur preparer
  plisur-admin facteur rotation   (nouvelle clé des accusés ; les accusés déjà rendus restent vérifiables)
  plisur-admin compte revoquer <nom> | retablir <nom>   (refusé dès la connexion suivante, sessions ouvertes coupées ; rien n'est effacé)
  plisur-admin compte compat <nom> oui|non   (dérogation D9 : accès sans post-quantique pour ce compte)
  plisur-admin derogation activer --port <n> | desactiver   (dérogation D9, désactivée par défaut)
  plisur-admin migrer   (après une mise à jour : met les comptes au format de cette version, sans rien effacer)
  plisur-admin journal verifier [--copie <fichier>]   (--copie : rapproche le journal de sa copie distante, EXG-17)
  plisur-admin journal verifier --copie <fichier> --restauration <heure>   (après une restauration que vous avez faite)
  plisur-admin journal exporter [--depuis <n>]  (lignes JSON pour un SIEM, sans nom ni empreinte de fichier)
  plisur-admin journal exporter --syslog   (les maillons pas encore envoyés, vers le syslog local : copie distante)
  plisur-admin sauvegarde <dossier neuf>   (données, et à part les secrets : clé des accusés, clés d'hôte)
  plisur-admin restaurer <dossier>   (sur un serveur neuf : comptes, dépôts en attente, accusés, journal, clés)
  plisur-admin accuse verifier <fichier>
  plisur-admin diagnostic [--journal-sshd <fichier>]
  plisur-admin environnement   (distribution, noyau, OpenSSH, glibc, Landlock : comparés aux versions essayées)
  plisur-admin enfermement essayer <dossier>   (usage interne de verifier : essai de l'enfermement)";

    pub fn main() -> ExitCode {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match executer(&args) {
            Ok(code) => code,
            Err(e) => {
                let _ = writeln!(std::io::stderr(), "ERREUR   {e}");
                ExitCode::FAILURE
            }
        }
    }

    /// Les commandes qui écrivent exigent root (les quatre UID de /proc/self/status à 0).
    fn exiger_root() -> Result<(), Erreur> {
        let status = std::fs::read_to_string("/proc/self/status").map_err(|e| Erreur::new(format!("/proc : {e}")))?;
        // `uid_depuis_status` refuse root pour plisur-sftp : ici, c'est justement ce qu'on exige.
        if matches!(plisur_serveur::uid_depuis_status(&status), Err(plisur_serveur::Refus::Root)) {
            Ok(())
        } else {
            Err(Erreur::new("à lancer en root"))
        }
    }

    /// Valeur de l'option `--nom`, retirée de la liste.
    fn option(args: &mut Vec<&str>, nom: &str) -> Result<Option<String>, Erreur> {
        let Some(i) = args.iter().position(|a| *a == nom) else { return Ok(None) };
        args.remove(i);
        if i < args.len() {
            Ok(Some(args.remove(i).to_owned()))
        } else {
            Err(Erreur::new(format!("{nom} attend une valeur")))
        }
    }

    /// Drapeau `--nom`, retiré de la liste.
    fn drapeau(args: &mut Vec<&str>, nom: &str) -> bool {
        match args.iter().position(|a| *a == nom) {
            Some(i) => {
                args.remove(i);
                true
            }
            None => false,
        }
    }

    fn lire(fichier: &str) -> Result<String, Erreur> {
        let meta = std::fs::metadata(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
        if meta.len() > 1024 * 1024 {
            return Err(Erreur::new(format!("{fichier} : trop gros")));
        }
        std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))
    }

    fn sans_reste(args: &[&str]) -> Result<(), Erreur> {
        match args.first() {
            None => Ok(()),
            Some(a) => Err(Erreur::new(format!("argument inattendu : {a}\n{AIDE}"))),
        }
    }

    fn executer(args: &[String]) -> Result<ExitCode, Erreur> {
        let mut a: Vec<&str> = args.iter().map(String::as_str).collect();
        let racines = Racines::production();
        match a.as_slice() {
            ["compte", "creer", ..] => {
                exiger_root()?;
                a.drain(..2);
                let cle = option(&mut a, "--cle-ssh")?;
                let certificat = drapeau(&mut a, "--certificat");
                let destinataires = option(&mut a, "--destinataires")?;
                let taille = match option(&mut a, "--taille-max")? {
                    Some(t) => t.parse().map_err(|_| Erreur::new("--taille-max : nombre d'octets attendu"))?,
                    None => TAILLE_MAX_PAR_DEFAUT,
                };
                let quota = option(&mut a, "--quota")?
                    .map(|q| q.parse().map_err(|_| Erreur::new("--quota : nombre d'octets attendu")))
                    .transpose()?;
                let reception = drapeau(&mut a, "--reception");
                let mode_plisur = drapeau(&mut a, "--plisur");
                let nom = match a.as_slice() {
                    [nom] => (*nom).to_owned(),
                    _ => return Err(Erreur::new(AIDE)),
                };
                let c = NouveauCompte {
                    nom,
                    cle_ssh: match (cle, certificat) {
                        (Some(f), false) => Some(lire(&f)?),
                        (None, true) => None,
                        (Some(_), true) => return Err(Erreur::new("--cle-ssh ou --certificat, pas les deux")),
                        (None, false) => {
                            return Err(Erreur::new(
                                "--cle-ssh <fichier> obligatoire (ou --certificat, si une autorité est installée)",
                            ));
                        }
                    },
                    reception,
                    mode_plisur,
                    taille_max_depot: taille,
                    quota,
                    destinataires: match destinataires {
                        Some(f) => lire(&f)?,
                        None => String::new(),
                    },
                };
                for ligne in compte::creer(&c, &racines, &mut SystemeReel)? {
                    println!("OK       {ligne}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "importer", ..] => {
                exiger_root()?;
                a.drain(..2);
                let essai = drapeau(&mut a, "--essai");
                let fichier = match a.as_slice() {
                    [f] => (*f).to_owned(),
                    _ => return Err(Erreur::new(AIDE)),
                };
                for ligne in plisur_admin::annuaire::importer(&lire(&fichier)?, &racines, &mut SystemeReel, essai)? {
                    println!("{ligne}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "lister"] => {
                for (nom, p) in compte::lister(&racines)? {
                    let oui = |b: bool| if b { "oui" } else { "non" };
                    let (sortie, entree) = compte::attente(&racines, &nom);
                    println!(
                        "{nom:<24} reçoit : {:<3}  mode plisur : {:<3}  dépôt max : {} octets  plafond : {} octets  \
                         en attente : {sortie} à l'envoi, {entree} à la réception",
                        oui(p.reception),
                        oui(p.mode_plisur),
                        p.taille_max_depot,
                        p.quota
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "connexion", ..] => {
                use plisur_admin::connexion;
                a.drain(..2);
                let adresse = option(&mut a, "--adresse")?.ok_or_else(|| {
                    Erreur::new("--adresse <hôte> : l'adresse que vos utilisateurs joignent (sftp.exemple.fr)")
                })?;
                let port = match option(&mut a, "--port")? {
                    Some(p) => p.parse().map_err(|_| Erreur::new("--port : de 1 à 65535"))?,
                    None => verifier::reglages_actuels(&racines)?.port,
                };
                let [nom] = a.as_slice() else { return Err(Erreur::new(AIDE)) };
                valider_nom(nom)?;
                if !compte::lister(&racines)?.iter().any(|(n, _)| n == nom) {
                    return Err(Erreur::new(format!("aucun compte {nom} (plisur-admin compte lister)")));
                }
                let cle = facteur::fichier_cle_publique(&racines);
                let accuses = match std::fs::symlink_metadata(&cle) {
                    Ok(_) => Some(lire(&cle.display().to_string())?),
                    Err(_) => None,
                };
                let hote = lire(connexion::CLE_HOTE)?;
                print!("{}", connexion::fichier(&adresse, port, nom, &hote, accuses.as_deref())?);
                // Sur la sortie d'erreur : le fichier, lui, part tel quel dans une redirection.
                let _ = writeln!(
                    std::io::stderr(),
                    "À REMETTRE  ce fichier à {nom}. Rien n'y est secret, mais un autre pourrait le changer en route :\n\
                     À DIRE      de vive voix ou sur papier, l'empreinte {}",
                    connexion::empreinte(&hote)?
                );
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "quota", nom, octets] => {
                exiger_root()?;
                let quota = octets.parse().map_err(|_| Erreur::new("compte quota : nombre d'octets attendu"))?;
                compte::changer_quota(&racines, nom, quota)?;
                println!("OK       {nom} : {quota} octets au plus en attente, à l'envoi comme à la réception");
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "cle-ssh", nom, fichier, suite @ ..] if matches!(suite, [] | ["--ajouter"]) => {
                exiger_root()?;
                let ajouter = !suite.is_empty();
                let texte = lire(fichier)?;
                let nombre = compte::changer_cle_ssh(&racines, nom, &texte, ajouter)?;
                println!("OK       {nom} : {nombre} clé(s) SSH, dès la connexion suivante");
                if !ajouter {
                    // Une session ouverte avec l'ancienne clé ne repasse pas par OpenSSH : elle est coupée.
                    match verifier::couper_sessions(nom) {
                        Ok(true) => println!("OK       sessions ouvertes de {nom} coupées"),
                        Ok(false) => println!("OK       aucune session ouverte de {nom}"),
                        Err(e) => println!("AVERT    {e}"),
                    }
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "destinataires", nom, fichier] => {
                exiger_root()?;
                let texte = lire(fichier)?;
                let nombre = compte::changer_destinataires(&racines, nom, &texte)?;
                println!("OK       {nom} : {nombre} clé(s) de réception pour les dépôts suivants");
                println!("À SAVOIR ce qui attend déjà ne s'ouvre qu'avec les anciennes clés (kit de récupération)");
                Ok(ExitCode::SUCCESS)
            }
            ["relation", "ajouter", de, vers] => {
                exiger_root()?;
                if compte::ajouter_relation(de, vers, &racines, &SystemeReel)? {
                    println!("OK       {de} peut déposer pour {vers}");
                } else {
                    println!("OK       {de} pouvait déjà déposer pour {vers}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["relation", "retirer", de, vers] => {
                exiger_root()?;
                if compte::retirer_relation(de, vers, &racines)? {
                    println!("OK       {de} ne peut plus déposer pour {vers}");
                } else {
                    println!("OK       {de} ne déposait pas pour {vers}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["relation", "lister", de] => {
                valider_nom(de)?;
                let liste = Configuration::new(&racines.config)
                    .relations(de)
                    .map_err(|_| Erreur::new(format!("relations de {de} illisibles")))?;
                for vers in liste {
                    println!("{de} -> {vers}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["ssh", action @ ("generer" | "installer"), ..] => {
                let installer = *action == "installer";
                a.drain(..2);
                let mut reglages: ReglagesSsh = verifier::reglages_actuels(&racines)?;
                if let Some(p) = option(&mut a, "--port")? {
                    reglages.port = p.parse().map_err(|_| Erreur::new("--port : nombre attendu"))?;
                }
                if let Some(g) = option(&mut a, "--groupe-admin")? {
                    reglages.groupe_admin = Some(g);
                }
                sans_reste(&a)?;
                if installer {
                    exiger_root()?;
                    // Sans enfermement possible, chaque session serait refusée : on ne branche pas OpenSSH (doc 19 § 1).
                    let essai = verifier::essayer_enfermement();
                    if matches!(essai.niveau, Niveau::Critique) {
                        return Err(Erreur::new(format!("installation refusée : {}", essai.detail)));
                    }
                    println!("{essai}");
                    // Constat C14 : avec UsePAM no, un administrateur au mot de passe verrouillé ne se reconnecterait
                    // plus, même avec sa clé. Personne pour se reconnecter : on ne touche à rien.
                    if let Some(g) = &reglages.groupe_admin {
                        let lire = |f: &str| std::fs::read_to_string(f).unwrap_or_default();
                        let (ok, bloques) = verifier::acces_administrateurs(
                            g,
                            &lire("/etc/passwd"),
                            &lire("/etc/group"),
                            &lire("/etc/shadow"),
                        );
                        if ok.is_empty() {
                            let raison = if bloques.is_empty() {
                                "le groupe est vide".to_owned()
                            } else {
                                format!("mot de passe verrouillé, « ! » : {}", bloques.join(", "))
                            };
                            return Err(Erreur::new(format!(
                                "installation refusée : aucun membre du groupe {g} ne pourrait se reconnecter par SSH \
                                 ({raison}). Avec UsePAM no, OpenSSH refuse un compte verrouillé même avec sa clé \
                                 (constat C14). Administrateur sans mot de passe : usermod -p '*' <nom> ; sinon \
                                 passwd <nom>. Rien n'est changé."
                            )));
                        }
                        for b in &bloques {
                            println!(
                                "AVERT    administrateur {b} : mot de passe verrouillé, OpenSSH le refusera \
                                 (usermod -p '*' {b})"
                            );
                        }
                    }
                    for ligne in verifier::installer_tout(&racines, &reglages)? {
                        println!("OK       {ligne}");
                    }
                    println!("{}", verifier::activer_autocontrole()?);
                } else {
                    print!("{}", ssh::configuration(&reglages)?);
                }
                Ok(ExitCode::SUCCESS)
            }
            ["environnement"] => {
                print!("{}", plisur_admin::environnement::mesurer().texte());
                Ok(ExitCode::SUCCESS)
            }
            ["enfermement", "essayer", dossier] => {
                // Processus jetable lancé par `verifier` : il s'enferme comme une session, puis dit ce que le noyau a
                // appliqué. Une fois enfermé, il ne peut plus rien faire d'autre ; le parent efface le dossier.
                let base = std::path::Path::new(dossier);
                let (espace, config) = (base.join("espace"), base.join("config"));
                // `create_dir` et non `create_dir_all` : le parent est le dossier neuf de `verifier`, rien d'autre.
                for d in [&espace, &config] {
                    std::fs::create_dir(d).map_err(|e| Erreur::new(format!("{} : {e}", d.display())))?;
                }
                let reponse = match plisur_serveur::enfermement::enfermer(&espace, &config) {
                    Ok(plisur_serveur::enfermement::Enfermement::Complet) => "complet".to_owned(),
                    Ok(plisur_serveur::enfermement::Enfermement::Partiel) => "partiel".to_owned(),
                    Err(e) => format!("refus : {e}"),
                };
                println!("{reponse}");
                Ok(if reponse.starts_with("refus") { ExitCode::FAILURE } else { ExitCode::SUCCESS })
            }
            ["verifier", reste @ ..] => {
                exiger_root()?;
                let (mut sans_fermer, mut json, mut syslog, mut alerter) = (false, false, false, false);
                for option in reste {
                    match *option {
                        "--sans-fermer" => sans_fermer = true,
                        "--json" => json = true,
                        "--syslog" => syslog = true,
                        "--alerter" => alerter = true,
                        _ => return Err(Erreur::new(AIDE)),
                    }
                }
                let constats = verifier::controler(&racines);
                if !json {
                    for c in &constats {
                        println!("{c}");
                    }
                }
                let pire = constats.iter().map(|c| c.niveau).max().unwrap_or(Niveau::Ok);
                let critiques: Vec<&verifier::Constat> =
                    constats.iter().filter(|c| c.niveau == Niveau::Critique && c.controle != "fermeture").collect();
                let (nc, na) = (
                    constats.iter().filter(|c| c.niveau == Niveau::Critique).count(),
                    constats.iter().filter(|c| c.niveau == Niveau::Avertissement).count(),
                );
                if !json {
                    println!("BILAN    {nc} critique(s), {na} avertissement(s)");
                }
                let mut fermeture = Vec::new();
                // Une fermeture impossible n'arrête pas la commande avant le syslog et l'alerte : c'est l'alerte la
                // plus urgente (relecture par IA du 23/12, M1). L'erreur est rendue à la fin.
                let mut echec_fermeture = None;
                let mut detail_echec = None;
                // Tant que la configuration d'OpenSSH n'est pas celle de Plisur (`ssh installer` pas encore passé), la
                // réécrire fermée couperait aussi les administrateurs : pas de fermeture, l'écart est dit (relecture
                // indépendante du 23/12, L4 ; même garde que `autorite installer`).
                let config_de_plisur = std::fs::read_to_string("/etc/ssh/sshd_config")
                    .unwrap_or_default()
                    .contains("généré par plisur-admin");
                if !critiques.is_empty() && !sans_fermer && !config_de_plisur {
                    let ligne = "fermeture non faite : la configuration d'OpenSSH n'est pas encore celle de Plisur \
                                 (lancez plisur-admin ssh installer)"
                        .to_owned();
                    if !json {
                        println!("AVERT    {ligne}");
                    }
                    fermeture.push(ligne);
                } else if !critiques.is_empty() && !sans_fermer {
                    match verifier::fermer(&racines, &critiques) {
                        Ok(f) => {
                            fermeture = f;
                            if !json {
                                println!("FERMETURE du service au groupe {}", plisur_admin::GROUPE_COMPTES);
                                for ligne in &fermeture {
                                    println!("OK       {ligne}");
                                }
                            }
                        }
                        Err(e) => {
                            let detail = format!("fermeture IMPOSSIBLE, le service reste ouvert : {e}");
                            if !json {
                                println!("CRITIQUE fermeture : {detail}");
                            }
                            fermeture.push(detail.clone());
                            detail_echec = Some(detail);
                            echec_fermeture = Some(e);
                        }
                    }
                }
                let mut constats = constats;
                if let Some(detail) = detail_echec {
                    constats.push(verifier::Constat {
                        niveau: Niveau::Critique,
                        controle: "fermeture_impossible",
                        detail,
                    });
                }
                let critiques: Vec<&verifier::Constat> =
                    constats.iter().filter(|c| c.niveau == Niveau::Critique && c.controle != "fermeture").collect();
                if syslog {
                    // Le syslog local, pour l'agent du SIEM ; son absence n'empêche pas le bulletin.
                    match plisur_admin::siem::envoyer_syslog(&constats) {
                        Ok(n) if !json => println!("INFO     syslog : {n} constat(s) envoyé(s) à /dev/log"),
                        Ok(_) => {}
                        Err(e) => eprintln!("AVERT    {e}"),
                    }
                }
                if alerter {
                    let maintenant =
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let etat = std::path::Path::new(plisur_admin::alerte::ETAT);
                    match plisur_admin::alerte::alerter(&critiques, &fermeture, etat, maintenant) {
                        Ok(Some(fait)) if !json => println!("ALERTE   {fait}"),
                        Ok(_) => {}
                        Err(e) => eprintln!("AVERT    {e}"),
                    }
                }
                if json {
                    let heure =
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    print!("{}", plisur_admin::siem::bulletin(&constats, &fermeture, heure));
                }
                if let Some(e) = echec_fermeture {
                    return Err(e);
                }
                Ok(match pire {
                    Niveau::Critique => ExitCode::from(2),
                    Niveau::Avertissement => ExitCode::from(1),
                    _ => ExitCode::SUCCESS,
                })
            }
            ["journal", "exporter", "--syslog"] => {
                exiger_root()?;
                // Sous le verrou du facteur : jamais une ligne à moitié écrite par une tournée en cours.
                let _verrou = match std::path::Path::new(facteur::JOURNAL).parent().filter(|d| d.is_dir()) {
                    Some(d) => Some(facteur::attendre_verrou(d, std::time::Duration::from_secs(120))?),
                    None => None,
                };
                let texte = match std::fs::read_to_string(facteur::JOURNAL) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(Erreur::new(format!("{} : {e}", facteur::JOURNAL))),
                };
                let lu = plisur_facteur::journal::lire(plisur_facteur::journal::separer_ligne_coupee(&texte).0)
                    .map_err(|e| Erreur::new(format!("journal {} altéré, {e}", facteur::JOURNAL)))?;
                let envoye = match std::fs::read_to_string(copie_journal::ENVOYE) {
                    Ok(t) => copie_journal::lire_envoye(Some(&t)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => copie_journal::lire_envoye(None),
                    Err(e) => return Err(Erreur::new(format!("{} : {e}", copie_journal::ENVOYE))),
                }
                .map_err(Erreur::new)?;
                let (maillons, reste) =
                    copie_journal::a_envoyer(&lu, envoye, copie_journal::LOT).map_err(Erreur::new)?;
                // Marque laissée par `restaurer` : elle part avant les maillons, pour que la copie sache où
                // commence l'époque d'après la restauration.
                let marque = match std::fs::read_to_string(copie_journal::RESTAURATION) {
                    Ok(t) => copie_journal::lire_marque(Some(&t)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => copie_journal::lire_marque(None),
                    Err(e) => return Err(Erreur::new(format!("{} : {e}", copie_journal::RESTAURATION))),
                }
                .map_err(Erreur::new)?;
                if maillons.is_empty() && marque.is_none() {
                    println!("OK       rien de neuf à envoyer (dernier maillon envoyé : {envoye})");
                    return Ok(ExitCode::SUCCESS);
                }
                let s =
                    std::os::unix::net::UnixDatagram::unbound().map_err(|e| Erreur::new(format!("syslog : {e}")))?;
                s.connect("/dev/log").map_err(|e| Erreur::new(format!("syslog local (/dev/log) injoignable : {e}")))?;
                if let Some(m) = &marque {
                    s.send(copie_journal::message_syslog_marque(m).as_bytes())
                        .map_err(|e| Erreur::new(format!("syslog, marque de restauration : {e}")))?;
                    // Gardée sous un autre nom : une coupure avant ce renommage la fait renvoyer, à l'identique, et la
                    // comparaison ne la compte qu'une fois.
                    let envoyee = format!("{}.envoyee", copie_journal::RESTAURATION);
                    std::fs::rename(copie_journal::RESTAURATION, &envoyee)
                        .map_err(|e| Erreur::new(format!("{} : {e}", copie_journal::RESTAURATION)))?;
                    println!(
                        "OK       marque de restauration envoyée au syslog local (tête restaurée : maillon {})",
                        m.tete
                    );
                }
                let Some(dernier) = maillons.last().map(|m| m.numero) else {
                    return Ok(ExitCode::SUCCESS);
                };
                for m in &maillons {
                    s.send(copie_journal::message_syslog(m).as_bytes())
                        .map_err(|e| Erreur::new(format!("syslog, maillon {} : {e}", m.numero)))?;
                }
                // Noté seulement après l'envoi de tous : une coupure fait renvoyer, jamais sauter.
                let nouveau = format!("{}.nouveau", copie_journal::ENVOYE);
                std::fs::write(&nouveau, format!("{dernier}\n"))
                    .and_then(|()| std::fs::rename(&nouveau, copie_journal::ENVOYE))
                    .map_err(|e| Erreur::new(format!("{} : {e}", copie_journal::ENVOYE)))?;
                println!(
                    "OK       {} maillon(s) envoyé(s) au syslog local (n° {} à {dernier})",
                    maillons.len(),
                    envoye.saturating_add(1)
                );
                if reste > 0 {
                    println!(
                        "INFO     {reste} maillon(s) pour les passages suivants (au plus {} par passage)",
                        copie_journal::LOT
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            ["journal", "exporter", reste @ ..] => {
                exiger_root()?;
                let depuis: u64 = match reste {
                    [] => 0,
                    ["--depuis", n] => n.parse().map_err(|_| Erreur::new("--depuis : numéro de maillon attendu"))?,
                    _ => return Err(Erreur::new(AIDE)),
                };
                let texte = match std::fs::read_to_string(facteur::JOURNAL) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(Erreur::new(format!("{} : {e}", facteur::JOURNAL))),
                };
                // Un journal altéré n'est jamais exporté à moitié : l'erreur dit où la chaîne casse.
                let maillons =
                    plisur_facteur::journal::verifier(plisur_facteur::journal::separer_ligne_coupee(&texte).0)
                        .map_err(|e| Erreur::new(format!("journal {} altéré, {e}", facteur::JOURNAL)))?;
                for m in maillons.iter().filter(|m| m.numero > depuis) {
                    print!("{}", plisur_admin::siem::ligne_journal(m));
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", action @ ("revoquer" | "retablir"), nom] => {
                exiger_root()?;
                let revoque = *action == "revoquer";
                let change = plisur_admin::compte::revoquer(&racines, nom, revoque)?;
                println!(
                    "OK       {nom} {}{}",
                    if revoque { "révoqué : refusé dès la connexion suivante" } else { "rétabli" },
                    if change { "" } else { " (déjà le cas)" }
                );
                let config = std::fs::read_to_string("/etc/ssh/sshd_config").unwrap_or_default();
                let installation = if config.contains("généré par plisur-admin") {
                    verifier::reglages_actuels(&racines).and_then(|g| verifier::installer_tout(&racines, &g))
                } else {
                    println!(
                        "À FAIRE  plisur-admin ssh installer : la configuration d'OpenSSH n'est pas encore celle de Plisur"
                    );
                    Ok(Vec::new())
                };
                if revoque {
                    // Une session déjà ouverte ne repasse pas par OpenSSH : elle est coupée (ses dépôts incomplets sont
                    // abandonnés, comme sur une coupure réseau), même si l'installation ci-dessus a échoué.
                    match verifier::couper_sessions(nom) {
                        Ok(true) => println!("OK       sessions ouvertes de {nom} coupées"),
                        Ok(false) => println!("OK       aucune session ouverte de {nom}"),
                        Err(e) => println!("AVERT    {e}"),
                    }
                }
                for ligne in installation? {
                    println!("OK       {ligne}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["compte", "compat", nom, choix @ ("oui" | "non")] => {
                exiger_root()?;
                let oui = *choix == "oui";
                let change = plisur_admin::derogation::autoriser(&racines, nom, oui, &mut SystemeReel)?;
                println!(
                    "OK       {nom} {} sur l'instance de la dérogation D9{}",
                    if oui { "autorisé" } else { "n'est plus autorisé" },
                    if change { "" } else { " (déjà le cas)" }
                );
                if oui {
                    println!(
                        "AVERT    {nom} peut se connecter SANS protection post-quantique sur le port de la dérogation ; \
                         ses dépôts y seront marqués « transport classique »"
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            ["autorite", "installer", fichier] => {
                exiger_root()?;
                let texte = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
                // Sans la configuration de Plisur en place, la réécrire d'ici fermerait l'accès des administrateurs.
                let config = std::fs::read_to_string("/etc/ssh/sshd_config").unwrap_or_default();
                let plisur = config.contains("généré par plisur-admin");
                let cle = plisur_admin::autorite::installer(&racines, &texte)?;
                println!("OK       autorité installée : {cle}");
                if plisur {
                    for ligne in verifier::installer_tout(&racines, &verifier::reglages_actuels(&racines)?)? {
                        println!("OK       {ligne}");
                    }
                } else {
                    println!(
                        "À FAIRE  plisur-admin ssh installer : la configuration d'OpenSSH n'est pas encore celle de Plisur"
                    );
                }
                println!(
                    "INFO     signer une clé, sur le poste de l'autorité : ssh-keygen -s ac -I <qui> -n <compte> -V +8h cle.pub"
                );
                Ok(ExitCode::SUCCESS)
            }
            ["autorite", "revoquer", fichier] => {
                exiger_root()?;
                let texte = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
                println!("OK       {}", plisur_admin::autorite::revoquer(&racines, &texte)?);
                Ok(ExitCode::SUCCESS)
            }
            ["autorite", "voir"] => {
                match plisur_admin::autorite::lire(&racines) {
                    Some(cle) => {
                        print!("autorité : {cle}");
                        println!("révoquées : {}", plisur_admin::autorite::nombre_de_revocations(&racines));
                    }
                    None => println!("aucune autorité : certificats de courte durée non utilisés (clés seules)"),
                }
                Ok(ExitCode::SUCCESS)
            }
            ["derogation", "activer", ..] => {
                exiger_root()?;
                a.drain(..2);
                let port: u16 = option(&mut a, "--port")?
                    .ok_or_else(|| Erreur::new("--port <n> obligatoire : un port séparé du port principal"))?
                    .parse()
                    .map_err(|_| Erreur::new("--port : nombre attendu"))?;
                sans_reste(&a)?;
                let reglages = verifier::reglages_actuels(&racines)?;
                ssh::configuration_derogation(&reglages, port)?;
                for ligne in plisur_admin::derogation::declarer(&racines, port, &mut SystemeReel)? {
                    println!("OK       {ligne}");
                }
                for ligne in verifier::installer_derogation(&reglages, port)? {
                    println!("OK       {ligne}");
                }
                println!("{}", verifier::demarrer_derogation()?);
                println!(
                    "AVERT    post-quantique levé pour les seuls comptes autorisés : plisur-admin compte compat <nom> oui"
                );
                Ok(ExitCode::SUCCESS)
            }
            ["derogation", "desactiver"] => {
                exiger_root()?;
                println!("OK       {}", verifier::arreter_derogation()?);
                match plisur_admin::derogation::lever(&racines, &verifier::date_pour_nom())? {
                    Some(archive) => {
                        println!("OK       dérogation levée, déclaration gardée dans {}", archive.display())
                    }
                    None => println!("OK       aucune dérogation déclarée"),
                }
                Ok(ExitCode::SUCCESS)
            }
            ["migrer"] => {
                exiger_root()?;
                let b = plisur_admin::migrer::migrer(&racines, &mut SystemeReel)?;
                for f in &b.faits {
                    println!("OK       {f}");
                }
                for f in &b.a_faire {
                    println!("À FAIRE  {f}");
                }
                if b.faits.is_empty() && b.a_faire.is_empty() {
                    println!("OK       rien à migrer : {} compte(s) déjà au format de cette version", b.comptes);
                }
                Ok(if b.a_faire.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) })
            }
            ["sauvegarde", dossier] => {
                exiger_root()?;
                let journal = std::path::Path::new(facteur::JOURNAL);
                let d_journal = journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
                // Aucune tournée pendant la copie : le journal, les dépôts et les accusés restent d'accord entre eux.
                let _verrou = facteur::attendre_verrou(d_journal, std::time::Duration::from_secs(120))?;
                let e = plisur_admin::sauvegarde::Emplacements::production();
                for ligne in plisur_admin::sauvegarde::sauvegarder(&e, std::path::Path::new(dossier))? {
                    println!("OK       {ligne}");
                }
                println!(
                    "         Gardez {} à part, chiffré, jamais sur le même support que {} : qui le vole peut se \
                     faire passer pour ce serveur.",
                    plisur_admin::sauvegarde::SECRETS,
                    plisur_admin::sauvegarde::DONNEES
                );
                Ok(ExitCode::SUCCESS)
            }
            ["restaurer", dossier] => {
                exiger_root()?;
                let e = plisur_admin::sauvegarde::Emplacements::production();
                let mut sys = SystemeReel;
                for ligne in plisur_admin::sauvegarde::restaurer(&e, std::path::Path::new(dossier), &mut sys, true)? {
                    if ligne.starts_with("AVERT") {
                        println!("{ligne}");
                    } else {
                        println!("OK       {ligne}");
                    }
                }
                println!(
                    "         Ensuite : plisur-admin ssh installer, puis plisur-admin verifier ; le facteur reprend à \
                     sa prochaine tournée."
                );
                Ok(ExitCode::SUCCESS)
            }
            ["facteur", "preparer"] => {
                exiger_root()?;
                for ligne in facteur::preparer(&racines, std::path::Path::new(facteur::JOURNAL), &SystemeReel)? {
                    println!("OK       {ligne}");
                }
                Ok(ExitCode::SUCCESS)
            }
            ["facteur", "rotation"] => {
                exiger_root()?;
                let maintenant = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                for ligne in
                    facteur::rotation(&racines, std::path::Path::new(facteur::JOURNAL), &SystemeReel, maintenant)?
                {
                    println!("OK       {ligne}");
                }
                println!(
                    "         Les accusés déjà rendus restent vérifiables. Donnez la nouvelle clé publique à ceux qui \
                     vérifient vos accusés hors de ce serveur."
                );
                Ok(ExitCode::SUCCESS)
            }
            ["journal", "verifier", "--copie", fichier, reste @ ..] => {
                exiger_root()?;
                let confirmation: Option<u64> = match reste {
                    [] => None,
                    ["--restauration", heure] => Some(
                        heure
                            .parse()
                            .map_err(|_| Erreur::new("--restauration : l'heure donnée par verifier attendue"))?,
                    ),
                    _ => return Err(Erreur::new(AIDE)),
                };
                let meta = std::fs::metadata(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
                if meta.len() > 512 * 1024 * 1024 {
                    return Err(Erreur::new(format!("{fichier} : plus de 512 Mo, à couper")));
                }
                let copie = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
                let lue = copie_journal::lire_copie_entiere(&copie);
                let (vues, ignorees) = (&lue.vues, lue.ignorees);
                let chemin = std::path::Path::new(facteur::JOURNAL);
                let _verrou = match chemin.parent().filter(|d| d.is_dir()) {
                    Some(d) => Some(facteur::attendre_verrou(d, std::time::Duration::from_secs(120))?),
                    None => None,
                };
                let texte = match std::fs::read_to_string(chemin) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(Erreur::new(format!("{} : {e}", facteur::JOURNAL))),
                };
                let lu = plisur_facteur::journal::lire(plisur_facteur::journal::separer_ligne_coupee(&texte).0)
                    .map_err(|e| Erreur::new(format!("journal {} altéré, {e}", facteur::JOURNAL)))?;
                let b = copie_journal::comparer_copie(&lu, &lue, confirmation);
                for f in &b.fautes {
                    println!("CRITIQUE {f}");
                }
                if let Some((m, true)) = &b.restauration {
                    println!(
                        "INFO     restauration du {} confirmée : copie comparée en deux époques (tête restaurée : \
                         maillon {})",
                        plisur_admin::horloge::date_utc(m.restauration),
                        m.tete
                    );
                }
                if let Some((premier, dernier, nombre)) = b.perdus {
                    println!(
                        "AVERT    {nombre} remise(s) perdue(s) avec la restauration : maillons {premier} à {dernier}, \
                         reçus par la copie après la sauvegarde, absents du journal restauré"
                    );
                }
                if let Some((copie, tete)) = b.retard {
                    println!("AVERT    copie distante en retard : dernier maillon copié {copie}, journal au n° {tete}");
                }
                for (debut, fin) in b.manquants.iter().take(5) {
                    println!(
                        "AVERT    copie distante incomplète : n° {debut} à {fin} absents (perdus en route : syslog saturé, \
                         relais en panne ?)"
                    );
                }
                if b.manquants.len() > 5 {
                    println!(
                        "AVERT    … et {} autre(s) trou(s) dans la copie distante",
                        b.manquants.len().saturating_sub(5)
                    );
                }
                if vues.is_empty() {
                    println!("AVERT    aucune ligne plisur-journal v1 dans {fichier} : rien à comparer");
                }
                if b.retires > 0 {
                    println!("INFO     {} maillon(s) de la copie retirés depuis par la conservation", b.retires);
                }
                if ignorees > 0 {
                    println!("INFO     {ignorees} ligne(s) de {fichier} ignorée(s) (autre chose qu'un maillon)");
                }
                println!(
                    "BILAN    copie distante : {} maillon(s) identique(s) ; {} faute(s)",
                    b.identiques,
                    b.fautes.len()
                );
                Ok(if b.fautes.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) })
            }
            ["journal", "verifier"] => {
                exiger_root()?;
                let b = facteur::verifier_journal_sous_verrou(&racines, std::time::Duration::from_secs(120))?;
                for f in &b.fautes {
                    println!("CRITIQUE {f}");
                }
                if b.accuses_v1 > 0 {
                    println!(
                        "INFO     {} accusé(s) au format d'avant le 22/12 (Ed25519 seule), vérifiés avec leur clé",
                        b.accuses_v1
                    );
                }
                if !b.reculs.is_empty() {
                    println!(
                        "AVERT    {} recul(s) de l'heure entre deux remises : ces heures-là sont douteuses, la chaîne reste \
                         intacte (plisur-admin verifier en dit plus)",
                        b.reculs.len()
                    );
                }
                if b.retires > 0 {
                    println!(
                        "INFO     maillons 1 à {} retirés par la conservation (ancre en tête du journal)",
                        b.retires
                    );
                }
                println!(
                    "BILAN    journal : {} maillon(s), tête {} ; {} accusé(s) concordant(s) ; {} faute(s)",
                    b.maillons,
                    b.tete,
                    b.accuses,
                    b.fautes.len()
                );
                Ok(if b.fautes.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(2) })
            }
            ["accuse", "verifier", fichier] => {
                let cles = facteur::lire_cles(&racines);
                if cles.connues.is_empty() {
                    return Err(Erreur::new(format!(
                        "clé publique des accusés absente ({}) : plisur-admin facteur preparer",
                        facteur::fichier_cle_publique(&racines).display()
                    )));
                }
                let texte = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{fichier} : {e}")))?;
                let v = facteur::verifier_accuse(&texte, &cles).map_err(Erreur::new)?;
                let a = &v.accuse;
                println!("OK       accusé signé par le facteur de ce serveur");
                println!(
                    "         Signature     {}",
                    if v.version == 2 {
                        "hybride, Ed25519 + ML-DSA-65"
                    } else {
                        "Ed25519 seule (accusé d'avant le 22/12)"
                    }
                );
                if cles.connues.get(v.cle).is_some_and(|c| c.retiree_apres.is_some()) {
                    println!("         Clé           ancienne clé du facteur, remplacée depuis (rotation)");
                }
                println!("         Dépôt         {}", a.id);
                println!("         De → à        {} → {}", a.deposant, a.destinataire);
                println!("         Chiffré       {} octets, SHA-256 {}", a.taille, a.sha256);
                println!("         Remis le      {} (secondes depuis 1970, UTC)", a.remis_le);
                println!("         Journal       maillon {} ({})", a.maillon, a.empreinte_maillon);
                Ok(ExitCode::SUCCESS)
            }
            ["diagnostic", reste @ ..] => {
                exiger_root()?;
                let journal = match reste {
                    [] => None,
                    ["--journal-sshd", f] => Some(std::path::PathBuf::from(f)),
                    _ => return Err(Erreur::new(AIDE)),
                };
                let e = plisur_admin::diagnostic::rassembler(&racines, journal.as_deref());
                print!("{}", plisur_admin::diagnostic::rapport(&e));
                Ok(ExitCode::SUCCESS)
            }
            ["rouvrir"] => {
                exiger_root()?;
                for ligne in verifier::rouvrir(&racines)? {
                    println!("OK       {ligne}");
                }
                Ok(ExitCode::SUCCESS)
            }
            _ => Err(Erreur::new(AIDE)),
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
    eprintln!("plisur-admin : Linux seulement (Landlock, seccomp, comptes Unix) ; voir CONTRIBUTING.md");
    std::process::ExitCode::FAILURE
}
