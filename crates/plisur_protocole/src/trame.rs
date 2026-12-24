//! Découpage du flux en paquets : longueur sur 4 octets, puis corps borné.

use crate::TAILLE_MAX_PAQUET;
use std::fmt;
use std::io::{self, Read};

/// Erreur de lecture du flux.
#[derive(Debug)]
pub enum ErreurTrame {
    /// Erreur d'entrée/sortie.
    Io(io::Error),
    /// Le paquet annoncé dépasse `TAILLE_MAX_PAQUET`.
    TropGrand(u32),
    /// Paquet de longueur nulle.
    Vide,
    /// Le flux s'arrête au milieu d'un paquet.
    FinInattendue,
}

impl fmt::Display for ErreurTrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErreurTrame::Io(e) => write!(f, "entrée/sortie : {e}"),
            ErreurTrame::TropGrand(n) => write!(f, "paquet de {n} octets refusé"),
            ErreurTrame::Vide => write!(f, "paquet vide"),
            ErreurTrame::FinInattendue => write!(f, "fin du flux au milieu d'un paquet"),
        }
    }
}

impl std::error::Error for ErreurTrame {}

/// Lit le prochain paquet. `Ok(None)` : fin propre du flux, entre deux paquets.
/// La longueur est vérifiée **avant** toute allocation.
pub fn lire_paquet<R: Read>(r: &mut R) -> Result<Option<Vec<u8>>, ErreurTrame> {
    let mut entete = [0u8; 4];
    let mut lus = 0usize;
    while let Some(reste) = entete.get_mut(lus..) {
        if reste.is_empty() {
            break;
        }
        match r.read(reste) {
            Ok(0) if lus == 0 => return Ok(None),
            Ok(0) => return Err(ErreurTrame::FinInattendue),
            Ok(n) => lus = lus.checked_add(n).ok_or(ErreurTrame::FinInattendue)?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ErreurTrame::Io(e)),
        }
    }
    let longueur = u32::from_be_bytes(entete);
    let n = usize::try_from(longueur).map_err(|_| ErreurTrame::TropGrand(longueur))?;
    if n == 0 {
        return Err(ErreurTrame::Vide);
    }
    if n > TAILLE_MAX_PAQUET {
        return Err(ErreurTrame::TropGrand(longueur));
    }
    let mut corps = vec![0u8; n];
    r.read_exact(&mut corps).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof { ErreurTrame::FinInattendue } else { ErreurTrame::Io(e) }
    })?;
    Ok(Some(corps))
}
