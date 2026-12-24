//! Session SFTP : une requête entre, une issue sort. Aucune requête, même hostile, ne fait paniquer la session ;
//! tout ce qui n'est pas explicitement permis est refusé.
//!
//! Cycle d'un dépôt : `OPEN` (écriture) → `WRITE` dans l'ordre → `CLOSE` (complet, pas encore remis) → remise au
//! destinataire, avec le manifeste, au premier de ces moments : `RENAME` du fichier (dernière étape des clients
//! qui déposent sous un nom temporaire, comme WinSCP avec `.filepart`), `OPEN` du dépôt suivant, fin de session.
//! Un dépôt incomplet (déconnexion, écriture refusée) est abandonné : rien n'en reste.
//!
//! `fsync@openssh.com` sur la poignée d'un dépôt (annoncé dans `SSH_FXP_VERSION`) demande la remise **à la fermeture**
//! : le `CLOSE` ne répond « OK » qu'une fois le dépôt remis, manifeste écrit. C'est ce qu'utilise le client Plisur pour
//! savoir qu'un morceau est en sûreté avant de passer au suivant, même si le serveur tombe juste après (un dépôt
//! « complet, pas encore remis » n'existe que dans la mémoire de la session). Un dépôt ainsi remis ne se renomme plus.

use crate::date::date_ls;
use crate::stockage::{Depot, DepotTermine, ErreurStockage, FichierLisible, Lecture, Manifeste, Stockage};
use crate::{Droits, Emplacement, Zone};
use plisur_protocole::{
    Attributs, CodeStatut, EntreeNom, Reponse, Requete, VERSION_SFTP, drapeaux_ouverture, valider_chemin,
};
use std::collections::BTreeMap;

/// Extension d'OpenSSH reprise par Plisur : remise du dépôt à sa fermeture.
pub const EXTENSION_FSYNC: &str = "fsync@openssh.com";

/// Poignées ouvertes en même temps, au plus.
pub const MAX_POIGNEES: usize = 32;
/// Dépôts dans une même session, au plus.
pub const MAX_DEPOTS_SESSION: usize = 10_000;
/// Octets rendus au plus par `SSH_FXP_READ` (SFTP permet de rendre moins que demandé).
pub const LECTURE_MAX: u32 = 65_536;
/// Entrées par réponse `SSH_FXP_NAME`.
const ENTREES_PAR_LOT: usize = 100;

const MODE_DOSSIER: u32 = 0o040_700;
const MODE_DEPOT: u32 = 0o100_600;
const MODE_LISIBLE: u32 = 0o100_400;
const MASQUE_TYPE: u32 = 0o170_000;

/// Ce que la boucle de lecture doit faire après une requête.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// Envoyer cette réponse et continuer.
    Repondre(Reponse),
    /// Erreur de protocole : fermer la session sans répondre.
    Fermer(&'static str),
}

/// Ce que la session a fait des dépôts, pour le journal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Dépôts remis au destinataire.
    pub remis: usize,
    /// Dépôts abandonnés : incomplets, refusés ou supprimés par le client avant remise.
    pub abandonnes: usize,
    /// Dépôts complets dont le manifeste n'a pas pu être écrit.
    pub en_echec: usize,
}

type Refus = (CodeStatut, String);

/// Nom sous lequel un client pose un fichier en cours avant de le renommer : `.filepart` (WinSCP), `.partial` (rclone).
/// Un tel dépôt n'est remis qu'une fois renommé : sans renommage, le transfert a été interrompu ou annulé.
fn nom_temporaire(nom: &str) -> bool {
    let nom = nom.to_ascii_lowercase();
    nom.ends_with(".filepart") || nom.ends_with(".partial")
}

fn refus(code: CodeStatut, message: &str) -> Refus {
    (code, message.to_owned())
}

fn de_stockage(e: ErreurStockage) -> Refus {
    (e.code, e.message)
}

fn ok(id: u32) -> Reponse {
    Reponse::statut(id, CodeStatut::Ok, "")
}

fn introuvable() -> Refus {
    refus(CodeStatut::NoSuchFile, "aucun fichier ni dossier à cet endroit")
}

fn poignee_inconnue() -> Refus {
    refus(CodeStatut::Failure, "poignée inconnue")
}

