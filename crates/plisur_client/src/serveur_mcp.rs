//! `plisur-mcp` : le serveur MCP du client Plisur (doc 16 § 3), pour un agent IA qui doit envoyer ou recevoir
//! des fichiers. L'application de l'agent le lance et lui parle sur l'entrée et la sortie standard :
//!
//! ```text
//! plisur-mcp [--dossier <d>] --envois <dossier> --recus <dossier>
//! ```
//!
//! Garde-fous et limites : [`plisur_client::mcp`]. Journal des actions de l'agent : `journal_agent.txt` dans le
//! dossier du client, une ligne par appel (heure, outil, arguments, issue). Rien n'est écrit sur la sortie standard
//! hors du protocole ; les erreurs de lancement vont sur la sortie d'erreur.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use plisur_client::Erreur;
use plisur_client::accuses::Remise;
use plisur_client::carnet::{Carnet, Etat};
use plisur_client::envoi::{ATTENTE, Envoi, hex};
use plisur_client::identite::Identite;
use plisur_client::mcp::{Actions, Preparation, Serveur};
use plisur_client::nom::nom_de_fichier_valide;
use plisur_client::ssh::{Connexion, DepotServeur, compte_valide};
use sha2::{Digest as _, Sha256};

const AIDE: &str = "usage : plisur-mcp [--dossier <d>] --envois <dossier> --recus <dossier>

Serveur MCP du client Plisur, pour un agent IA, sur l'entrée et la sortie standard : à déclarer dans l'application de
l'agent. L'agent n'envoie que des fichiers de --envois, à des contacts vérifiés, et vous confirmez chaque envoi dans
l'application. Ce qu'il reçoit est ouvert dans --recus, un autre dossier : un fichier reçu ne repart pas sans vous.
Journal des actions de l'agent : journal_agent.txt, dans le dossier du client.

Dossier : --dossier, sinon PLISUR_DOSSIER, sinon le dossier de données de votre compte.";

/// Journal des actions de l'agent, dans le dossier du client.
const JOURNAL: &str = "journal_agent.txt";
/// Fichiers listés au plus par `fichiers_a_envoyer`.
const LISTE_MAX: usize = 500;

fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn io(chemin: &Path, e: &std::io::Error) -> Erreur {
    Erreur::new(format!("{} : {e}", chemin.display()))
}

/// Le poste de l'utilisateur, vu par l'agent.
struct Poste {
    dossier: PathBuf,
    envois: PathBuf,
    recus: PathBuf,
    journal: std::fs::File,
}

/// Un dossier existant, en chemin canonique.
fn dossier_existant(d: &str, option: &str) -> Result<PathBuf, Erreur> {
    let c = std::fs::canonicalize(d).map_err(|e| Erreur::new(format!("{option} {d} : {e}")))?;
    if !c.is_dir() {
        return Err(Erreur::new(format!("{option} {d} : un dossier est attendu")));
    }
    Ok(c)
}

