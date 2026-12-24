//! Erreurs de décodage.

use std::fmt;

/// Pourquoi un paquet n'a pas pu être décodé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurDecodage {
    /// Le paquet se termine avant la fin d'un champ.
    Tronque,
    /// Une chaîne annonce une longueur supérieure à la limite autorisée pour ce champ.
    ChaineTropLongue,
    /// Des octets restent après le dernier champ attendu.
    OctetsEnTrop,
    /// Type de paquet inconnu ou non accepté dans ce sens.
    TypeInconnu(u8),
    /// Paquet vide (pas même un octet de type).
    Vide,
    /// Drapeaux d'attributs inconnus.
    DrapeauxAttributsInconnus(u32),
    /// Trop d'extensions.
    TropDExtensions,
    /// Une chaîne censée être du texte n'est pas de l'UTF-8 valide.
    TexteInvalide,
    /// Une valeur dépasse ce que le format peut représenter.
    Depassement,
}

impl ErreurDecodage {
    /// Code SFTP à renvoyer au client pour cette erreur.
    pub fn code(&self) -> crate::CodeStatut {
        match self {
            ErreurDecodage::TypeInconnu(_) => crate::CodeStatut::OpUnsupported,
            _ => crate::CodeStatut::BadMessage,
        }
    }
}

impl fmt::Display for ErreurDecodage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurDecodage::Tronque => write!(f, "paquet tronqué"),
            ErreurDecodage::ChaineTropLongue => write!(f, "chaîne trop longue"),
            ErreurDecodage::OctetsEnTrop => write!(f, "octets en trop après le dernier champ"),
            ErreurDecodage::TypeInconnu(t) => write!(f, "type de paquet {t} non pris en charge"),
            ErreurDecodage::Vide => write!(f, "paquet vide"),
            ErreurDecodage::DrapeauxAttributsInconnus(d) => write!(f, "drapeaux d'attributs inconnus {d:#x}"),
            ErreurDecodage::TropDExtensions => write!(f, "trop d'extensions"),
            ErreurDecodage::TexteInvalide => write!(f, "texte non UTF-8"),
            ErreurDecodage::Depassement => write!(f, "valeur hors limites"),
        }
    }
}

impl std::error::Error for ErreurDecodage {}