enum Etat<T> {
    Ouvert,
    Termine(T),
    Remis,
    Abandonne,
}

struct DepotSession<T> {
    zone: Zone,
    destinataire: String,
    nom: String,
    taille: u64,
    date: Option<u32>,
    etat: Etat<T>,
}

impl<T> DepotSession<T> {
    /// Vrai si le dépôt est visible et occupe son nom (tout sauf abandonné).
    fn designe(&self, zone: Zone, destinataire: &str, nom: &str) -> bool {
        !matches!(self.etat, Etat::Abandonne)
            && self.zone == zone
            && self.destinataire == destinataire
            && self.nom == nom
    }
}

enum Poignee<S: Stockage> {
    Repertoire {
        reste: Vec<EntreeNom>,
    },
    /// `remettre_a_la_fermeture` : le client a demandé `fsync@openssh.com`.
    Ecriture {
        depot: S::Depot,
        index: usize,
        position: u64,
        en_erreur: bool,
        remettre_a_la_fermeture: bool,
    },
    Lecture {
        lecture: S::Lecture,
        fichier: FichierLisible,
    },
}

type Termine<S> = <<S as Stockage>::Depot as Depot>::Termine;

/// Une session SFTP pour un compte déjà authentifié par OpenSSH.
pub struct Session<S: Stockage> {
    stockage: S,
    droits: Droits,
    initialisee: bool,
    poignees: BTreeMap<u32, Poignee<S>>,
    prochaine_poignee: u32,
    depots: Vec<DepotSession<Termine<S>>>,
    bilan: Bilan,
}

fn attrs_dossier() -> Attributs {
    Attributs { permissions: Some(MODE_DOSSIER), ..Attributs::default() }
}

fn attrs_depot<T>(d: &DepotSession<T>) -> Attributs {
    Attributs {
        taille: Some(d.taille),
        permissions: Some(MODE_DEPOT),
        dates: d.date.map(|m| (m, m)),
        ..Attributs::default()
    }
}

fn attrs_lisible(f: &FichierLisible) -> Attributs {
    Attributs {
        taille: Some(f.taille),
        permissions: Some(MODE_LISIBLE),
        dates: Some((f.date, f.date)),
        ..Attributs::default()
    }
}

fn mode_texte(mode: u32) -> String {
    let type_fichier = if mode & MASQUE_TYPE == 0o040_000 { 'd' } else { '-' };
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    std::iter::once(type_fichier).chain(bits.iter().map(|&(bit, c)| if mode & bit == 0 { '-' } else { c })).collect()
}

/// Entrée de liste, avec une ligne à la façon de `ls -l` (certains clients l'analysent).
fn entree(nom: &str, attrs: Attributs, compte: &str) -> EntreeNom {
    let mode = mode_texte(attrs.permissions.unwrap_or(0));
    let taille = attrs.taille.unwrap_or(0);
    let date = attrs.dates.map_or_else(|| date_ls(0), |(_, m)| date_ls(m));
    let nom_long = format!("{mode}    1 {compte:<8} {compte:<8} {taille:>8} {date} {nom}");
    EntreeNom { nom: nom.as_bytes().to_vec(), nom_long: nom_long.into_bytes(), attrs }
}

fn numero(handle: &[u8]) -> Result<u32, Refus> {
    <[u8; 4]>::try_from(handle).map(u32::from_be_bytes).map_err(|_| poignee_inconnue())
}

impl<S: Stockage> Session<S> {
    /// Nouvelle session ; le client doit commencer par `SSH_FXP_INIT`.
    pub fn new(stockage: S, droits: Droits) -> Self {
        Session {
            stockage,
            droits,
            initialisee: false,
            poignees: BTreeMap::new(),
            prochaine_poignee: 0,
            depots: Vec::new(),
            bilan: Bilan::default(),
        }
    }

    /// Vrai une fois `SSH_FXP_INIT` reçu.
    pub fn initialisee(&self) -> bool {
        self.initialisee
    }

