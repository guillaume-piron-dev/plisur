//! Protection des secrets du client par Windows (DPAPI, portée de l'utilisateur) : l'identité et la clé SSH, écrites
//! sur le disque, ne s'ouvrent que dans la session Windows de l'utilisateur qui les a créées, sur ce poste. Un disque
//! copié, une sauvegarde volée ou un autre compte du poste ne les lisent pas.
//!
//! Seul crate du projet qui contient du code `unsafe` : deux appels à `crypt32.dll` (`CryptProtectData`,
//! `CryptUnprotectData`) et la libération de leur résultat (`LocalFree`), chacun justifié sur place. Le clair rendu par
//! Windows est copié dans une mémoire effacée après usage, puis effacé à son tour avant d'être rendu au système.
//! Aucune fenêtre n'est jamais demandée (`CRYPTPROTECT_UI_FORBIDDEN`). Une entropie fixe sépare l'usage de Plisur de
//! tout autre secret DPAPI de l'utilisateur.
//!
//! Hors de Windows, rien n'est protégé ici : les fonctions refusent (le client écrit alors ses secrets réservés à
//! l'utilisateur, 0600).

use zeroize::Zeroizing;

/// Entropie de Plisur (pas un secret : une séparation de domaine).
pub const ENTROPIE: &[u8] = b"plisur-client dpapi v1";

/// Erreur DPAPI, dite en français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(pub String);

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

/// La protection existe-t-elle sur ce système ?
pub const DISPONIBLE: bool = cfg!(windows);

/// Protège `clair` pour l'utilisateur courant de ce poste.
pub fn proteger(clair: &[u8]) -> Result<Vec<u8>, Erreur> {
    #[cfg(windows)]
    {
        windows::proteger(clair)
    }
    #[cfg(not(windows))]
    {
        let _ = clair;
        Err(Erreur("protection DPAPI : seulement sous Windows".into()))
    }
}

/// Ouvre ce que [`proteger`] a écrit ; échoue pour un autre utilisateur, un autre poste ou un contenu altéré.
pub fn ouvrir(protege: &[u8]) -> Result<Zeroizing<Vec<u8>>, Erreur> {
    #[cfg(windows)]
    {
        windows::ouvrir(protege)
    }
    #[cfg(not(windows))]
    {
        let _ = protege;
        Err(Erreur(
            "ce fichier est protégé par Windows (DPAPI) : il ne s'ouvre que sur le poste et dans la session Windows qui \
             l'ont écrit"
                .into(),
        ))
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use zeroize::{Zeroize as _, Zeroizing};

    use super::{ENTROPIE, Erreur};

    /// Une tranche vue par Windows (lue seulement : DPAPI ne modifie pas ses entrées).
    fn blob(d: &[u8]) -> Result<CRYPT_INTEGER_BLOB, Erreur> {
        let n = u32::try_from(d.len()).map_err(|_| Erreur("DPAPI : donnée trop longue".into()))?;
        Ok(CRYPT_INTEGER_BLOB { cbData: n, pbData: d.as_ptr().cast_mut() })
    }

    /// Copie la sortie de DPAPI dans une mémoire effacée après usage, efface la sortie, puis la rend au système.
    fn recuperer(sortie: &CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
        if sortie.pbData.is_null() {
            return Zeroizing::new(Vec::new());
        }
        let n = usize::try_from(sortie.cbData).unwrap_or(0);
        // SAFETY: après un appel réussi, DPAPI a alloué `cbData` octets à `pbData` (LocalAlloc) et nous en donne la
        // propriété. La tranche est lue, effacée, puis libérée une seule fois ; elle n'est plus utilisée ensuite.
        unsafe {
            let tranche = std::slice::from_raw_parts_mut(sortie.pbData, n);
            let copie = Zeroizing::new(tranche.to_vec());
            tranche.zeroize();
            LocalFree(sortie.pbData.cast());
            copie
        }
    }

    pub(super) fn proteger(clair: &[u8]) -> Result<Vec<u8>, Erreur> {
        let (entree, entropie) = (blob(clair)?, blob(ENTROPIE)?);
        let mut sortie = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `entree` et `entropie` pointent sur des tranches empruntées, valides pendant tout l'appel et non
        // modifiées par DPAPI ; aucune description, aucune invite (pointeurs nuls) ; `sortie` est à nous.
        let ok = unsafe {
            CryptProtectData(
                &entree,
                std::ptr::null(),
                &entropie,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut sortie,
            )
        };
        if ok == 0 {
            return Err(Erreur(format!("DPAPI : protection impossible ({})", std::io::Error::last_os_error())));
        }
        Ok(recuperer(&sortie).to_vec())
    }

    pub(super) fn ouvrir(protege: &[u8]) -> Result<Zeroizing<Vec<u8>>, Erreur> {
        let (entree, entropie) = (blob(protege)?, blob(ENTROPIE)?);
        let mut sortie = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: comme pour `proteger` ; la description rendue n'est pas demandée (pointeur nul).
        let ok = unsafe {
            CryptUnprotectData(
                &entree,
                std::ptr::null_mut(),
                &entropie,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut sortie,
            )
        };
        if ok == 0 {
            return Err(Erreur(format!(
                "ce fichier est protégé par Windows (DPAPI) et ne s'ouvre pas ici : autre utilisateur, autre poste, ou \
                 fichier abîmé ({})",
                std::io::Error::last_os_error()
            )));
        }
        Ok(recuperer(&sortie))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn protege_et_rouvert_par_le_meme_utilisateur_seulement() {
        let secret = b"AGE-SECRET-KEY-PQ-1 essai";
        let p = proteger(secret).unwrap();
        assert!(!p.windows(secret.len()).any(|f| f == secret), "le clair n'apparaît pas dans le protégé");
        assert_eq!(ouvrir(&p).unwrap().as_slice(), secret);
        // Altéré : refusé.
        let mut abime = p.clone();
        let dernier = abime.len() - 1;
        abime[dernier] ^= 1;
        assert!(ouvrir(&abime).is_err());
        // Vide : protégé et rouvert.
        assert!(ouvrir(&proteger(b"").unwrap()).unwrap().is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn hors_de_windows_refuse_clairement() {
        const { assert!(!DISPONIBLE) };
        assert!(proteger(b"x").is_err());
        assert!(ouvrir(b"x").unwrap_err().0.contains("protégé par Windows"));
    }
}
