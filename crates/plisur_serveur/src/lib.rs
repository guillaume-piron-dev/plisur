//! Programme `plisur-sftp` (lot 1.2, D8) : le shell de connexion des comptes Plisur.
//!
//! sshd lance le shell du compte sous la forme `plisur-sftp -c <ForceCommand>` (constat C4). Comme `git-shell`,
//! `plisur-sftp` n'accepte que sa propre commande, et seulement quand le client a demandé le sous-système SFTP :
//! un shell interactif, une commande distante (`ssh hôte ls`), un lancement en root ou par un compte qui n'est pas
//! un compte Plisur sont refusés **avant de lire le moindre octet du client**. Une erreur dans `sshd_config` ne peut
//! donc plus ouvrir de shell.
//!
//! Ce crate garde les vérifications en fonctions pures, testées sans privilèges ; `main.rs` ne fait que lire
//! `argv`, `SSH_ORIGINAL_COMMAND`, `/proc/self/status` et `/etc/passwd`, dans cet ordre.
//!
//! Linux seulement (doc 19) : sur un autre système, ce crate est vide et son programme s'arrête en le disant.
#![cfg(target_os = "linux")]

pub mod enfermement;

use plisur_sftp::{Droits, Session};
pub use plisur_stockage::Transport;
use plisur_stockage::{Configuration, StockageDisque};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// Commande forcée par `sshd_config` (`ForceCommand`), que sshd passe au shell après `-c`.
pub const COMMANDE_FORCEE: &str = "/usr/libexec/plisur/plisur-sftp";

/// Valeur de `SSH_ORIGINAL_COMMAND` quand le client a demandé le sous-système SFTP : sshd y met la commande de la
/// ligne `Subsystem sftp internal-sftp`. Sans cette variable, le client a demandé un shell ; avec une autre valeur,
/// une commande.
pub const SOUS_SYSTEME_SFTP: &str = "internal-sftp";

/// Pourquoi `plisur-sftp` refuse de servir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refus {
    /// Pas lancé par sshd avec la commande forcée : shell de connexion, `-c` absent ou autre commande.
    Appel,
    /// Le client n'a pas demandé le sous-système SFTP (shell interactif, `ssh hôte commande`).
    PasSftp,
    /// Identité du processus illisible ou incohérente (UID réel, effectif, sauvegardé et de fichiers différents).
    Identite,
    /// Lancé en root.
    Root,
    /// L'UID n'est pas celui d'un compte Plisur configuré (pas de nom, nom en double, profil absent ou illisible).
    CompteInconnu,
    /// L'enfermement par Landlock n'a pas pu être posé (noyau sans Landlock, espace du compte absent) : jamais de
    /// session sans lui (EXG-05).
    Enfermement,
    /// `PLISUR_TRANSPORT` porte une valeur inconnue (seul sshd la pose, par `SetEnv` : configuration à examiner).
    Transport,
    /// Trop de sessions ouvertes en même temps pour ce compte (EXG-16).
    TropDeSessions,
}

/// Sessions ouvertes en même temps, au plus, par compte. OpenSSH n'a pas de limite par compte ; un client qui transfère
/// en parallèle (rclone, WinSCP) en ouvre une dizaine.
pub const SESSIONS_MAX: usize = 64;

/// Prend une des [`SESSIONS_MAX`] places du compte : un verrou exclusif sur `.session_<n>`, dans son espace, tenu tant
/// que le fichier rendu reste ouvert et relâché par le noyau à la fin du processus, même tué net.
pub fn prendre_place(espace: &Path) -> Result<File, Refus> {
    for n in 0..SESSIONS_MAX {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let f = options.open(espace.join(format!(".session_{n:02}"))).map_err(|_| Refus::CompteInconnu)?;
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(std::fs::TryLockError::WouldBlock) => {}
            Err(std::fs::TryLockError::Error(_)) => return Err(Refus::CompteInconnu),
        }
    }
    Err(Refus::TropDeSessions)
}

impl Refus {
    /// Message envoyé au client (sshd le relaie sur la sortie d'erreur). Volontairement vague sur les causes
    /// internes : le détail ne regarde que l'administrateur.
    pub fn message(self) -> &'static str {
        match self {
            Refus::Appel | Refus::PasSftp => {
                "Ce compte ne donne accès qu'au transfert de fichiers Plisur (SFTP) : pas de shell, pas de commande."
            }
            Refus::TropDeSessions => {
                "Trop de sessions ouvertes en même temps pour ce compte : fermez-en, puis réessayez."
            }
            Refus::Identite | Refus::Root | Refus::CompteInconnu | Refus::Enfermement | Refus::Transport => {
                "Compte Plisur indisponible : contactez l'administrateur du serveur."
            }
        }
    }
}