    /// Traite une requête décodée.
    pub fn traiter(&mut self, requete: Requete) -> Issue {
        if !self.initialisee {
            return match requete {
                Requete::Init { .. } => {
                    self.initialisee = true;
                    Issue::Repondre(Reponse::Version {
                        version: VERSION_SFTP,
                        extensions: vec![(EXTENSION_FSYNC.to_owned(), "1".to_owned())],
                    })
                }
                _ => Issue::Fermer("requête reçue avant SSH_FXP_INIT"),
            };
        }
        let Some(id) = requete.id() else {
            return Issue::Fermer("SSH_FXP_INIT reçu deux fois");
        };
        let resultat = match requete {
            Requete::Init { .. } => return Issue::Fermer("SSH_FXP_INIT reçu deux fois"),
            Requete::Realpath { chemin, .. } => Self::realpath(id, &chemin),
            Requete::Stat { chemin, .. } | Requete::Lstat { chemin, .. } => self.stat(id, &chemin),
            Requete::Fstat { handle, .. } => self.fstat(id, &handle),
            Requete::Opendir { chemin, .. } => self.opendir(id, &chemin),
            Requete::Readdir { handle, .. } => self.readdir(id, &handle),
            Requete::Open { chemin, drapeaux, attrs, .. } => self.open(id, &chemin, drapeaux, &attrs),
            Requete::Write { handle, decalage, donnees, .. } => self.write(id, &handle, decalage, &donnees),
            Requete::Read { handle, decalage, longueur, .. } => self.read(id, &handle, decalage, longueur),
            Requete::Close { handle, .. } => self.close(id, &handle),
            Requete::Setstat { chemin, attrs, .. } => self.setstat(id, &chemin, &attrs),
            Requete::Fsetstat { handle, attrs, .. } => self.fsetstat(id, &handle, &attrs),
            Requete::Rename { ancien, nouveau, .. } => self.rename(id, &ancien, &nouveau),
            Requete::Remove { chemin, .. } => self.remove(id, &chemin),
            Requete::Mkdir { .. } | Requete::Rmdir { .. } => {
                Err(refus(CodeStatut::PermissionDenied, "les dossiers de Plisur ne se créent ni ne se suppriment"))
            }
            Requete::Symlink { .. } | Requete::Readlink { .. } => {
                Err(refus(CodeStatut::OpUnsupported, "pas de lien symbolique dans Plisur"))
            }
            Requete::Extended { nom, donnees, .. } if nom == EXTENSION_FSYNC => self.fsync(id, &donnees),
            Requete::Extended { .. } => Err(refus(CodeStatut::OpUnsupported, "extension non prise en charge")),
        };
        Issue::Repondre(resultat.unwrap_or_else(|(code, message)| Reponse::statut(id, code, &message)))
    }

    /// Fin de session (le client s'est déconnecté) : dépôts incomplets, ou jamais renommés depuis leur nom temporaire,
    /// abandonnés ; dépôts complets remis.
    pub fn terminer(mut self) -> Bilan {
        let poignees = std::mem::take(&mut self.poignees);
        for poignee in poignees.into_values() {
            if let Poignee::Ecriture { depot, index, .. } = poignee {
                depot.abandonner();
                if let Some(d) = self.depots.get_mut(index) {
                    d.etat = Etat::Abandonne;
                }
                self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
            }
        }
        // Les échecs de remise sont comptés dans le bilan ; il n'y a plus personne à qui répondre.
        let _ = self.remettre_termines();
        for d in &mut self.depots {
            match std::mem::replace(&mut d.etat, Etat::Abandonne) {
                Etat::Termine(t) => {
                    t.abandonner();
                    self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                }
                autre => d.etat = autre,
            }
        }
        self.bilan
    }

    // --- Vue -----------------------------------------------------------------------------------------------

    fn zone_visible(&self, zone: Zone) -> bool {
        match zone {
            Zone::Envoyer | Zone::Accuses => true,
            Zone::Plisur => self.droits.mode_plisur,
            Zone::Recus => self.droits.reception,
        }
    }

    fn visible(&self, e: &Emplacement) -> bool {
        match e {
            Emplacement::Racine => true,
            Emplacement::Zone(z) | Emplacement::Fichier(z, _) => self.zone_visible(*z),
            Emplacement::Destinataire(z, d) | Emplacement::Depot(z, d, _) => {
                self.zone_visible(*z) && self.droits.destinataires.contains(d)
            }
        }
    }

