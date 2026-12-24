//! Attributs de fichier SFTP v3 (`ATTRS`).

use crate::octets::{Ecrivain, Lecteur};
use crate::{ErreurDecodage, MAX_EXTENSIONS, TAILLE_MAX_CHAINE_COURTE};

const DRAPEAU_TAILLE: u32 = 0x0000_0001;
const DRAPEAU_UID_GID: u32 = 0x0000_0002;
const DRAPEAU_PERMISSIONS: u32 = 0x0000_0004;
const DRAPEAU_DATES: u32 = 0x0000_0008;
const DRAPEAU_EXTENSIONS: u32 = 0x8000_0000;
const DRAPEAUX_CONNUS: u32 =
    DRAPEAU_TAILLE | DRAPEAU_UID_GID | DRAPEAU_PERMISSIONS | DRAPEAU_DATES | DRAPEAU_EXTENSIONS;

/// Attributs d'un fichier ; chaque champ est présent ou absent selon les drapeaux.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attributs {
    /// Taille en octets.
    pub taille: Option<u64>,
    /// Propriétaire et groupe numériques.
    pub uid_gid: Option<(u32, u32)>,
    /// Permissions et type de fichier (`st_mode`).
    pub permissions: Option<u32>,
    /// Dates d'accès et de modification (secondes depuis 1970).
    pub dates: Option<(u32, u32)>,
    /// Paires (nom, valeur) d'extensions.
    pub extensions: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Attributs {
    pub(crate) fn lire(l: &mut Lecteur<'_>) -> Result<Self, ErreurDecodage> {
        let drapeaux = l.u32()?;
        if drapeaux & !DRAPEAUX_CONNUS != 0 {
            return Err(ErreurDecodage::DrapeauxAttributsInconnus(drapeaux));
        }
        let mut a = Attributs::default();
        if drapeaux & DRAPEAU_TAILLE != 0 {
            a.taille = Some(l.u64()?);
        }
        if drapeaux & DRAPEAU_UID_GID != 0 {
            a.uid_gid = Some((l.u32()?, l.u32()?));
        }
        if drapeaux & DRAPEAU_PERMISSIONS != 0 {
            a.permissions = Some(l.u32()?);
        }
        if drapeaux & DRAPEAU_DATES != 0 {
            a.dates = Some((l.u32()?, l.u32()?));
        }
        if drapeaux & DRAPEAU_EXTENSIONS != 0 {
            let n = usize::try_from(l.u32()?).map_err(|_| ErreurDecodage::Depassement)?;
            if n > MAX_EXTENSIONS {
                return Err(ErreurDecodage::TropDExtensions);
            }
            for _ in 0..n {
                let nom = l.octets(TAILLE_MAX_CHAINE_COURTE)?.to_vec();
                let valeur = l.octets(TAILLE_MAX_CHAINE_COURTE * 4)?.to_vec();
                a.extensions.push((nom, valeur));
            }
        }
        Ok(a)
    }

    pub(crate) fn ecrire(&self, e: &mut Ecrivain) -> Result<(), ErreurDecodage> {
        let mut drapeaux = 0;
        if self.taille.is_some() {
            drapeaux |= DRAPEAU_TAILLE;
        }
        if self.uid_gid.is_some() {
            drapeaux |= DRAPEAU_UID_GID;
        }
        if self.permissions.is_some() {
            drapeaux |= DRAPEAU_PERMISSIONS;
        }
        if self.dates.is_some() {
            drapeaux |= DRAPEAU_DATES;
        }
        if !self.extensions.is_empty() {
            drapeaux |= DRAPEAU_EXTENSIONS;
        }
        e.u32(drapeaux);
        if let Some(t) = self.taille {
            e.u64(t);
        }
        if let Some((u, g)) = self.uid_gid {
            e.u32(u).u32(g);
        }
        if let Some(p) = self.permissions {
            e.u32(p);
        }
        if let Some((a, m)) = self.dates {
            e.u32(a).u32(m);
        }
        if !self.extensions.is_empty() {
            if self.extensions.len() > MAX_EXTENSIONS {
                return Err(ErreurDecodage::TropDExtensions);
            }
            let n = u32::try_from(self.extensions.len()).map_err(|_| ErreurDecodage::Depassement)?;
            e.u32(n);
            for (nom, valeur) in &self.extensions {
                e.octets(nom)?.octets(valeur)?;
            }
        }
        Ok(())
    }
}