/// Vérifie la façon dont sshd a lancé le programme (D8) : exactement `<argv0> -c COMMANDE_FORCEE`, et le
/// sous-système SFTP demandé par le client.
pub fn verifier_appel<I, A>(args: I, commande_origine: Option<&OsStr>) -> Result<(), Refus>
where
    I: IntoIterator<Item = A>,
    A: AsRef<OsStr>,
{
    let mut args = args.into_iter().skip(1);
    let option = args.next();
    let commande = args.next();
    let reste = args.next();
    match (option, commande, reste) {
        (Some(o), Some(c), None) if o.as_ref() == "-c" && c.as_ref() == COMMANDE_FORCEE => {}
        _ => return Err(Refus::Appel),
    }
    match commande_origine {
        Some(c) if c == SOUS_SYSTEME_SFTP => Ok(()),
        _ => Err(Refus::PasSftp),
    }
}

/// UID du processus d'après le contenu de `/proc/self/status`. Les quatre UID (réel, effectif, sauvegardé, de
/// système de fichiers) doivent être égaux, et différents de 0.
pub fn uid_depuis_status(status: &str) -> Result<u32, Refus> {
    let ligne = status.lines().find_map(|l| l.strip_prefix("Uid:")).ok_or(Refus::Identite)?;
    let uids = ligne
        .split_whitespace()
        .map(str::parse::<u32>)
        .collect::<Result<Vec<u32>, _>>()
        .map_err(|_| Refus::Identite)?;
    match uids.as_slice() {
        [0, 0, 0, 0] => Err(Refus::Root),
        [reel, effectif, sauve, fichiers] if reel == effectif && effectif == sauve && sauve == fichiers => Ok(*reel),
        _ => Err(Refus::Identite),
    }
}

/// Nom du compte dont l'UID est `uid`, d'après le contenu de `/etc/passwd`. Les comptes Plisur sont des comptes
/// locaux créés par `plisur-admin` ; un UID absent ou présent deux fois est refusé.
pub fn compte_depuis_passwd(passwd: &str, uid: u32) -> Result<String, Refus> {
    let mut trouves = passwd.lines().filter_map(|ligne| {
        let mut champs = ligne.split(':');
        let nom = champs.next()?;
        let _mot_de_passe = champs.next()?;
        let uid_ligne = champs.next()?.parse::<u32>().ok()?;
        (uid_ligne == uid && !nom.is_empty()).then_some(nom)
    });
    match (trouves.next(), trouves.next()) {
        (Some(nom), None) => Ok(nom.to_owned()),
        _ => Err(Refus::CompteInconnu),
    }
}

/// Emplacements de la configuration et des espaces des comptes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chemins {
    /// Configuration écrite par `plisur-admin` (`comptes/`, `relations/`, `destinataires/`).
    pub config: PathBuf,
    /// Espaces des comptes (`<compte>/sortie`, `entree`, `accuses`).
    pub comptes: PathBuf,
}

impl Chemins {
    /// Emplacements du serveur (doc 04 § 5).
    pub fn production() -> Self {
        Chemins { config: PathBuf::from("/etc/plisur"), comptes: PathBuf::from("/srv/plisur/comptes") }
    }
}

/// Ouvre la session SFTP de `compte` : son profil et ses relations sont lus maintenant ; les relations et les clés
/// des destinataires sont relues à chaque dépôt (EXG-28).
pub fn ouvrir_session(compte: &str, chemins: &Chemins) -> Result<Session<StockageDisque>, Refus> {
    ouvrir_session_par(compte, chemins, Transport::PostQuantique)
}

/// Par où la session arrive, d'après `PLISUR_TRANSPORT`, que seul sshd pose (`SetEnv`, prioritaire sur tout ce que le
/// client pourrait envoyer) : absente sur le port principal, `classique` sur celui de la dérogation D9.
pub fn transport_depuis_env(valeur: Option<&OsStr>) -> Result<Transport, Refus> {
    match valeur.map(|v| v.to_str()) {
        None => Ok(Transport::PostQuantique),
        Some(Some("classique")) => Ok(Transport::Classique),
        Some(Some("post-quantique")) => Ok(Transport::PostQuantique),
        Some(_) => Err(Refus::Transport),
    }
}

/// Comme [`ouvrir_session`], les dépôts portant la marque de `transport`.
pub fn ouvrir_session_par(
    compte: &str,
    chemins: &Chemins,
    transport: Transport,
) -> Result<Session<StockageDisque>, Refus> {
    let config = Configuration::new(&chemins.config);
    let profil = config.profil(compte).map_err(|_| Refus::CompteInconnu)?;
    let destinataires = config.relations(compte).map_err(|_| Refus::CompteInconnu)?;
    let stockage = StockageDisque::new(compte, &chemins.comptes, config)
        .map_err(|_| Refus::CompteInconnu)?
        .avec_transport(transport)
        .avec_quota(profil.quota);
    let droits = Droits {
        compte: compte.to_owned(),
        destinataires,
        reception: profil.reception,
        mode_plisur: profil.mode_plisur,
        taille_max_depot: profil.taille_max_depot,
    };
    Ok(Session::new(stockage, droits))
}