    fn emplacement(&self, chemin: &[u8]) -> Result<Emplacement, Refus> {
        let composants = valider_chemin(chemin).map_err(|e| (CodeStatut::Failure, format!("chemin refusé : {e}")))?;
        match Emplacement::depuis_composants(&composants) {
            Some(e) if self.visible(&e) => Ok(e),
            _ => Err(introuvable()),
        }
    }

    fn index_depot(&self, zone: Zone, destinataire: &str, nom: &str) -> Option<usize> {
        self.depots.iter().position(|d| d.designe(zone, destinataire, nom))
    }

    fn attributs(&mut self, e: &Emplacement) -> Result<Attributs, Refus> {
        match e {
            Emplacement::Racine | Emplacement::Zone(_) | Emplacement::Destinataire(..) => Ok(attrs_dossier()),
            Emplacement::Depot(z, d, n) => {
                self.index_depot(*z, d, n).and_then(|i| self.depots.get(i)).map(attrs_depot).ok_or_else(introuvable)
            }
            Emplacement::Fichier(z, n) => match self.stockage.infos(*z, n).map_err(de_stockage)? {
                Some(f) => Ok(attrs_lisible(&f)),
                None => Err(introuvable()),
            },
        }
    }

    // --- Poignées ------------------------------------------------------------------------------------------

    fn reserver_poignee(&self) -> Result<u32, Refus> {
        if self.poignees.len() >= MAX_POIGNEES {
            return Err(refus(CodeStatut::Failure, "trop de fichiers ouverts en même temps"));
        }
        if self.prochaine_poignee == u32::MAX {
            return Err(refus(CodeStatut::Failure, "session trop longue, reconnectez-vous"));
        }
        Ok(self.prochaine_poignee)
    }

    fn inserer_poignee(&mut self, numero: u32, poignee: Poignee<S>) -> Vec<u8> {
        self.prochaine_poignee = numero.saturating_add(1);
        self.poignees.insert(numero, poignee);
        numero.to_be_bytes().to_vec()
    }

    // --- Requêtes ------------------------------------------------------------------------------------------

    fn realpath(id: u32, chemin: &[u8]) -> Result<Reponse, Refus> {
        let composants = valider_chemin(chemin).map_err(|e| (CodeStatut::Failure, format!("chemin refusé : {e}")))?;
        let absolu = format!("/{}", composants.join("/"));
        Ok(Reponse::Name {
            id,
            entrees: vec![EntreeNom {
                nom: absolu.clone().into_bytes(),
                nom_long: absolu.into_bytes(),
                attrs: Attributs::default(),
            }],
        })
    }

    fn stat(&mut self, id: u32, chemin: &[u8]) -> Result<Reponse, Refus> {
        let e = self.emplacement(chemin)?;
        Ok(Reponse::Attrs { id, attrs: self.attributs(&e)? })
    }

    fn fstat(&mut self, id: u32, handle: &[u8]) -> Result<Reponse, Refus> {
        let attrs = match self.poignees.get(&numero(handle)?) {
            None => return Err(poignee_inconnue()),
            Some(Poignee::Repertoire { .. }) => attrs_dossier(),
            Some(Poignee::Lecture { fichier, .. }) => attrs_lisible(fichier),
            Some(Poignee::Ecriture { index, .. }) => self.depots.get(*index).map(attrs_depot).unwrap_or_default(),
        };
        Ok(Reponse::Attrs { id, attrs })
    }

    fn opendir(&mut self, id: u32, chemin: &[u8]) -> Result<Reponse, Refus> {
        let e = self.emplacement(chemin)?;
        let numero = self.reserver_poignee()?;
        let compte = self.droits.compte.clone();
        let entrees: Vec<EntreeNom> = match &e {
            Emplacement::Racine => Zone::TOUTES
                .into_iter()
                .filter(|z| self.zone_visible(*z))
                .map(|z| entree(z.nom(), attrs_dossier(), &compte))
                .collect(),
            Emplacement::Zone(z) if z.est_depot() => {
                self.droits.destinataires.iter().map(|d| entree(d, attrs_dossier(), &compte)).collect()
            }
            Emplacement::Zone(z) => self
                .stockage
                .lister(*z)
                .map_err(de_stockage)?
                .iter()
                .map(|f| entree(&f.nom, attrs_lisible(f), &compte))
                .collect(),
            Emplacement::Destinataire(z, d) => self
                .depots
                .iter()
                .filter(|x| !matches!(x.etat, Etat::Abandonne) && x.zone == *z && x.destinataire == *d)
                .map(|x| entree(&x.nom, attrs_depot(x), &compte))
                .collect(),
            Emplacement::Depot(..) | Emplacement::Fichier(..) => {
                return Err(refus(CodeStatut::Failure, "ce n'est pas un dossier"));
            }
        };
        let handle = self.inserer_poignee(numero, Poignee::Repertoire { reste: entrees });
        Ok(Reponse::Handle { id, handle })
    }

