//! Clé de signature des accusés de réception (doc 05, révisé le 22/12/2026 : signatures hybrides).
//!
//! Depuis le 22/12, la clé est **hybride** : Ed25519 et ML-DSA-65 (FIPS 204, implémentation d'AWS-LC par `aws-lc-rs`,
//! choisie au doc 05), et chaque accusé porte les deux signatures, toutes deux exigées : il faudrait casser les deux
//! pour en fabriquer un faux. Fichier, propriété de `plisur-facteur`, mode 0400, créé par `plisur-admin facteur
//! preparer` ou `rotation` :
//!
//! ```text
//! plisur-cle-accuses v2
//! ed25519: <graine de 32 octets, base64url>
//! mldsa65: <graine de 32 octets, base64url>
//! ```
//!
//! Une clé d'avant (une seule ligne, la graine Ed25519) se lit toujours : elle ne signe que des accusés v1, et
//! `plisur-admin verifier` demande de la remplacer (`plisur-admin facteur rotation`).
//!
//! Clé publique (`cle_accuses.pub`) : `plisur-accuses-hybride:<Ed25519>:<ML-DSA-65>` en base64url, ou
//! `plisur-accuses-ed25519:<Ed25519>` pour une clé d'avant. Un accusé cite l'**identifiant** de sa clé : la clé d'avant
//! en entier, ou `plisur-accuses-hybride:<SHA-256 des deux clés publiques>`.

use std::io::Write as _;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
pub use ed25519_dalek::{SigningKey, VerifyingKey};
use plisur_signature::MlDsa65;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::Erreur;

/// Préfixe d'une clé publique d'avant (Ed25519 seule).
pub const PREFIXE_CLE_PUBLIQUE: &str = "plisur-accuses-ed25519:";
/// Préfixe d'une clé publique hybride, et de son identifiant.
pub const PREFIXE_HYBRIDE: &str = "plisur-accuses-hybride:";
/// Première ligne d'un fichier de clé hybride.
const ENTETE: &str = "plisur-cle-accuses v2";
/// Séparation de domaine de l'identifiant d'une clé hybride.
const DOMAINE_IDENTIFIANT: &[u8] = b"plisur-cle-accuses-v2\0";
/// Taille d'une clé publique ML-DSA-65.
pub const TAILLE_PUBLIQUE_MLDSA: usize = plisur_signature::TAILLE_PUBLIQUE_MLDSA;

/// La clé de signature du facteur.
pub struct Cle {
    /// Partie Ed25519.
    pub ed25519: SigningKey,
    /// Partie ML-DSA-65 ; absente pour une clé d'avant le 22/12.
    mldsa: Option<MlDsa65>,
}

impl std::fmt::Debug for Cle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cle").field("publique", &self.publique().identifiant()).finish_non_exhaustive()
    }
}

/// Une clé publique d'accusés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publique {
    /// Partie Ed25519.
    pub ed25519: VerifyingKey,
    /// Partie ML-DSA-65 (1 952 octets) ; absente pour une clé d'avant.
    pub mldsa: Option<Vec<u8>>,
}

impl Cle {
    /// La clé tirée de ses graines (32 octets chacune) ; sans graine ML-DSA, une clé d'avant.
    pub fn depuis_graines(ed25519: &[u8; 32], mldsa: Option<&[u8; 32]>) -> Result<Cle, Erreur> {
        let mldsa = match mldsa {
            Some(g) => Some(MlDsa65::depuis_graine(g).map_err(|e| Erreur::new(e.to_string()))?),
            None => None,
        };
        Ok(Cle { ed25519: SigningKey::from_bytes(ed25519), mldsa })
    }

    /// Vrai pour une clé hybride.
    pub fn hybride(&self) -> bool {
        self.mldsa.is_some()
    }

    /// Partie publique.
    pub fn publique(&self) -> Publique {
        Publique { ed25519: self.ed25519.verifying_key(), mldsa: self.mldsa.as_ref().map(MlDsa65::publique) }
    }

    /// Signature ML-DSA-65 (mode « pur », contexte vide : la séparation de domaine est dans le message).
    pub fn signer_mldsa(&self, message: &[u8]) -> Result<Vec<u8>, Erreur> {
        let k = self.mldsa.as_ref().ok_or_else(|| Erreur::new("clé sans partie ML-DSA-65"))?;
        k.signer(message).map_err(|e| Erreur::new(e.to_string()))
    }
}

