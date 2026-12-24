//! Signature hybride de Plisur (doc 05, révision du 22/12/2026) : Ed25519 et ML-DSA-65 (FIPS 204) sur le même
//! message, les deux exigées. Il faudrait casser les deux algorithmes pour fabriquer une signature.
//!
//! Le message signé porte sa propre séparation de domaine (chaque format de Plisur la met en tête) ; ML-DSA est
//! employé en mode « pur », contexte vide. Ce crate est le seul de Plisur qui touche à ML-DSA : AWS-LC par
//! `aws-lc-rs`, compilé hors mode FIPS (même code que son module validé FIPS 140-3, sans en être une validation).
//! Ed25519 reste chez `ed25519-dalek`, vérification stricte.

// #16 (docs/decisions.md, 23/12/2026) : Ed25519 sur le moteur série de curve25519-dalek, le seul relu. Le drapeau vient
// de `.cargo/config.toml` ; une variable RUSTFLAGS le remplace et doit le reprendre. Pas pour rustdoc (`cfg(doc)`), qui
// ne reçoit pas ces drapeaux et ne produit pas de code.
#[cfg(all(not(curve25519_dalek_backend = "serial"), not(doc)))]
compile_error!(
    "Plisur se compile avec le moteur série de curve25519-dalek : --cfg curve25519_dalek_backend=\"serial\" (posé par \
     .cargo/config.toml ; une variable RUSTFLAGS doit le reprendre)"
);

use aws_lc_rs::signature::{KeyPair as _, ML_DSA_65, ML_DSA_65_SIGNING, PqdsaKeyPair, UnparsedPublicKey};
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use zeroize::Zeroizing;

/// Taille d'une clé publique ML-DSA-65.
pub const TAILLE_PUBLIQUE_MLDSA: usize = 1952;
/// Taille d'une signature ML-DSA-65.
pub const TAILLE_SIGNATURE_MLDSA: usize = 3309;

/// Erreur de signature ou de vérification, sans détail sur les clés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(String);

impl Erreur {
    fn new(message: impl Into<String>) -> Self {
        Erreur(message.into())
    }
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

/// 32 octets d'aléa du système, effacés de la mémoire à la fin.
pub fn graine() -> Result<Zeroizing<[u8; 32]>, Erreur> {
    let mut g = Zeroizing::new([0u8; 32]);
    getrandom::fill(g.as_mut()).map_err(|_| Erreur::new("aléa du système indisponible"))?;
    Ok(g)
}

/// Une clé ML-DSA-65, tirée d'une graine de 32 octets (FIPS 204, `ML-DSA.KeyGen_internal`).
pub struct MlDsa65(PqdsaKeyPair);

impl std::fmt::Debug for MlDsa65 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MlDsa65(…)")
    }
}

impl MlDsa65 {
    /// La clé de cette graine.
    pub fn depuis_graine(graine: &[u8; 32]) -> Result<Self, Erreur> {
        PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, graine)
            .map(MlDsa65)
            .map_err(|_| Erreur::new("graine ML-DSA-65 refusée"))
    }

    /// Partie publique (1 952 octets).
    pub fn publique(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    /// Signature de `message` (3 309 octets).
    pub fn signer(&self, message: &[u8]) -> Result<Vec<u8>, Erreur> {
        let mut signature = vec![0u8; ML_DSA_65_SIGNING.signature_len()];
        let n = self.0.sign(message, &mut signature).map_err(|_| Erreur::new("signature ML-DSA-65 impossible"))?;
        signature.truncate(n);
        Ok(signature)
    }
}

/// Vérifie une signature ML-DSA-65.
pub fn verifier_mldsa(publique: &[u8], message: &[u8], signature: &[u8]) -> Result<(), Erreur> {
    if publique.len() != TAILLE_PUBLIQUE_MLDSA {
        return Err(Erreur::new("clé publique ML-DSA-65 de 1 952 octets attendue"));
    }
    UnparsedPublicKey::new(&ML_DSA_65, publique)
        .verify(message, signature)
        .map_err(|_| Erreur::new("signature ML-DSA-65 fausse"))
}

/// Clé hybride : Ed25519 et ML-DSA-65.
#[derive(Debug)]
pub struct CleHybride {
    ed25519: SigningKey,
    mldsa: MlDsa65,
}

/// Partie publique d'une clé hybride.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PubliqueHybride {
    /// Partie Ed25519.
    pub ed25519: VerifyingKey,
    /// Partie ML-DSA-65 (1 952 octets).
    pub mldsa: Vec<u8>,
}

/// Signature hybride : les deux signatures du même message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureHybride {
    /// Signature Ed25519 (64 octets).
    pub ed25519: [u8; 64],
    /// Signature ML-DSA-65 (3 309 octets).
    pub mldsa: Vec<u8>,
}

impl CleHybride {
    /// La clé de ces deux graines.
    pub fn depuis_graines(ed25519: &[u8; 32], mldsa: &[u8; 32]) -> Result<Self, Erreur> {
        Ok(CleHybride { ed25519: SigningKey::from_bytes(ed25519), mldsa: MlDsa65::depuis_graine(mldsa)? })
    }

    /// Partie publique.
    pub fn publique(&self) -> PubliqueHybride {
        PubliqueHybride { ed25519: self.ed25519.verifying_key(), mldsa: self.mldsa.publique() }
    }

    /// Signe `message` (qui porte sa séparation de domaine) par les deux algorithmes.
    pub fn signer(&self, message: &[u8]) -> Result<SignatureHybride, Erreur> {
        Ok(SignatureHybride { ed25519: self.ed25519.sign(message).to_bytes(), mldsa: self.mldsa.signer(message)? })
    }
}