    fn readdir(&mut self, id: u32, handle: &[u8]) -> Result<Reponse, Refus> {
        match self.poignees.get_mut(&numero(handle)?) {
            Some(Poignee::Repertoire { reste }) => {
                if reste.is_empty() {
                    return Err(refus(CodeStatut::Eof, "fin du dossier"));
                }
                let lot: Vec<EntreeNom> = reste.drain(..reste.len().min(ENTREES_PAR_LOT)).collect();
                Ok(Reponse::Name { id, entrees: lot })
            }
            Some(_) => Err(refus(CodeStatut::Failure, "cette poignée n'est pas un dossier")),
            None => Err(poignee_inconnue()),
        }
    }

    fn open(&mut self, id: u32, chemin: &[u8], drapeaux: u32, attrs: &Attributs) -> Result<Reponse, Refus> {
        match self.emplacement(chemin)? {
            Emplacement::Depot(zone, destinataire, nom) => {
                self.ouvrir_depot(id, (zone, destinataire, nom), drapeaux, attrs)
            }
            Emplacement::Fichier(zone, nom) => self.ouvrir_lecture(id, zone, &nom, drapeaux),
            _ => Err(refus(CodeStatut::Failure, "un dossier ne s'ouvre pas comme un fichier")),
        }
    }

    fn ouvrir_depot(
        &mut self,
        id: u32,
        (zone, destinataire, nom): (Zone, String, String),
        drapeaux: u32,
        attrs: &Attributs,
    ) -> Result<Reponse, Refus> {
        use drapeaux_ouverture::{AJOUT, ECRITURE, EXCLUSIF, LECTURE};
        if drapeaux & ECRITURE == 0 || drapeaux & (LECTURE | AJOUT) != 0 {
            return Err(refus(CodeStatut::PermissionDenied, "dépôt en écriture seule, depuis le début du fichier"));
        }
        let numero = self.reserver_poignee()?;
        if let Some(i) = self.index_depot(zone, &destinataire, &nom) {
            if drapeaux & EXCLUSIF != 0 {
                return Err(refus(CodeStatut::Failure, "un fichier de ce nom existe déjà"));
            }
            self.remplacer(i)?;
        }
        if self.depots.len() >= MAX_DEPOTS_SESSION {
            return Err(refus(CodeStatut::Failure, "trop de dépôts dans cette session, reconnectez-vous"));
        }
        if !self.stockage.relation_active(zone, &destinataire).map_err(de_stockage)? {
            return Err(refus(CodeStatut::PermissionDenied, "vous ne pouvez plus déposer pour ce destinataire"));
        }
        self.remettre_termines()?;
        let depot = self.stockage.ouvrir_depot(zone, &destinataire).map_err(de_stockage)?;
        let index = self.depots.len();
        self.depots.push(DepotSession {
            zone,
            destinataire,
            nom,
            taille: 0,
            date: attrs.dates.map(|(_, m)| m),
            etat: Etat::Ouvert,
        });
        let handle = self.inserer_poignee(
            numero,
            Poignee::Ecriture { depot, index, position: 0, en_erreur: false, remettre_a_la_fermeture: false },
        );
        Ok(Reponse::Handle { id, handle })
    }