impl Publique {
    /// En texte, une ligne : `plisur-accuses-hybride:<Ed25519>:<ML-DSA-65>` ou `plisur-accuses-ed25519:<Ed25519>`.
    pub fn texte(&self) -> String {
        let ed = URL_SAFE_NO_PAD.encode(self.ed25519.as_bytes());
        match &self.mldsa {
            Some(m) => format!("{PREFIXE_HYBRIDE}{ed}:{}", URL_SAFE_NO_PAD.encode(m)),
            None => format!("{PREFIXE_CLE_PUBLIQUE}{ed}"),
        }
    }

    /// Ce qu'un accusé cite : la clé d'avant en entier, ou l'empreinte SHA-256 des deux clés publiques.
    pub fn identifiant(&self) -> String {
        match &self.mldsa {
            Some(m) => {
                let mut h = Sha256::new();
                h.update(DOMAINE_IDENTIFIANT);
                h.update(self.ed25519.as_bytes());
                h.update(m);
                format!("{PREFIXE_HYBRIDE}{}", URL_SAFE_NO_PAD.encode(h.finalize()))
            }
            None => self.texte(),
        }
    }

    /// Relit [`Publique::texte`] (espaces autour tolérés).
    pub fn depuis_texte(texte: &str) -> Result<Publique, Erreur> {
        let t = texte.trim();
        if let Some(reste) = t.strip_prefix(PREFIXE_HYBRIDE) {
            let (ed, m) = reste.split_once(':').ok_or_else(|| Erreur::new("clé publique hybride illisible"))?;
            let m = URL_SAFE_NO_PAD.decode(m).map_err(|_| Erreur::new("clé publique ML-DSA-65 illisible"))?;
            if m.len() != TAILLE_PUBLIQUE_MLDSA {
                return Err(Erreur::new("clé publique ML-DSA-65 de 1 952 octets attendue"));
            }
            return Ok(Publique { ed25519: ed25519_depuis(ed)?, mldsa: Some(m) });
        }
        let ed = t.strip_prefix(PREFIXE_CLE_PUBLIQUE).ok_or_else(|| {
            Erreur::new(format!("clé publique attendue : {PREFIXE_HYBRIDE}… ou {PREFIXE_CLE_PUBLIQUE}…"))
        })?;
        Ok(Publique { ed25519: ed25519_depuis(ed)?, mldsa: None })
    }

    /// Vérifie une signature ML-DSA-65 de `message`.
    pub fn verifier_mldsa(&self, message: &[u8], signature: &[u8]) -> Result<(), Erreur> {
        let m = self.mldsa.as_ref().ok_or_else(|| Erreur::new("clé sans partie ML-DSA-65"))?;
        plisur_signature::verifier_mldsa(m, message, signature).map_err(|e| Erreur::new(e.to_string()))
    }
}

fn ed25519_depuis(b64: &str) -> Result<VerifyingKey, Erreur> {
    let octets = URL_SAFE_NO_PAD.decode(b64).map_err(|_| Erreur::new("clé publique illisible"))?;
    let octets: [u8; 32] =
        octets.as_slice().try_into().map_err(|_| Erreur::new("clé publique Ed25519 de 32 octets attendue"))?;
    VerifyingKey::from_bytes(&octets).map_err(|_| Erreur::new("clé publique invalide"))
}

fn graine() -> Result<Zeroizing<[u8; 32]>, Erreur> {
    plisur_signature::graine().map_err(|e| Erreur::new(e.to_string()))
}

