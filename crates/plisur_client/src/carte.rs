//! La carte de contact : ce qu'on donne à ses correspondants pour qu'ils puissent chiffrer pour soi et vérifier ses
//! signatures. Parties publiques seulement.
//!
//! ```text
//! plisur-carte v1
//! nom: <nom affiché>
//! age: age1pq1…                       (identité age post-quantique, pour recevoir)
//! recuperation: age1pq1…              (destinataire du kit de récupération, imprimé à part)
//! ed25519: <32 octets, base64url>     (clé de signature, partie Ed25519)
//! mldsa65: <1 952 octets, base64url>  (clé de signature, partie ML-DSA-65)
//! ```
//!
//! L'**empreinte** est le SHA-256 des quatre clés, séparé par domaine, sans le nom : changer de nom ne change pas
//! l'empreinte, changer de clé la change. Elle s'affiche en 30 chiffres. Le **numéro de sécurité** de deux personnes
//! est fait de leurs deux empreintes, rangées dans le même ordre des deux côtés : 60 chiffres, les mêmes sur les deux
//! postes, à comparer de vive voix ou en personne (comme les « numéros de sécurité » de Signal).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use plisur_signature::PubliqueHybride;
use sha2::{Digest as _, Sha256};

use crate::Erreur;
use crate::texte::{champs, nom_valide};

/// Première ligne d'une carte.
pub const ENTETE: &str = "plisur-carte v1";
/// Séparation de domaine de l'empreinte.
const DOMAINE_EMPREINTE: &[u8] = b"plisur-carte-v1\0";

/// Une carte de contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carte {
    /// Nom affiché, choisi par son titulaire.
    pub nom: String,
    /// Destinataire age post-quantique (`age1pq1…`).
    pub age: String,
    /// Destinataire age du kit de récupération : tout ce qu'on envoie au titulaire est chiffré aussi pour lui.
    pub recuperation: String,
    /// Clé publique de signature, Ed25519 + ML-DSA-65.
    pub signature: PubliqueHybride,
}

impl Carte {
    /// Une carte, après vérification du nom et du destinataire age.
    pub fn nouvelle(nom: &str, age: &str, recuperation: &str, signature: PubliqueHybride) -> Result<Carte, Erreur> {
        if !nom_valide(nom) {
            return Err(Erreur::new(
                "nom refusé : de 1 à 64 caractères, sans espace au début ni à la fin, sans caractère de contrôle",
            ));
        }
        for d in [age, recuperation] {
            d.parse::<age::pq::Recipient>()
                .map_err(|e| Erreur::new(format!("destinataire age post-quantique illisible : {e}")))?;
        }
        if age == recuperation {
            return Err(Erreur::new("carte : la clé de récupération doit différer de la clé de réception"));
        }
        Ok(Carte { nom: nom.to_owned(), age: age.to_owned(), recuperation: recuperation.to_owned(), signature })
    }

    /// Le texte de la carte.
    pub fn texte(&self) -> String {
        format!(
            "{ENTETE}\nnom: {}\nage: {}\nrecuperation: {}\ned25519: {}\nmldsa65: {}\n",
            self.nom,
            self.age,
            self.recuperation,
            URL_SAFE_NO_PAD.encode(self.signature.ed25519.as_bytes()),
            URL_SAFE_NO_PAD.encode(&self.signature.mldsa)
        )
    }

    /// Relit une carte ; toute autre écriture que celle de [`Carte::texte`] est refusée, à deux exceptions près, qui ne
    /// changent ni le sens ni l'empreinte : les fins de ligne Windows et la marque UTF-8 en tête, qu'ajoutent éditeurs et
    /// messageries (carte reçue par courriel, recopiée sous Windows).
    pub fn depuis_texte(texte: &str) -> Result<Carte, Erreur> {
        let texte = texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n");
        let (v, _) = champs(&texte, "carte", ENTETE, &["nom", "age", "recuperation", "ed25519", "mldsa65"], &[])?;
        let [nom, age, recuperation, ed, ml] = v.as_slice() else { return Err(Erreur::new("carte illisible")) };
        let decoder = |b64: &str, quoi: &str| {
            URL_SAFE_NO_PAD.decode(b64).map_err(|_| Erreur::new(format!("carte : « {quoi} » illisible")))
        };
        let signature = PubliqueHybride::depuis_octets(&decoder(ed, "ed25519")?, &decoder(ml, "mldsa65")?)?;
        let carte = Carte::nouvelle(nom, age, recuperation, signature)?;
        if carte.texte() != texte {
            return Err(Erreur::new("carte : forme non canonique"));
        }
        Ok(carte)
    }

    /// Le destinataire age de la carte.
    pub fn destinataire(&self) -> Result<age::pq::Recipient, Erreur> {
        self.age.parse().map_err(|e| Erreur::new(format!("destinataire age illisible : {e}")))
    }

    /// Les deux destinataires de tout ce qu'on envoie au titulaire : sa clé de réception et celle de son kit.
    pub fn destinataires(&self) -> Result<Vec<age::pq::Recipient>, Erreur> {
        [&self.age, &self.recuperation]
            .into_iter()
            .map(|d| d.parse().map_err(|e| Erreur::new(format!("destinataire age illisible : {e}"))))
            .collect()
    }