    /// Le client redépose un nom déjà déposé dans cette session : l'ancien dépôt, complet mais pas encore remis,
    /// est abandonné. Un dépôt déjà remis ne se remplace pas : il est chez le destinataire.
    fn remplacer(&mut self, index: usize) -> Result<(), Refus> {
        let Some(d) = self.depots.get_mut(index) else { return Ok(()) };
        match std::mem::replace(&mut d.etat, Etat::Abandonne) {
            Etat::Termine(t) => {
                t.abandonner();
                self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                Ok(())
            }
            Etat::Ouvert => {
                d.etat = Etat::Ouvert;
                Err(refus(CodeStatut::Failure, "ce fichier est encore en cours d'écriture"))
            }
            Etat::Remis => {
                d.etat = Etat::Remis;
                Err(refus(CodeStatut::Failure, "déjà remis au destinataire : déposez-le sous un autre nom"))
            }
            Etat::Abandonne => Ok(()),
        }
    }

    fn ouvrir_lecture(&mut self, id: u32, zone: Zone, nom: &str, drapeaux: u32) -> Result<Reponse, Refus> {
        if drapeaux != drapeaux_ouverture::LECTURE {
            return Err(refus(CodeStatut::PermissionDenied, "lecture seule"));
        }
        let numero = self.reserver_poignee()?;
        let (lecture, fichier) = self.stockage.ouvrir_lecture(zone, nom).map_err(de_stockage)?;
        let handle = self.inserer_poignee(numero, Poignee::Lecture { lecture, fichier });
        Ok(Reponse::Handle { id, handle })
    }

    fn write(&mut self, id: u32, handle: &[u8], decalage: u64, donnees: &[u8]) -> Result<Reponse, Refus> {
        let taille_max = self.droits.taille_max_depot;
        let Some(Poignee::Ecriture { depot, index, position, en_erreur, .. }) = self.poignees.get_mut(&numero(handle)?)
        else {
            return Err(refus(CodeStatut::Failure, "poignée inconnue ou non ouverte en écriture"));
        };
        if *en_erreur {
            return Err(refus(CodeStatut::Failure, "dépôt déjà en erreur : fermez-le et recommencez"));
        }
        if decalage != *position {
            *en_erreur = true;
            return Err(refus(
                CodeStatut::Failure,
                "écriture hors séquence : la reprise d'un transfert n'est pas possible, recommencez le dépôt",
            ));
        }
        let fin =
            u64::try_from(donnees.len()).ok().and_then(|n| position.checked_add(n)).filter(|fin| *fin <= taille_max);
        let Some(fin) = fin else {
            *en_erreur = true;
            return Err(refus(CodeStatut::Failure, "dépôt trop volumineux pour ce compte"));
        };
        if let Err(e) = depot.ecrire(donnees) {
            *en_erreur = true;
            return Err(de_stockage(e));
        }
        *position = fin;
        if let Some(d) = self.depots.get_mut(*index) {
            d.taille = fin;
        }
        Ok(ok(id))
    }

    fn read(&mut self, id: u32, handle: &[u8], decalage: u64, longueur: u32) -> Result<Reponse, Refus> {
        let Some(Poignee::Lecture { lecture, .. }) = self.poignees.get_mut(&numero(handle)?) else {
            return Err(refus(CodeStatut::Failure, "poignée inconnue ou non ouverte en lecture"));
        };
        let donnees = lecture.lire(decalage, longueur.min(LECTURE_MAX)).map_err(de_stockage)?;
        if donnees.is_empty() {
            return Err(refus(CodeStatut::Eof, "fin du fichier"));
        }
        Ok(Reponse::Data { id, donnees })
    }

    fn close(&mut self, id: u32, handle: &[u8]) -> Result<Reponse, Refus> {
        match self.poignees.remove(&numero(handle)?) {
            None => Err(poignee_inconnue()),
            Some(Poignee::Repertoire { .. } | Poignee::Lecture { .. }) => Ok(ok(id)),
            Some(Poignee::Ecriture { depot, index, en_erreur, remettre_a_la_fermeture, .. }) => {
                let Some(d) = self.depots.get_mut(index) else {
                    depot.abandonner();
                    return Err(refus(CodeStatut::Failure, "dépôt introuvable"));
                };
                if en_erreur {
                    depot.abandonner();
                    d.etat = Etat::Abandonne;
                    self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                    return Err(refus(CodeStatut::Failure, "dépôt incomplet : abandonné, rien n'a été transmis"));
                }
                match depot.terminer() {
                    Ok(t) => {
                        d.etat = Etat::Termine(t);
                        if remettre_a_la_fermeture && !nom_temporaire(&d.nom) {
                            self.remettre(index)?;
                        }
                        Ok(ok(id))
                    }
                    Err(e) => {
                        d.etat = Etat::Abandonne;
                        self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                        Err(de_stockage(e))
                    }
                }
            }
        }
    }

