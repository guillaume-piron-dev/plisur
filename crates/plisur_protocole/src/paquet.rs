//! Requêtes (client → serveur) et réponses (serveur → client) SFTP v3.

use crate::octets::{Ecrivain, Lecteur};
use crate::{
    Attributs, ErreurDecodage, MAX_EXTENSIONS, TAILLE_MAX_CHAINE_COURTE, TAILLE_MAX_CHEMIN, TAILLE_MAX_DONNEES,
    TAILLE_MAX_HANDLE, TAILLE_MAX_PAQUET,
};

const FXP_INIT: u8 = 1;
const FXP_VERSION: u8 = 2;
const FXP_OPEN: u8 = 3;
const FXP_CLOSE: u8 = 4;
const FXP_READ: u8 = 5;
const FXP_WRITE: u8 = 6;
const FXP_LSTAT: u8 = 7;
const FXP_FSTAT: u8 = 8;
const FXP_SETSTAT: u8 = 9;
const FXP_FSETSTAT: u8 = 10;
const FXP_OPENDIR: u8 = 11;
const FXP_READDIR: u8 = 12;
const FXP_REMOVE: u8 = 13;
const FXP_MKDIR: u8 = 14;
const FXP_RMDIR: u8 = 15;
const FXP_REALPATH: u8 = 16;
const FXP_STAT: u8 = 17;
const FXP_RENAME: u8 = 18;
const FXP_READLINK: u8 = 19;
const FXP_SYMLINK: u8 = 20;
const FXP_STATUS: u8 = 101;
const FXP_HANDLE: u8 = 102;
const FXP_DATA: u8 = 103;
const FXP_NAME: u8 = 104;
const FXP_ATTRS: u8 = 105;
const FXP_EXTENDED: u8 = 200;
const FXP_EXTENDED_REPLY: u8 = 201;

/// Nombre maximal d'entrées décodées dans une réponse `NAME`.
const MAX_ENTREES_NOM: usize = 4096;

/// Drapeaux d'ouverture de `SSH_FXP_OPEN`.
pub mod drapeaux_ouverture {
    /// Lecture.
    pub const LECTURE: u32 = 0x01;
    /// Écriture.
    pub const ECRITURE: u32 = 0x02;
    /// Écriture en fin de fichier.
    pub const AJOUT: u32 = 0x04;
    /// Création si absent.
    pub const CREATION: u32 = 0x08;
    /// Troncature à zéro.
    pub const TRONCATURE: u32 = 0x10;
    /// Échec si le fichier existe.
    pub const EXCLUSIF: u32 = 0x20;
}

/// Une requête du client. Les chemins restent des octets bruts : ils sont validés par
/// [`crate::valider_chemin`] avant toute interprétation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Requete {
    Init { version: u32, extensions: Vec<(String, String)> },
    Open { id: u32, chemin: Vec<u8>, drapeaux: u32, attrs: Attributs },
    Close { id: u32, handle: Vec<u8> },
    Read { id: u32, handle: Vec<u8>, decalage: u64, longueur: u32 },
    Write { id: u32, handle: Vec<u8>, decalage: u64, donnees: Vec<u8> },
    Lstat { id: u32, chemin: Vec<u8> },
    Fstat { id: u32, handle: Vec<u8> },
    Setstat { id: u32, chemin: Vec<u8>, attrs: Attributs },
    Fsetstat { id: u32, handle: Vec<u8>, attrs: Attributs },
    Opendir { id: u32, chemin: Vec<u8> },
    Readdir { id: u32, handle: Vec<u8> },
    Remove { id: u32, chemin: Vec<u8> },
    Mkdir { id: u32, chemin: Vec<u8>, attrs: Attributs },
    Rmdir { id: u32, chemin: Vec<u8> },
    Realpath { id: u32, chemin: Vec<u8> },
    Stat { id: u32, chemin: Vec<u8> },
    Rename { id: u32, ancien: Vec<u8>, nouveau: Vec<u8> },
    Readlink { id: u32, chemin: Vec<u8> },
    Symlink { id: u32, premier: Vec<u8>, second: Vec<u8> },
    Extended { id: u32, nom: String, donnees: Vec<u8> },
}