/// Crée une clé hybride dans `fichier` (jamais un fichier existant), mode 0400, et rend sa partie publique.
pub fn creer(fichier: &Path) -> Result<Publique, Erreur> {
    let (ed, ml) = (graine()?, graine()?);
    let cle = Cle::depuis_graines(&ed, Some(&ml))?;
    let texte = Zeroizing::new(format!(
        "{ENTETE}\ned25519: {}\nmldsa65: {}\n",
        URL_SAFE_NO_PAD.encode(ed.as_ref()),
        URL_SAFE_NO_PAD.encode(ml.as_ref())
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o400);
    }
    let mut f = options
        .open(fichier)
        .map_err(|e| Erreur::new(format!("{} : {e} (une clé existante n'est jamais écrasée)", fichier.display())))?;
    f.write_all(texte.as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?;
    Ok(cle.publique())
}

fn graine_depuis(fichier: &Path, b64: &str) -> Result<Zeroizing<[u8; 32]>, Erreur> {
    let octets = Zeroizing::new(
        URL_SAFE_NO_PAD
            .decode(b64.trim())
            .map_err(|_| Erreur::new(format!("{} : clé illisible", fichier.display())))?,
    );
    let g: [u8; 32] = octets
        .as_slice()
        .try_into()
        .map_err(|_| Erreur::new(format!("{} : graine de 32 octets attendue", fichier.display())))?;
    Ok(Zeroizing::new(g))
}

/// Lit la clé de signature : hybride, ou d'avant (une seule ligne).
pub fn lire(fichier: &Path) -> Result<Cle, Erreur> {
    let texte = Zeroizing::new(
        std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?,
    );
    let mut lignes = texte.lines();
    let premiere = lignes.next().unwrap_or_default();
    if premiere != ENTETE {
        if lignes.any(|l| !l.trim().is_empty()) {
            return Err(Erreur::new(format!("{} : clé illisible", fichier.display())));
        }
        return Cle::depuis_graines(&*graine_depuis(fichier, premiere)?, None);
    }
    let mut champ = |nom: &str| {
        lignes
            .next()
            .and_then(|l| l.strip_prefix(nom))
            .and_then(|l| l.strip_prefix(": "))
            .map(str::to_owned)
            .ok_or_else(|| Erreur::new(format!("{} : ligne « {nom} » attendue", fichier.display())))
    };
    let ed = graine_depuis(fichier, &Zeroizing::new(champ("ed25519")?))?;
    let ml = graine_depuis(fichier, &Zeroizing::new(champ("mldsa65")?))?;
    if lignes.any(|l| !l.trim().is_empty()) {
        return Err(Erreur::new(format!("{} : lignes en trop", fichier.display())));
    }
    Cle::depuis_graines(&ed, Some(&*ml))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn creation_lecture_et_publique() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let f = d.path().join("cle_accuses");
        let publique = creer(&f)?;
        let cle = lire(&f)?;
        assert!(cle.hybride());
        assert_eq!(cle.publique(), publique);
        assert_eq!(Publique::depuis_texte(&format!(" {}\n", publique.texte()))?, publique);
        assert!(publique.identifiant().starts_with(PREFIXE_HYBRIDE) && publique.identifiant().len() < 80);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&f).map_err(|e| Erreur::new(e.to_string()))?.permissions().mode();
            assert_eq!(mode & 0o777, 0o400);
        }
        assert!(creer(&f).is_err(), "une clé existante n'est jamais écrasée");
        let m = cle.signer_mldsa(b"message")?;
        publique.verifier_mldsa(b"message", &m)?;
        assert!(publique.verifier_mldsa(b"autre", &m).is_err());
        Ok(())
    }

    #[test]
    fn cle_d_avant_toujours_lue() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let f = d.path().join("ancienne");
        std::fs::write(&f, format!("{}\n", URL_SAFE_NO_PAD.encode([5u8; 32]))).unwrap();
        let cle = lire(&f)?;
        assert!(!cle.hybride());
        let p = cle.publique();
        assert!(p.texte().starts_with(PREFIXE_CLE_PUBLIQUE));
        assert_eq!(p.identifiant(), p.texte());
        assert_eq!(Publique::depuis_texte(&p.texte())?, p);
        Ok(())
    }

    #[test]
    fn textes_refuses() {
        for faux in ["plisur-accuses-ed25519:AAAA", "ssh-ed25519 AAAA", "plisur-accuses-hybride:AAAA", ""] {
            assert!(Publique::depuis_texte(faux).is_err(), "{faux}");
        }
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("c");
        std::fs::write(&f, "plisur-cle-accuses v2\ned25519: AAAA\n").unwrap();
        assert!(lire(&f).is_err());
    }
}