impl Poste {
    fn new(dossier: PathBuf, envois: &str, recus: &str) -> Result<Poste, Erreur> {
        let (envois, recus) = (dossier_existant(envois, "--envois")?, dossier_existant(recus, "--recus")?);
        if envois.starts_with(&recus) || recus.starts_with(&envois) {
            return Err(Erreur::new(
                "--envois et --recus doivent être deux dossiers séparés, ni l'un dans l'autre : un fichier reçu ne \
                 doit pas pouvoir repartir sans vous",
            ));
        }
        plisur_client::dossier::preparer(&dossier)?;
        let d = std::fs::canonicalize(&dossier).map_err(|e| io(&dossier, &e))?;
        if envois.starts_with(&d) || recus.starts_with(&d) || d.starts_with(&envois) {
            return Err(Erreur::new("--envois et --recus doivent être hors du dossier du client (et l'inverse)"));
        }
        // Le journal s'ouvre avant tout : sans lui, pas d'agent.
        let chemin = d.join(JOURNAL);
        let mut o = std::fs::OpenOptions::new();
        o.append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            o.mode(0o600);
        }
        let journal = o.open(&chemin).map_err(|e| io(&chemin, &e))?;
        Ok(Poste { dossier: d, envois, recus, journal })
    }

    fn connecter(&self, identite: &Identite) -> Result<Connexion, Erreur> {
        let serveur = plisur_client::ssh::Serveur::lire(&self.dossier)?;
        let cle = plisur_client::ssh::cle_ssh(&self.dossier, identite.nom())?;
        Connexion::connecter(&serveur, &cle)
    }

    /// Retire une copie en attente (seulement sous `mcp_attente`).
    fn retirer(&self, copie: &Path) {
        if let Some(d) = copie.parent().filter(|d| d.starts_with(self.dossier.join(ATTENTE))) {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// Copie `source` dans `vers` (réservée à l'utilisateur) ; rend la taille et le SHA-256 de la copie.
    fn copier(source: &Path, vers: &Path) -> Result<(u64, String), Erreur> {
        let mut entree = std::fs::File::open(source).map_err(|e| io(source, &e))?;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            o.mode(0o600);
        }
        let mut sortie = o.open(vers).map_err(|e| io(vers, &e))?;
        let (mut h, mut taille) = (Sha256::new(), 0u64);
        let mut tampon = vec![0u8; 1 << 16];
        loop {
            let n = entree.read(&mut tampon).map_err(|e| io(source, &e))?;
            let Some(lu) = tampon.get(..n).filter(|l| !l.is_empty()) else { break };
            h.update(lu);
            sortie.write_all(lu).map_err(|e| io(vers, &e))?;
            taille = taille.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        }
        sortie.sync_all().map_err(|e| io(vers, &e))?;
        Ok((taille, hex(&h.finalize())))
    }
}

impl Actions for Poste {
    fn contacts(&mut self) -> Result<String, Erreur> {
        let mut t = String::new();
        for c in Carnet::ouvrir(&self.dossier)?.lister()? {
            let etat = match c.etat {
                Etat::Verifie { .. } => "vérifié : peut recevoir",
                Etat::NonVerifie => "à vérifier : aucun envoi avant",
                Etat::CleChangee { .. } => "CLÉ CHANGÉE : aucun envoi avant une nouvelle vérification",
            };
            t.push_str(&format!("{} — {etat} — empreinte {}\n", c.carte.nom, c.carte.chiffres()));
        }
        Ok(if t.is_empty() { "Aucun contact.\n".to_owned() } else { t })
    }

    fn fichiers(&mut self) -> Result<String, Erreur> {
        let mut liste = Vec::new();
        for e in std::fs::read_dir(&self.envois).map_err(|e| io(&self.envois, &e))? {
            let e = e.map_err(|e| io(&self.envois, &e))?;
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            if let Some(nom) = e.file_name().to_str().filter(|n| m.is_file() && nom_de_fichier_valide(n)) {
                liste.push((nom.to_owned(), m.len()));
            }
        }
        liste.sort();
        let mut t: String =
            liste.iter().take(LISTE_MAX).map(|(nom, taille)| format!("{nom}  ({taille} octets)\n")).collect();
        if liste.len() > LISTE_MAX {
            t.push_str(&format!("… et {} autres\n", liste.len().saturating_sub(LISTE_MAX)));
        }
        Ok(if t.is_empty() { "Le dossier d'envoi est vide.\n".to_owned() } else { t })
    }

