//! Vérification de l'en-tête d'un fichier age déposé en mode B : la clé du fichier ne doit être enveloppée que pour
//! des destinataires post-quantiques (EXG-14).

/// Taille maximale d'en-tête acceptée.
pub const TAILLE_MAX_ENTETE: usize = 64 * 1024;

const VERSION: &[u8] = b"age-encryption.org/v1\n";
const TYPE_PQ: &str = "mlkem768x25519";

/// Résultat de l'examen du début d'un fichier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntetePq {
    /// En-tête complet et conforme ; il occupe ce nombre d'octets.
    Conforme(usize),
    /// Il faut plus d'octets pour conclure.
    Incomplet,
    /// Pas un fichier age, ou une enveloppe non post-quantique, ou en-tête trop long.
    Refuse(&'static str),
}

/// Examine le début d'un fichier age. Accepte seulement les stanzas `mlkem768x25519` (au moins une) et les stanzas
/// de « graisse » (`…-grease`) que les chiffreurs ajoutent pour éprouver les analyseurs.
pub fn verifier_entete_pq(debut: &[u8]) -> EntetePq {
    let Some(reste) = debut.strip_prefix(VERSION) else {
        return if VERSION.starts_with(debut) {
            EntetePq::Incomplet
        } else {
            EntetePq::Refuse("ce n'est pas un fichier age")
        };
    };
    let mut position = VERSION.len();
    let mut pq = 0usize;
    let mut morceau = reste;
    loop {
        let Some(fin_ligne) = morceau.iter().position(|&o| o == b'\n') else {
            return if debut.len() > TAILLE_MAX_ENTETE {
                EntetePq::Refuse("en-tête age trop long")
            } else {
                EntetePq::Incomplet
            };
        };
        let Some((ligne, apres)) = morceau.split_at_checked(fin_ligne) else {
            return EntetePq::Refuse("en-tête age illisible");
        };
        let apres = apres.get(1..).unwrap_or_default();
        position = match position.checked_add(fin_ligne).and_then(|p| p.checked_add(1)) {
            Some(p) if p <= TAILLE_MAX_ENTETE => p,
            _ => return EntetePq::Refuse("en-tête age trop long"),
        };
        if let Some(arguments) = ligne.strip_prefix(b"-> ") {
            let type_stanza = arguments.split(|&o| o == b' ').next().unwrap_or_default();
            match std::str::from_utf8(type_stanza) {
                Ok(TYPE_PQ) => pq = pq.saturating_add(1),
                Ok(t) if t.ends_with("-grease") => {}
                _ => return EntetePq::Refuse("fichier chiffré pour un destinataire non post-quantique"),
            }
        } else if ligne.starts_with(b"--- ") {
            return if pq == 0 {
                EntetePq::Refuse("aucun destinataire post-quantique")
            } else {
                EntetePq::Conforme(position)
            };
        }
        // Autre ligne : corps d'une stanza (base64), ignoré ici ; l'intégrité est vérifiée par le destinataire.
        morceau = apres;
    }
}