impl PubliqueHybride {
    /// Relit une partie publique : 32 octets Ed25519 (point valide), 1 952 octets ML-DSA-65.
    pub fn depuis_octets(ed25519: &[u8], mldsa: &[u8]) -> Result<Self, Erreur> {
        let ed: [u8; 32] = ed25519.try_into().map_err(|_| Erreur::new("clé publique Ed25519 de 32 octets attendue"))?;
        let ed25519 = VerifyingKey::from_bytes(&ed).map_err(|_| Erreur::new("clé publique Ed25519 invalide"))?;
        if mldsa.len() != TAILLE_PUBLIQUE_MLDSA {
            return Err(Erreur::new("clé publique ML-DSA-65 de 1 952 octets attendue"));
        }
        Ok(PubliqueHybride { ed25519, mldsa: mldsa.to_vec() })
    }

    /// Vérifie les deux signatures : une seule fausse, et tout est refusé.
    pub fn verifier(&self, message: &[u8], signature: &SignatureHybride) -> Result<(), Erreur> {
        self.ed25519
            .verify_strict(message, &Signature::from_bytes(&signature.ed25519))
            .map_err(|_| Erreur::new("signature Ed25519 fausse"))?;
        verifier_mldsa(&self.mldsa, message, &signature.mldsa)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn cle(n: u8) -> CleHybride {
        CleHybride::depuis_graines(&[n; 32], &[n.wrapping_add(1); 32]).unwrap()
    }

    #[test]
    fn signe_et_verifie() {
        let k = cle(1);
        let s = k.signer(b"domaine\0message").unwrap();
        assert_eq!(s.mldsa.len(), TAILLE_SIGNATURE_MLDSA);
        assert_eq!(k.publique().mldsa.len(), TAILLE_PUBLIQUE_MLDSA);
        k.publique().verifier(b"domaine\0message", &s).unwrap();
        // Mêmes graines, même clé : la graine suffit à la retrouver.
        assert_eq!(cle(1).publique(), k.publique());
        assert_ne!(cle(2).publique(), k.publique());
    }

    #[test]
    fn les_deux_signatures_exigees() {
        let (k, autre) = (cle(1), cle(2));
        let s = k.signer(b"m").unwrap();
        let s_autre = autre.signer(b"m").unwrap();
        let p = k.publique();
        assert!(p.verifier(b"m2", &s).is_err(), "autre message");
        let mut ed_faux = s.clone();
        ed_faux.ed25519 = s_autre.ed25519;
        assert!(p.verifier(b"m", &ed_faux).is_err(), "Ed25519 d'une autre clé");
        let mut ml_faux = s.clone();
        ml_faux.mldsa.clone_from(&s_autre.mldsa);
        assert!(p.verifier(b"m", &ml_faux).is_err(), "ML-DSA d'une autre clé");
        let mut ml_vide = s;
        ml_vide.mldsa.clear();
        assert!(p.verifier(b"m", &ml_vide).is_err(), "ML-DSA absente");
    }

    fn octets(hex: &str) -> Vec<u8> {
        hex.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
    }

    /// FIPS 204, `ML-DSA.KeyGen_internal` : vecteurs du NIST (usnistgov/ACVP-Server, commit c719d09ba78c,
    /// `gen-val/json-files/ML-DSA-keyGen-FIPS204/internalProjection.json`, ML-DSA-65, tcId 26 à 28). La graine doit
    /// donner la clé publique du NIST, comparée par son SHA-256 : c'est ce qui rend les cartes de Plisur lisibles par
    /// une autre mise en œuvre de FIPS 204, et ce qui prouve qu'AWS-LC lit la graine comme la norme.
    #[test]
    fn cle_publique_conforme_aux_vecteurs_du_nist() {
        for (graine, empreinte) in [
            (
                "89fa68c4fb91ef4b99881feec9c101b9b58387d20ac49067fcd0948ee63abdf7",
                "2e1ce7bf4fa9e8fe95222ee73e72656b3fda0c15b5f0fc0f5906f4a20254c9e7",
            ),
            (
                "27ccee12fe2bd8bb77367ecd5c81f479c095a190508fb17df51d0b1cb5454772",
                "49962f4f7bf85e6d002861111a38052d827a09a86f218002de15a890260911dc",
            ),
            (
                "c2d49092e5f46f6ff2850e02456a8722a261111089d3123af6781787e9ef1b5f",
                "d5d3e239a8418da1b29845a569c0efcd5a93cdb5d889f02ba34ce7edf4c73198",
            ),
        ] {
            let g: [u8; 32] = octets(graine).try_into().unwrap();
            let publique = MlDsa65::depuis_graine(&g).unwrap().publique();
            assert_eq!(publique.len(), TAILLE_PUBLIQUE_MLDSA);
            let h = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &publique);
            assert_eq!(h.as_ref(), octets(empreinte).as_slice(), "graine {graine}");
        }
    }

    #[test]
    fn parties_publiques_relues_ou_refusees() {
        let p = cle(3).publique();
        let relue = PubliqueHybride::depuis_octets(p.ed25519.as_bytes(), &p.mldsa).unwrap();
        assert_eq!(relue, p);
        assert!(PubliqueHybride::depuis_octets(&[0; 31], &p.mldsa).is_err());
        assert!(PubliqueHybride::depuis_octets(p.ed25519.as_bytes(), &p.mldsa[1..]).is_err());
        assert!(verifier_mldsa(&p.mldsa[..100], b"m", &[0; 3309]).is_err());
        let a = graine().unwrap();
        let b = graine().unwrap();
        assert_ne!(*a, *b);
    }
}