/// Codes d'état SFTP v3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum CodeStatut {
    Ok,
    Eof,
    NoSuchFile,
    PermissionDenied,
    Failure,
    BadMessage,
    NoConnection,
    ConnectionLost,
    OpUnsupported,
    Autre(u32),
}

impl CodeStatut {
    /// Valeur numérique sur le fil.
    pub fn valeur(self) -> u32 {
        match self {
            CodeStatut::Ok => 0,
            CodeStatut::Eof => 1,
            CodeStatut::NoSuchFile => 2,
            CodeStatut::PermissionDenied => 3,
            CodeStatut::Failure => 4,
            CodeStatut::BadMessage => 5,
            CodeStatut::NoConnection => 6,
            CodeStatut::ConnectionLost => 7,
            CodeStatut::OpUnsupported => 8,
            CodeStatut::Autre(v) => v,
        }
    }

    fn depuis(v: u32) -> Self {
        match v {
            0 => CodeStatut::Ok,
            1 => CodeStatut::Eof,
            2 => CodeStatut::NoSuchFile,
            3 => CodeStatut::PermissionDenied,
            4 => CodeStatut::Failure,
            5 => CodeStatut::BadMessage,
            6 => CodeStatut::NoConnection,
            7 => CodeStatut::ConnectionLost,
            8 => CodeStatut::OpUnsupported,
            autre => CodeStatut::Autre(autre),
        }
    }
}

/// Une entrée de réponse `NAME`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeNom {
    /// Nom du fichier.
    pub nom: Vec<u8>,
    /// Ligne lisible à la façon de `ls -l`.
    pub nom_long: Vec<u8>,
    /// Attributs.
    pub attrs: Attributs,
}

/// Une réponse du serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Reponse {
    Version { version: u32, extensions: Vec<(String, String)> },
    Status { id: u32, code: CodeStatut, message: String, langue: String },
    Handle { id: u32, handle: Vec<u8> },
    Data { id: u32, donnees: Vec<u8> },
    Name { id: u32, entrees: Vec<EntreeNom> },
    Attrs { id: u32, attrs: Attributs },
    ExtendedReply { id: u32, donnees: Vec<u8> },
}

fn lire_extensions(l: &mut Lecteur<'_>) -> Result<Vec<(String, String)>, ErreurDecodage> {
    let mut ext = Vec::new();
    while !l.vide() {
        if ext.len() >= MAX_EXTENSIONS {
            return Err(ErreurDecodage::TropDExtensions);
        }
        let nom = l.texte(TAILLE_MAX_CHAINE_COURTE)?;
        let valeur = l.texte(TAILLE_MAX_CHAINE_COURTE)?;
        ext.push((nom, valeur));
    }
    Ok(ext)
}

fn ecrire_extensions(e: &mut Ecrivain, ext: &[(String, String)]) -> Result<(), ErreurDecodage> {
    if ext.len() > MAX_EXTENSIONS {
        return Err(ErreurDecodage::TropDExtensions);
    }
    for (nom, valeur) in ext {
        e.octets(nom.as_bytes())?.octets(valeur.as_bytes())?;
    }
    Ok(())
}

impl Requete {
    /// Identifiant de requête, s'il y en a un (tout sauf `Init`).
    pub fn id(&self) -> Option<u32> {
        match self {
            Requete::Init { .. } => None,
            Requete::Open { id, .. }
            | Requete::Close { id, .. }
            | Requete::Read { id, .. }
            | Requete::Write { id, .. }
            | Requete::Lstat { id, .. }
            | Requete::Fstat { id, .. }
            | Requete::Setstat { id, .. }
            | Requete::Fsetstat { id, .. }
            | Requete::Opendir { id, .. }
            | Requete::Readdir { id, .. }
            | Requete::Remove { id, .. }
            | Requete::Mkdir { id, .. }
            | Requete::Rmdir { id, .. }
            | Requete::Realpath { id, .. }
            | Requete::Stat { id, .. }
            | Requete::Rename { id, .. }
            | Requete::Readlink { id, .. }
            | Requete::Symlink { id, .. }
            | Requete::Extended { id, .. } => Some(*id),
        }
    }