    /// `fsync@openssh.com` : la donnée est la poignée, en chaîne SSH (longueur sur 4 octets, puis les octets).
    fn fsync(&mut self, id: u32, donnees: &[u8]) -> Result<Reponse, Refus> {
        let mal_forme = || refus(CodeStatut::BadMessage, "fsync@openssh.com mal formé");
        let (longueur, handle) = donnees.split_first_chunk::<4>().ok_or_else(mal_forme)?;
        if usize::try_from(u32::from_be_bytes(*longueur)).ok() != Some(handle.len()) {
            return Err(mal_forme());
        }
        match self.poignees.get_mut(&numero(handle)?) {
            Some(Poignee::Ecriture { remettre_a_la_fermeture, .. }) => {
                *remettre_a_la_fermeture = true;
                Ok(ok(id))
            }
            // Rien à mettre en sûreté pour une lecture.
            Some(Poignee::Lecture { .. } | Poignee::Repertoire { .. }) => Ok(ok(id)),
            None => Err(poignee_inconnue()),
        }
    }

    fn setstat(&mut self, id: u32, chemin: &[u8], attrs: &Attributs) -> Result<Reponse, Refus> {
        let Emplacement::Depot(zone, destinataire, nom) = self.emplacement(chemin)? else {
            return Err(refus(CodeStatut::PermissionDenied, "attributs non modifiables ici"));
        };
        let index = self.index_depot(zone, &destinataire, &nom).ok_or_else(introuvable)?;
        self.appliquer_attributs(index, attrs)?;
        Ok(ok(id))
    }

    fn fsetstat(&mut self, id: u32, handle: &[u8], attrs: &Attributs) -> Result<Reponse, Refus> {
        let index = match self.poignees.get(&numero(handle)?) {
            Some(Poignee::Ecriture { index, .. }) => *index,
            Some(_) => return Err(refus(CodeStatut::PermissionDenied, "attributs non modifiables ici")),
            None => return Err(poignee_inconnue()),
        };
        self.appliquer_attributs(index, attrs)?;
        Ok(ok(id))
    }

    /// Seule la date de modification d'un dépôt pas encore remis est retenue (elle va dans le manifeste). Les
    /// droits et le propriétaire demandés sont ignorés : le stockage les fixe. La taille ne se change pas.
    fn appliquer_attributs(&mut self, index: usize, attrs: &Attributs) -> Result<(), Refus> {
        if attrs.taille.is_some() {
            return Err(refus(CodeStatut::PermissionDenied, "la taille d'un dépôt ne se modifie pas"));
        }
        let d = self.depots.get_mut(index).ok_or_else(introuvable)?;
        if let (Some((_, m)), Etat::Ouvert | Etat::Termine(_)) = (attrs.dates, &d.etat) {
            d.date = Some(m);
        }
        Ok(())
    }

    fn rename(&mut self, id: u32, ancien: &[u8], nouveau: &[u8]) -> Result<Reponse, Refus> {
        let (Emplacement::Depot(z1, d1, n1), Emplacement::Depot(z2, d2, n2)) =
            (self.emplacement(ancien)?, self.emplacement(nouveau)?)
        else {
            return Err(refus(
                CodeStatut::PermissionDenied,
                "seul un fichier que vous venez de déposer peut être renommé",
            ));
        };
        if z1 != z2 || d1 != d2 {
            return Err(refus(CodeStatut::PermissionDenied, "un dépôt ne change pas de destinataire"));
        }
        let index = self
            .index_depot(z1, &d1, &n1)
            .ok_or_else(|| refus(CodeStatut::NoSuchFile, "aucun dépôt de ce nom dans cette session"))?;
        if self.index_depot(z2, &d2, &n2).is_some() {
            return Err(refus(CodeStatut::Failure, "un fichier de ce nom existe déjà"));
        }
        let d = self.depots.get_mut(index).ok_or_else(introuvable)?;
        match d.etat {
            Etat::Termine(_) => d.nom = n2,
            Etat::Ouvert => return Err(refus(CodeStatut::Failure, "fermez le fichier avant de le renommer")),
            Etat::Remis | Etat::Abandonne => {
                return Err(refus(CodeStatut::PermissionDenied, "déjà remis au destinataire"));
            }
        }
        self.remettre(index)?;
        Ok(ok(id))
    }