    fn preparer(&mut self, contact: &str, fichier: &str, compte: &str) -> Result<Preparation, Erreur> {
        if !nom_de_fichier_valide(fichier) {
            return Err(Erreur::new("« fichier » : le simple nom d'un fichier du dossier d'envoi, sans chemin"));
        }
        if !compte_valide(compte) {
            return Err(Erreur::new("« compte » invalide (minuscules, chiffres, - et _)"));
        }
        let carnet = Carnet::ouvrir(&self.dossier)?;
        let carte = carnet.pour_envoyer(contact)?.map_err(|r| Erreur::new(r.to_string()))?;
        let compte_nouveau = carnet.compte_propose(contact, compte)?;
        let source = self.envois.join(fichier);
        let m = std::fs::symlink_metadata(&source).map_err(|e| io(&source, &e))?;
        if !m.is_file() {
            return Err(Erreur::new(format!("{fichier} : pas un fichier ordinaire du dossier d'envoi")));
        }
        let g = plisur_signature::graine()?;
        let attente = self.dossier.join(ATTENTE).join(hex(g.get(..16).unwrap_or_default()));
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            b.mode(0o700);
        }
        b.create(&attente).map_err(|e| io(&attente, &e))?;
        let copie = attente.join(fichier);
        match Poste::copier(&source, &copie) {
            Ok((taille, sha256)) => Ok(Preparation {
                contact: contact.to_owned(),
                empreinte: carte.chiffres(),
                compte: compte.to_owned(),
                compte_nouveau,
                nom: fichier.to_owned(),
                taille,
                sha256,
                copie,
            }),
            Err(e) => {
                self.retirer(&copie);
                Err(e)
            }
        }
    }

    fn envoyer(&mut self, p: &Preparation) -> Result<String, Erreur> {
        let identite = Identite::lire(&self.dossier)?;
        let carnet = Carnet::ouvrir(&self.dossier)?;
        let mut envoi = match Envoi::nouveau(&self.dossier, &carnet, &p.contact, &p.copie, maintenant()) {
            Ok(e) => e,
            Err(e) => {
                self.retirer(&p.copie);
                return Err(e);
            }
        };
        if let Err(e) = envoi.vers_compte(&p.compte) {
            self.retirer(&p.copie);
            return Err(e);
        }
        let id = envoi.id().to_owned();
        let reprise = || {
            format!(
                "Envoi {id} interrompu ; le fichier confirmé reste sur le poste. Pour le finir, vous (pas l'agent) : \
                 plisur reprendre {id} --vers-serveur {} (ou plisur abandonner {id}, qui efface cette copie)",
                p.compte
            )
        };
        let mut connexion = self.connecter(&identite).map_err(|e| Erreur::new(format!("{e}\n{}", reprise())))?;
        let r = DepotServeur::new(&mut connexion, &p.compte)
            .map(|d| d.noter_dans(&self.dossier))
            .and_then(|mut d| envoi.poursuivre(&identite, &carnet, &mut d));
        connexion.fermer();
        match r {
            Ok(b) if b.termine => {
                self.retirer(&p.copie);
                Ok(format!(
                    "Envoi {id} : « {} » ({} octets) envoyé à {}, chiffré pour lui seul ({} morceau(x), manifeste \
                     signé). L'accusé de réception viendra quand il l'aura reçu (outil accuses).\n",
                    p.nom, p.taille, p.contact, b.total
                ))
            }
            Ok(_) => Err(Erreur::new(reprise())),
            Err(e) => Err(Erreur::new(format!("{e}\n{}", reprise()))),
        }
    }

    fn abandonner(&mut self, p: &Preparation) {
        self.retirer(&p.copie);
    }

    fn recevoir(&mut self) -> Result<String, Erreur> {
        let identite = Identite::lire(&self.dossier)?;
        let carnet = Carnet::ouvrir(&self.dossier)?;
        let mut connexion = self.connecter(&identite)?;
        let r = plisur_client::ssh::recevoir_et_ouvrir(
            &mut connexion,
            &identite,
            &carnet,
            &self.dossier,
            &self.recus,
            false,
            None,
        );
        connexion.fermer();
        let r = r?;
        let mut t = format!(
            "{} fichier(s) téléchargé(s), {} déjà là ; ouverts dans le dossier de réception, effacés du serveur : {}\n",
            r.reception.telecharges, r.reception.deja, r.effaces
        );
        t.push_str(&plisur_client::ouverture::texte(&r.ouverture));
        for a in &r.avis {
            t.push_str(&format!("AVIS     {a}\n"));
        }
        if let Some(e) = &r.reception.interrompue {
            t.push_str(&format!("INTERROMPUE : {e} ; le reste viendra à la prochaine réception\n"));
        }
        Ok(t)
    }

    fn accuses(&mut self) -> Result<String, Erreur> {
        let identite = Identite::lire(&self.dossier)?;
        let mut connexion = self.connecter(&identite)?;
        let r = plisur_client::accuses::relever(&mut connexion, &self.dossier);
        connexion.fermer();
        let r = r?;
        let envois = Envoi::noms(&self.dossier);
        let mut t = format!("{} accusé(s) téléchargé(s)\n", r.telecharges);
        for (id, b) in &r.envois {
            let nom = envois.get(id).map(String::as_str).unwrap_or("?");
            match b.remise() {
                Remise::Complete => t.push_str(&format!(
                    "REMIS    envoi {id} ({nom}) à {}, accusés signés vérifiés (maillon {} du journal)\n",
                    b.destinataire, b.maillon
                )),
                Remise::Coupe => t.push_str(&format!(
                    "COUPÉ    envoi {id} ({nom}) : {} dépôt(s) sur {} remis, mais l'envoi n'est pas complet : le \
                     destinataire ne peut pas encore l'ouvrir\n",
                    b.remis, b.deposes
                )),
                Remise::AutreCompte => t.push_str(&format!(
                    "AILLEURS envoi {id} ({nom}) : l'accusé est au nom du compte {}, pas de celui choisi ; la remise \
                     n'est pas prouvée\n",
                    b.destinataire
                )),
                Remise::EnAttente => {
                    t.push_str(&format!(
                        "ATTENTE  envoi {id} ({nom}) : {} dépôt(s) sur {} remis\n",
                        b.remis, b.deposes
                    ));
                }
            }
        }
        for (f, e) in &r.refuses {
            t.push_str(&format!("REFUSÉ   accusé {f} : {e}\n"));
        }
        Ok(t)
    }

    fn noter(&mut self, ligne: &str) {
        let texte = format!("{}\t{ligne}\n", maintenant());
        if let Err(e) = self.journal.write_all(texte.as_bytes()).and_then(|()| self.journal.sync_data()) {
            let _ = writeln!(std::io::stderr(), "plisur-mcp : journal des actions de l'agent : {e}");
        }
    }
}

fn lancer(args: &[String]) -> Result<(), Erreur> {
    let (mut dossier, mut envois, mut recus) = (None, None, None);
    let mut i = args.iter();
    while let Some(a) = i.next() {
        let mut valeur = || i.next().cloned().ok_or_else(|| Erreur::new(AIDE));
        match a.as_str() {
            "--dossier" if dossier.is_none() => dossier = Some(PathBuf::from(valeur()?)),
            "--envois" if envois.is_none() => envois = Some(valeur()?),
            "--recus" if recus.is_none() => recus = Some(valeur()?),
            _ => return Err(Erreur::new(AIDE)),
        }
    }
    let (Some(envois), Some(recus)) = (envois, recus) else { return Err(Erreur::new(AIDE)) };
    let dossier = match dossier {
        Some(d) => d,
        None => plisur_client::dossier::par_defaut()
            .ok_or_else(|| Erreur::new("dossier du client introuvable : précisez --dossier"))?,
    };
    let poste = Poste::new(dossier, &envois, &recus)?;
    Serveur::new(std::io::stdin().lock(), std::io::stdout().lock(), poste).tourner()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match lancer(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "plisur-mcp : {e}");
            ExitCode::FAILURE
        }
    }
}