    /// Empreinte des quatre clés (sans le nom).
    pub fn empreinte(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(DOMAINE_EMPREINTE);
        for partie in [
            self.age.as_bytes(),
            self.recuperation.as_bytes(),
            self.signature.ed25519.as_bytes(),
            &self.signature.mldsa,
        ] {
            h.update(u64::try_from(partie.len()).unwrap_or(u64::MAX).to_be_bytes());
            h.update(partie);
        }
        h.finalize().into()
    }

    /// L'empreinte en 30 chiffres, par groupes de cinq.
    pub fn chiffres(&self) -> String {
        chiffres(&self.empreinte())
    }
}

/// 30 chiffres tirés d'une empreinte : six blocs de 5 octets, chacun réduit à 5 chiffres (comme Signal).
pub fn chiffres(empreinte: &[u8; 32]) -> String {
    empreinte
        .as_chunks::<5>()
        .0
        .iter()
        .map(|bloc| {
            let n = bloc
                .iter()
                .try_fold(0u64, |acc, &o| acc.checked_mul(256)?.checked_add(u64::from(o)))
                .and_then(|n| n.checked_rem(100_000))
                .unwrap_or(0);
            format!("{n:05}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Le numéro de sécurité de deux cartes : 60 chiffres, le même vu de chaque côté.
pub fn numero_de_securite(moi: &Carte, contact: &Carte) -> String {
    let mut deux = [moi.chiffres(), contact.chiffres()];
    deux.sort();
    deux.join(" ")
}

/// Les seuls chiffres d'un numéro saisi (espaces, tirets et retours à la ligne ignorés).
pub fn seulement_les_chiffres(saisi: &str) -> String {
    saisi.chars().filter(char::is_ascii_digit).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use plisur_signature::CleHybride;

    pub(crate) fn carte(nom: &str, n: u8) -> Carte {
        let age = age::pq::Identity::generate().to_public().to_string();
        let recuperation = age::pq::Identity::generate().to_public().to_string();
        let signature = CleHybride::depuis_graines(&[n; 32], &[n.wrapping_add(1); 32]).unwrap().publique();
        Carte::nouvelle(nom, &age, &recuperation, signature).unwrap()
    }

    #[test]
    fn texte_relu_a_l_identique() {
        let c = carte("Cabinet Martin", 1);
        let texte = c.texte();
        assert!(texte.starts_with("plisur-carte v1\nnom: Cabinet Martin\nage: age1pq1"), "{texte}");
        assert_eq!(Carte::depuis_texte(&texte).unwrap(), c);
        for (avant, apres) in [("nom: Cabinet", "nom:  Cabinet"), ("\nage: ", "\nage:  "), ("v1\n", "v2\n")] {
            assert!(Carte::depuis_texte(&texte.replacen(avant, apres, 1)).is_err(), "{avant}");
        }
        // Recopiée sous Windows (fins de ligne, marque UTF-8) : la même carte ; un « \r » seul reste refusé.
        assert_eq!(Carte::depuis_texte(&texte.replace('\n', "\r\n")).unwrap(), c);
        assert_eq!(Carte::depuis_texte(&format!("\u{feff}{}", texte.replace('\n', "\r\n"))).unwrap(), c);
        assert!(Carte::depuis_texte(&texte.replacen('\n', "\r", 1)).is_err());
        assert!(Carte::depuis_texte(&format!("\u{feff}\u{feff}{texte}")).is_err());
        assert!(Carte::depuis_texte(&format!("{texte}\n")).is_err());
        let sans_pq = texte.replacen("age: age1pq1", "age: age1", 1);
        assert!(Carte::depuis_texte(&sans_pq).is_err(), "seul un destinataire post-quantique est accepté");
    }

    #[test]
    fn empreinte_suit_les_cles_pas_le_nom() {
        let c = carte("Zoé", 2);
        let renommee = Carte { nom: "Zoé Martin".into(), ..c.clone() };
        assert_eq!(c.empreinte(), renommee.empreinte());
        let autre_cle = Carte { signature: carte("x", 3).signature, ..c.clone() };
        assert_ne!(c.empreinte(), autre_cle.empreinte());
        // Une clé de récupération remplacée (par un tiers qui voudrait lire) change l'empreinte.
        let autre_kit = Carte { recuperation: carte("y", 4).recuperation, ..c.clone() };
        assert_ne!(c.empreinte(), autre_kit.empreinte());
        assert_eq!(c.destinataires().unwrap().len(), 2);
        let chiffres = c.chiffres();
        assert_eq!(chiffres.len(), 35, "{chiffres}");
        assert_eq!(seulement_les_chiffres(&chiffres).len(), 30);
    }

    #[test]
    fn numero_de_securite_le_meme_des_deux_cotes() {
        let (a, b) = (carte("Alice", 4), carte("Bob", 5));
        let n = numero_de_securite(&a, &b);
        assert_eq!(n, numero_de_securite(&b, &a));
        assert_eq!(seulement_les_chiffres(&n).len(), 60);
        assert_ne!(n, numero_de_securite(&a, &carte("Bob", 6)));
        assert_eq!(seulement_les_chiffres("12345-67890\n 1"), "12345678901");
    }
}