    fn remove(&mut self, id: u32, chemin: &[u8]) -> Result<Reponse, Refus> {
        let (zone, destinataire, nom) = match self.emplacement(chemin)? {
            Emplacement::Depot(zone, destinataire, nom) => (zone, destinataire, nom),
            // Le destinataire efface ce qu'il a reçu et ouvert ; les accusés, eux, se gardent.
            Emplacement::Fichier(Zone::Recus, nom) if self.droits.reception => {
                if self.poignees.values().any(|p| matches!(p, Poignee::Lecture { fichier, .. } if fichier.nom == nom)) {
                    return Err(refus(CodeStatut::Failure, "fichier encore ouvert en lecture"));
                }
                self.stockage.supprimer(Zone::Recus, &nom).map_err(de_stockage)?;
                return Ok(ok(id));
            }
            _ => return Err(refus(CodeStatut::PermissionDenied, "rien ne se supprime ici")),
        };
        let index = self.index_depot(zone, &destinataire, &nom).ok_or_else(introuvable)?;
        let d = self.depots.get_mut(index).ok_or_else(introuvable)?;
        match std::mem::replace(&mut d.etat, Etat::Abandonne) {
            Etat::Termine(t) => {
                t.abandonner();
                self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                Ok(ok(id))
            }
            autre => {
                d.etat = autre;
                Err(refus(
                    CodeStatut::PermissionDenied,
                    "impossible de le retirer : déjà remis au destinataire ou encore ouvert",
                ))
            }
        }
    }

    // --- Remise --------------------------------------------------------------------------------------------

    fn remettre(&mut self, index: usize) -> Result<(), Refus> {
        let Some(d) = self.depots.get_mut(index) else { return Ok(()) };
        if !matches!(d.etat, Etat::Termine(_)) {
            return Ok(());
        }
        // Confiance zéro : la relation est revérifiée au moment de la remise, pas seulement à l'ouverture. Un dépôt
        // complet dont la relation a été retirée entre-temps n'est pas remis.
        let relation = self.stockage.relation_active(d.zone, &d.destinataire);
        let Etat::Termine(t) = std::mem::replace(&mut d.etat, Etat::Remis) else { return Ok(()) };
        match relation {
            Ok(true) => {}
            Ok(false) => {
                t.abandonner();
                d.etat = Etat::Abandonne;
                self.bilan.abandonnes = self.bilan.abandonnes.saturating_add(1);
                return Err((
                    CodeStatut::PermissionDenied,
                    format!("« {} » n'a pas été remis : vous ne pouvez plus déposer pour ce destinataire", d.nom),
                ));
            }
            Err(e) => {
                t.abandonner();
                d.etat = Etat::Abandonne;
                self.bilan.en_echec = self.bilan.en_echec.saturating_add(1);
                return Err((e.code, format!("« {} » n'a pas pu être remis : {}", d.nom, e.message)));
            }
        }
        let manifeste = Manifeste { nom: d.nom.clone(), taille: d.taille, date_modification: d.date };
        match t.remettre(&manifeste) {
            Ok(()) => {
                self.bilan.remis = self.bilan.remis.saturating_add(1);
                Ok(())
            }
            Err(e) => {
                d.etat = Etat::Abandonne;
                self.bilan.en_echec = self.bilan.en_echec.saturating_add(1);
                Err((e.code, format!("« {} » n'a pas pu être remis : {}", d.nom, e.message)))
            }
        }
    }

    fn remettre_termines(&mut self) -> Result<(), Refus> {
        let mut premier_echec = None;
        for index in 0..self.depots.len() {
            // Sous un nom temporaire, le client n'a pas fini : c'est le renommage qui déclenchera la remise.
            if self.depots.get(index).is_some_and(|d| nom_temporaire(&d.nom)) {
                continue;
            }
            if let Err(r) = self.remettre(index) {
                premier_echec.get_or_insert(r);
            }
        }
        premier_echec.map_or(Ok(()), Err)
    }
}