    /// Lit l'identifiant de requête d'un corps de paquet, même si le reste est invalide : permet de
    /// répondre `BAD_MESSAGE` à la bonne requête au lieu de couper la session.
    pub fn id_brut(corps: &[u8]) -> Option<u32> {
        let mut l = Lecteur::new(corps);
        let t = l.u8().ok()?;
        if t == FXP_INIT { None } else { l.u32().ok() }
    }

    /// Décode le corps d'un paquet (sans les 4 octets de longueur).
    pub fn decoder(corps: &[u8]) -> Result<Self, ErreurDecodage> {
        if corps.is_empty() {
            return Err(ErreurDecodage::Vide);
        }
        let mut l = Lecteur::new(corps);
        let t = l.u8()?;
        let chemin = |l: &mut Lecteur<'_>| l.octets(TAILLE_MAX_CHEMIN).map(<[u8]>::to_vec);
        let handle = |l: &mut Lecteur<'_>| l.octets(TAILLE_MAX_HANDLE).map(<[u8]>::to_vec);
        let r = match t {
            FXP_INIT => {
                let version = l.u32()?;
                let extensions = lire_extensions(&mut l)?;
                Requete::Init { version, extensions }
            }
            FXP_OPEN => Requete::Open {
                id: l.u32()?,
                chemin: chemin(&mut l)?,
                drapeaux: l.u32()?,
                attrs: Attributs::lire(&mut l)?,
            },
            FXP_CLOSE => Requete::Close { id: l.u32()?, handle: handle(&mut l)? },
            FXP_READ => Requete::Read { id: l.u32()?, handle: handle(&mut l)?, decalage: l.u64()?, longueur: l.u32()? },
            FXP_WRITE => Requete::Write {
                id: l.u32()?,
                handle: handle(&mut l)?,
                decalage: l.u64()?,
                donnees: l.octets(TAILLE_MAX_DONNEES)?.to_vec(),
            },
            FXP_LSTAT => Requete::Lstat { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_FSTAT => Requete::Fstat { id: l.u32()?, handle: handle(&mut l)? },
            FXP_SETSTAT => Requete::Setstat { id: l.u32()?, chemin: chemin(&mut l)?, attrs: Attributs::lire(&mut l)? },
            FXP_FSETSTAT => {
                Requete::Fsetstat { id: l.u32()?, handle: handle(&mut l)?, attrs: Attributs::lire(&mut l)? }
            }
            FXP_OPENDIR => Requete::Opendir { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_READDIR => Requete::Readdir { id: l.u32()?, handle: handle(&mut l)? },
            FXP_REMOVE => Requete::Remove { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_MKDIR => Requete::Mkdir { id: l.u32()?, chemin: chemin(&mut l)?, attrs: Attributs::lire(&mut l)? },
            FXP_RMDIR => Requete::Rmdir { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_REALPATH => Requete::Realpath { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_STAT => Requete::Stat { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_RENAME => Requete::Rename { id: l.u32()?, ancien: chemin(&mut l)?, nouveau: chemin(&mut l)? },
            FXP_READLINK => Requete::Readlink { id: l.u32()?, chemin: chemin(&mut l)? },
            FXP_SYMLINK => Requete::Symlink { id: l.u32()?, premier: chemin(&mut l)?, second: chemin(&mut l)? },
            FXP_EXTENDED => {
                let id = l.u32()?;
                let nom = l.texte(TAILLE_MAX_CHAINE_COURTE)?;
                // Le reste dépend de l'extension ; il est déjà borné par la taille du paquet.
                let mut donnees = Vec::new();
                while !l.vide() {
                    donnees.push(l.u8()?);
                }
                return Ok(Requete::Extended { id, nom, donnees });
            }
            autre => return Err(ErreurDecodage::TypeInconnu(autre)),
        };
        l.fin()?;
        Ok(r)
    }

    /// Encode la requête en paquet complet (longueur comprise). Sert au client et aux tests.
    pub fn encoder(&self) -> Result<Vec<u8>, ErreurDecodage> {
        let e = match self {
            Requete::Init { version, extensions } => {
                let mut e = Ecrivain::new(FXP_INIT);
                e.u32(*version);
                ecrire_extensions(&mut e, extensions)?;
                e
            }
            Requete::Open { id, chemin, drapeaux, attrs } => {
                let mut e = Ecrivain::new(FXP_OPEN);
                e.u32(*id).octets(chemin)?.u32(*drapeaux);
                attrs.ecrire(&mut e)?;
                e
            }
            Requete::Close { id, handle } => avec_un(FXP_CLOSE, *id, handle)?,
            Requete::Read { id, handle, decalage, longueur } => {
                let mut e = Ecrivain::new(FXP_READ);
                e.u32(*id).octets(handle)?.u64(*decalage).u32(*longueur);
                e
            }
            Requete::Write { id, handle, decalage, donnees } => {
                let mut e = Ecrivain::new(FXP_WRITE);
                e.u32(*id).octets(handle)?.u64(*decalage).octets(donnees)?;
                e
            }
            Requete::Lstat { id, chemin } => avec_un(FXP_LSTAT, *id, chemin)?,
            Requete::Fstat { id, handle } => avec_un(FXP_FSTAT, *id, handle)?,
            Requete::Setstat { id, chemin, attrs } => avec_attrs(FXP_SETSTAT, *id, chemin, attrs)?,
            Requete::Fsetstat { id, handle, attrs } => avec_attrs(FXP_FSETSTAT, *id, handle, attrs)?,
            Requete::Opendir { id, chemin } => avec_un(FXP_OPENDIR, *id, chemin)?,
            Requete::Readdir { id, handle } => avec_un(FXP_READDIR, *id, handle)?,
            Requete::Remove { id, chemin } => avec_un(FXP_REMOVE, *id, chemin)?,
            Requete::Mkdir { id, chemin, attrs } => avec_attrs(FXP_MKDIR, *id, chemin, attrs)?,
            Requete::Rmdir { id, chemin } => avec_un(FXP_RMDIR, *id, chemin)?,
            Requete::Realpath { id, chemin } => avec_un(FXP_REALPATH, *id, chemin)?,
            Requete::Stat { id, chemin } => avec_un(FXP_STAT, *id, chemin)?,
            Requete::Rename { id, ancien, nouveau } => avec_deux(FXP_RENAME, *id, ancien, nouveau)?,
            Requete::Readlink { id, chemin } => avec_un(FXP_READLINK, *id, chemin)?,
            Requete::Symlink { id, premier, second } => avec_deux(FXP_SYMLINK, *id, premier, second)?,
            Requete::Extended { id, nom, donnees } => {
                let mut e = Ecrivain::new(FXP_EXTENDED);
                e.u32(*id).octets(nom.as_bytes())?;
                for &b in donnees {
                    e.u8(b);
                }
                e
            }
        };
        e.finir()
    }
}

fn avec_un(t: u8, id: u32, a: &[u8]) -> Result<Ecrivain, ErreurDecodage> {
    let mut e = Ecrivain::new(t);
    e.u32(id).octets(a)?;
    Ok(e)
}

fn avec_deux(t: u8, id: u32, a: &[u8], b: &[u8]) -> Result<Ecrivain, ErreurDecodage> {
    let mut e = Ecrivain::new(t);
    e.u32(id).octets(a)?.octets(b)?;
    Ok(e)
}

fn avec_attrs(t: u8, id: u32, a: &[u8], attrs: &Attributs) -> Result<Ecrivain, ErreurDecodage> {
    let mut e = Ecrivain::new(t);
    e.u32(id).octets(a)?;
    attrs.ecrire(&mut e)?;
    Ok(e)
}

impl Reponse {
    /// Réponse d'état courte.
    pub fn statut(id: u32, code: CodeStatut, message: &str) -> Self {
        Reponse::Status { id, code, message: message.to_owned(), langue: String::new() }
    }

    /// Encode la réponse en paquet complet (longueur comprise).
    pub fn encoder(&self) -> Result<Vec<u8>, ErreurDecodage> {
        let e = match self {
            Reponse::Version { version, extensions } => {
                let mut e = Ecrivain::new(FXP_VERSION);
                e.u32(*version);
                ecrire_extensions(&mut e, extensions)?;
                e
            }
            Reponse::Status { id, code, message, langue } => {
                let mut e = Ecrivain::new(FXP_STATUS);
                e.u32(*id).u32(code.valeur()).octets(message.as_bytes())?.octets(langue.as_bytes())?;
                e
            }
            Reponse::Handle { id, handle } => avec_un(FXP_HANDLE, *id, handle)?,
            Reponse::Data { id, donnees } => avec_un(FXP_DATA, *id, donnees)?,
            Reponse::Name { id, entrees } => {
                let mut e = Ecrivain::new(FXP_NAME);
                let n = u32::try_from(entrees.len()).map_err(|_| ErreurDecodage::Depassement)?;
                e.u32(*id).u32(n);
                for entree in entrees {
                    e.octets(&entree.nom)?.octets(&entree.nom_long)?;
                    entree.attrs.ecrire(&mut e)?;
                }
                e
            }
            Reponse::Attrs { id, attrs } => {
                let mut e = Ecrivain::new(FXP_ATTRS);
                e.u32(*id);
                attrs.ecrire(&mut e)?;
                e
            }
            Reponse::ExtendedReply { id, donnees } => {
                let mut e = Ecrivain::new(FXP_EXTENDED_REPLY);
                e.u32(*id);
                for &b in donnees {
                    e.u8(b);
                }
                e
            }
        };
        e.finir()
    }

    /// Décode le corps d'une réponse (côté client). Tolère l'absence du message et de la langue dans
    /// `STATUS`, que certains serveurs omettent.
    pub fn decoder(corps: &[u8]) -> Result<Self, ErreurDecodage> {
        if corps.is_empty() {
            return Err(ErreurDecodage::Vide);
        }
        let mut l = Lecteur::new(corps);
        let t = l.u8()?;
        let r = match t {
            FXP_VERSION => {
                let version = l.u32()?;
                let extensions = lire_extensions(&mut l)?;
                Reponse::Version { version, extensions }
            }
            FXP_STATUS => {
                let id = l.u32()?;
                let code = CodeStatut::depuis(l.u32()?);
                let (message, langue) = if l.vide() {
                    (String::new(), String::new())
                } else {
                    (l.texte(TAILLE_MAX_CHAINE_COURTE)?, l.texte(TAILLE_MAX_CHAINE_COURTE)?)
                };
                Reponse::Status { id, code, message, langue }
            }
            FXP_HANDLE => Reponse::Handle { id: l.u32()?, handle: l.octets(TAILLE_MAX_HANDLE)?.to_vec() },
            FXP_DATA => Reponse::Data { id: l.u32()?, donnees: l.octets(TAILLE_MAX_PAQUET)?.to_vec() },
            FXP_NAME => {
                let id = l.u32()?;
                let n = usize::try_from(l.u32()?).map_err(|_| ErreurDecodage::Depassement)?;
                if n > MAX_ENTREES_NOM {
                    return Err(ErreurDecodage::Depassement);
                }
                let mut entrees = Vec::new();
                for _ in 0..n {
                    entrees.push(EntreeNom {
                        nom: l.octets(TAILLE_MAX_CHEMIN)?.to_vec(),
                        nom_long: l.octets(TAILLE_MAX_CHEMIN)?.to_vec(),
                        attrs: Attributs::lire(&mut l)?,
                    });
                }
                Reponse::Name { id, entrees }
            }
            FXP_ATTRS => Reponse::Attrs { id: l.u32()?, attrs: Attributs::lire(&mut l)? },
            FXP_EXTENDED_REPLY => {
                let id = l.u32()?;
                let mut donnees = Vec::new();
                while !l.vide() {
                    donnees.push(l.u8()?);
                }
                return Ok(Reponse::ExtendedReply { id, donnees });
            }
            autre => return Err(ErreurDecodage::TypeInconnu(autre)),
        };
        l.fin()?;
        Ok(r)
    }
}
