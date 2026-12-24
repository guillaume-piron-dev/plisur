//! Facteur de Plisur (lot 1.6, doc 04 § 3, EXG-17).
//!
//! `plisur-facteur` tourne sous son propre UID, sans réseau. À chaque tournée il prend chaque dépôt terminé dans
//! `comptes/<déposant>/sortie/<destinataire>/` (un contenu `<id>.age` et son manifeste `<id>.manifeste.age`, tous deux
//! chiffrés pour le destinataire), le copie dans `comptes/<destinataire>/entree/`, l'inscrit au journal chaîné, écrit
//! un accusé de réception signé dans `comptes/<déposant>/accuses/`, puis efface la sortie. Il ne déchiffre jamais
//! rien : il n'a aucune clé de destinataire.
//!
//! - [`journal`] : une ligne par remise, chaque ligne contient l'empreinte de la précédente ; un trou ou une
//!   modification se voit (`plisur-admin journal verifier`).
//! - [`accuse`] : texte signé Ed25519 qui cite le maillon du journal ; il ancre le journal hors du serveur, chez
//!   chaque déposant.
//! - [`cle`] : la clé de signature des accusés.
//! - [`tournee`] : la remise elle-même, reprenable après une coupure à n'importe quelle étape.
//! - [`conservation`] : les durées de conservation (fichiers oubliés, maillons et accusés anciens), ticket #38.
//!
//! Le facteur et son journal sont Linux seulement (doc 19) : sur un autre système, son programme s'arrête en le
//! disant. Les accusés et la partie publique de la clé, eux, se lisent partout : le client Plisur de Windows, Linux
//! et macOS vérifie les accusés de ses envois ([`accuse::verifier`]).

pub mod accuse;
pub mod cle;
#[cfg(target_os = "linux")]
pub mod conservation;
#[cfg(target_os = "linux")]
pub mod journal;
#[cfg(target_os = "linux")]
pub mod tournee;

use sha2::{Digest as _, Sha256};

/// Erreur du facteur, en clair pour l'administrateur ; elle ne contient jamais de contenu ni de nom de fichier
/// d'origine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(String);

impl Erreur {
    /// Erreur avec ce message.
    pub fn new(message: impl Into<String>) -> Self {
        Erreur(message.into())
    }
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

/// Octets en hexadécimal minuscule.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn hex(octets: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(octets.len().saturating_mul(2));
    for o in octets {
        let _ = write!(s, "{o:02x}");
    }
    s
}

/// Empreinte SHA-256, en hexadécimal.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn sha256_hex(octets: &[u8]) -> String {
    hex(Sha256::digest(octets).as_slice())
}

/// `n` chiffres hexadécimaux minuscules exactement.
pub(crate) fn hex_valide(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Identifiant d'un dépôt : 32 chiffres hexadécimaux minuscules (16 octets aléatoires tirés par `plisur_stockage`).
pub fn identifiant_valide(id: &str) -> bool {
    hex_valide(id, 32)
}

/// Nom de compte : mêmes règles que `plisur-admin` (2 à 32 caractères : une minuscule, puis minuscules, chiffres,
/// `_` ou `-`). Jamais d'espace : le journal sépare ses champs par des espaces.
pub fn nom_valide(nom: &str) -> bool {
    let mut car = nom.chars();
    (2..=32).contains(&nom.len())
        && car.next().is_some_and(|c| c.is_ascii_lowercase())
        && car.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}
