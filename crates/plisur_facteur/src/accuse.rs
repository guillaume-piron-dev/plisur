//! Accusé de réception signé.
//!
//! Le facteur l'écrit dans `accuses/<id>.accuse` du déposant au moment de la remise. Il dit quel chiffré (empreinte
//! SHA-256 du contenu et du manifeste, taille) a été remis à qui et quand, et cite le maillon du journal qui
//! l'inscrit : une réécriture du journal se voit donc aussi chez les déposants. Il ne contient ni nom de fichier
//! d'origine ni contenu (ils sont dans le manifeste, chiffré pour le destinataire).
//!
//! Depuis le 22/12, version 2, **signature hybride** (doc 05 révisé) : Ed25519 et ML-DSA-65 sur le même texte, les
//! deux exigées.
//!
//! ```text
//! plisur-accuse v2
//! id: <32 hex>
//! deposant: <compte>
//! destinataire: <compte>
//! taille: <octets du chiffré>
//! sha256: <64 hex, contenu chiffré>
//! sha256_manifeste: <64 hex, manifeste chiffré>
//! remis_le: <secondes depuis 1970, UTC>
//! journal: <numéro> <empreinte du maillon>
//! transport: classique          (seulement pour un dépôt arrivé par la dérogation D9)
//! cle: plisur-accuses-hybride:<identifiant de la clé>
//! signature-ed25519: <base64url, Ed25519 sur « plisur-accuse-v2\0 » suivi de toutes les lignes au-dessus>
//! signature-mldsa65: <base64url, ML-DSA-65 sur le même message>
//! ```
//!
//! Les accusés v1 (Ed25519 seule, ligne `signature:` unique, clé `plisur-accuses-ed25519:…`) restent vérifiables, mais
//! seulement avec une clé d'avant : un accusé v1 qui citerait la moitié Ed25519 d'une clé hybride est refusé (sinon,
//! casser Ed25519 suffirait à en fabriquer).
//!
//! La lecture est stricte : toute autre forme (ligne en plus, espace, ordre, fin de ligne Windows) est refusée, et le
//! texte relu doit se réécrire à l'identique avant que les signatures soient seulement vérifiées.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signature, Signer as _};

use crate::cle::{Cle, Publique};
use crate::{Erreur, hex_valide, identifiant_valide, nom_valide};

/// Première ligne d'un accusé v1 (Ed25519 seule, avant le 22/12).
pub const ENTETE: &str = "plisur-accuse v1";
/// Première ligne d'un accusé v2 (hybride).
pub const ENTETE_V2: &str = "plisur-accuse v2";
/// Séparations de domaine : une signature d'accusé ne vaut pour rien d'autre, ni pour l'autre version.
const DOMAINE_V1: &[u8] = b"plisur-accuse-v1\0";
const DOMAINE_V2: &[u8] = b"plisur-accuse-v2\0";
/// Un accusé v2 fait environ 5 Kio (signature ML-DSA-65 de 3 309 octets) ; au-delà de 8 Kio, refusé sans lecture.
pub const TAILLE_MAX: usize = 8192;

/// Contenu d'un accusé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accuse {
    /// Identifiant du dépôt.
    pub id: String,
    /// Compte qui a déposé.
    pub deposant: String,
    /// Compte qui a reçu.
    pub destinataire: String,
    /// Taille du contenu chiffré, en octets.
    pub taille: u64,
    /// Empreinte du contenu chiffré.
    pub sha256: String,
    /// Empreinte du manifeste chiffré.
    pub sha256_manifeste: String,
    /// Heure de la remise (secondes depuis 1970, UTC).
    pub remis_le: u64,
    /// Numéro du maillon du journal.
    pub maillon: u64,
    /// Empreinte de ce maillon.
    pub empreinte_maillon: String,
    /// Dépôt arrivé par le port de la dérogation D9 (échange de clés classique possible) : dit dans l'accusé.
    pub classique: bool,
}

/// Un accusé vérifié, et la clé qui l'a signé (sa place dans la liste donnée à [`verifier`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verifie {
    /// Le contenu.
    pub accuse: Accuse,
    /// Indice de la clé dans la liste.
    pub cle: usize,
    /// Version du format : 1 (Ed25519 seule) ou 2 (hybride).
    pub version: u8,
}

impl Accuse {
    fn valider(&self) -> Result<(), Erreur> {
        let ok = identifiant_valide(&self.id)
            && nom_valide(&self.deposant)
            && nom_valide(&self.destinataire)
            && hex_valide(&self.sha256, 64)
            && hex_valide(&self.sha256_manifeste, 64)
            && hex_valide(&self.empreinte_maillon, 64)
            && self.maillon >= 1;
        if ok { Ok(()) } else { Err(Erreur::new("accusé mal formé")) }
    }

    fn corps(&self, entete: &str, cle: &str) -> String {
        format!(
            "{entete}\nid: {}\ndeposant: {}\ndestinataire: {}\ntaille: {}\nsha256: {}\nsha256_manifeste: {}\n\
             remis_le: {}\njournal: {} {}\n{}cle: {cle}\n",
            self.id,
            self.deposant,
            self.destinataire,
            self.taille,
            self.sha256,
            self.sha256_manifeste,
            self.remis_le,
            self.maillon,
            self.empreinte_maillon,
            if self.classique { "transport: classique\n" } else { "" },
        )
    }

    /// Texte signé de l'accusé : v2 hybride avec une clé hybride, v1 avec une clé d'avant.
    pub fn signer(&self, cle: &Cle) -> Result<String, Erreur> {
        self.valider()?;
        let publique = cle.publique();
        if !cle.hybride() {
            let corps = self.corps(ENTETE, &publique.texte());
            let signature = cle.ed25519.sign(&message(DOMAINE_V1, &corps));
            return Ok(format!("{corps}signature: {}\n", URL_SAFE_NO_PAD.encode(signature.to_bytes())));
        }
        let corps = self.corps(ENTETE_V2, &publique.identifiant());
        let m = message(DOMAINE_V2, &corps);
        let ed = cle.ed25519.sign(&m);
        let ml = cle.signer_mldsa(&m)?;
        Ok(format!(
            "{corps}signature-ed25519: {}\nsignature-mldsa65: {}\n",
            URL_SAFE_NO_PAD.encode(ed.to_bytes()),
            URL_SAFE_NO_PAD.encode(ml)
        ))
    }
}

fn message(domaine: &[u8], corps: &str) -> Vec<u8> {
    let mut m = Vec::with_capacity(domaine.len().saturating_add(corps.len()));
    m.extend_from_slice(domaine);
    m.extend_from_slice(corps.as_bytes());
    m
}

fn champ<'a>(lignes: &mut std::str::Split<'a, char>, cle: &str) -> Result<&'a str, Erreur> {
    lignes
        .next()
        .and_then(|l| l.strip_prefix(cle))
        .and_then(|l| l.strip_prefix(": "))
        .ok_or_else(|| Erreur::new(format!("accusé : ligne « {cle} » attendue")))
}

fn nombre(texte: &str, cle: &str) -> Result<u64, Erreur> {
    // Pas de zéro en tête, pas de signe : une seule écriture possible par valeur.
    if texte.is_empty() || (texte.len() > 1 && texte.starts_with('0')) || !texte.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Erreur::new(format!("accusé : « {cle} » n'est pas un nombre")));
    }
    texte.parse::<u64>().map_err(|_| Erreur::new(format!("accusé : « {cle} » hors limites")))
}

/// Coupe `texte` avant `marque` (la première ligne de signature) : (corps, lignes de signature).
fn couper<'a>(texte: &'a str, marque: &str) -> Result<(&'a str, &'a str), Erreur> {
    let coupe = texte.find(marque).ok_or_else(|| Erreur::new("accusé : signature absente"))?;
    let fin_corps = coupe.checked_add(1).ok_or_else(|| Erreur::new("accusé illisible"))?;
    let corps = texte.get(..fin_corps).ok_or_else(|| Erreur::new("accusé illisible"))?;
    let reste = texte.get(fin_corps..).ok_or_else(|| Erreur::new("accusé illisible"))?;
    Ok((corps, reste))
}

fn signature_b64(ligne: Option<&str>, cle: &str) -> Result<Vec<u8>, Erreur> {
    let b64 = ligne
        .and_then(|l| l.strip_prefix(cle))
        .and_then(|l| l.strip_prefix(": "))
        .ok_or_else(|| Erreur::new(format!("accusé : ligne « {cle} » attendue")))?;
    URL_SAFE_NO_PAD.decode(b64).map_err(|_| Erreur::new(format!("accusé : « {cle} » illisible")))
}
/// Vérifie un accusé avec les clés publiques connues du facteur (l'actuelle et les anciennes) et rend son contenu, la
/// clé qui l'a signé et la version du format.
pub fn verifier(texte: &str, cles: &[Publique]) -> Result<Verifie, Erreur> {
    if texte.len() > TAILLE_MAX {
        return Err(Erreur::new("accusé trop long"));
    }
    let version = match texte.split('\n').next() {
        Some(ENTETE) => 1u8,
        Some(ENTETE_V2) => 2,
        _ => return Err(Erreur::new(format!("accusé : « {ENTETE_V2} » ou « {ENTETE} » attendu en première ligne"))),
    };
    let marque = if version == 1 { "\nsignature: " } else { "\nsignature-ed25519: " };
    let (corps, signatures) = couper(texte, marque)?;

    let mut lignes = corps.split('\n');
    lignes.next();
    let id = champ(&mut lignes, "id")?.to_owned();
    let deposant = champ(&mut lignes, "deposant")?.to_owned();
    let destinataire = champ(&mut lignes, "destinataire")?.to_owned();
    let taille = nombre(champ(&mut lignes, "taille")?, "taille")?;
    let sha256 = champ(&mut lignes, "sha256")?.to_owned();
    let sha256_manifeste = champ(&mut lignes, "sha256_manifeste")?.to_owned();
    let remis_le = nombre(champ(&mut lignes, "remis_le")?, "remis_le")?;
    let (maillon, empreinte_maillon) = champ(&mut lignes, "journal")?
        .split_once(' ')
        .ok_or_else(|| Erreur::new("accusé : « journal » attend un numéro et une empreinte"))?;
    let maillon = nombre(maillon, "journal")?;
    let empreinte_maillon = empreinte_maillon.to_owned();
    let mut suivante = lignes.clone();
    let classique = suivante.next() == Some("transport: classique");
    if classique {
        lignes = suivante;
    }
    let cle_ecrite = champ(&mut lignes, "cle")?;
    if lignes.next() != Some("") || lignes.next().is_some() {
        return Err(Erreur::new("accusé : lignes en trop"));
    }
    let accuse = Accuse {
        id,
        deposant,
        destinataire,
        taille,
        sha256,
        sha256_manifeste,
        remis_le,
        maillon,
        empreinte_maillon,
        classique,
    };
    accuse.valider()?;

    // La clé citée, parmi celles qu'on connaît ; un accusé v1 n'est accepté que d'une clé d'avant.
    let trouvee = if version == 1 {
        cles.iter().position(|c| c.mldsa.is_none() && c.texte() == cle_ecrite)
    } else {
        cles.iter().position(|c| c.mldsa.is_some() && c.identifiant() == cle_ecrite)
    };
    let Some(indice) = trouvee else {
        let cite = Publique::depuis_texte(cle_ecrite).ok().map(|p| p.ed25519);
        if version == 1 && cles.iter().any(|c| c.mldsa.is_some() && Some(c.ed25519) == cite) {
            return Err(Erreur::new("accusé v1 au nom d'une clé hybride : refusé (Ed25519 seule ne suffit plus)"));
        }
        return Err(Erreur::new("accusé signé par une clé inconnue de ce facteur"));
    };
    let publique = cles.get(indice).ok_or_else(|| Erreur::new("accusé : clé introuvable"))?;
    let entete = if version == 1 { ENTETE } else { ENTETE_V2 };
    if accuse.corps(entete, cle_ecrite) != corps {
        return Err(Erreur::new("accusé : forme non canonique"));
    }

    let mut lignes_sig = signatures.split('\n');
    let (domaine, ed) = if version == 1 {
        (DOMAINE_V1, signature_b64(lignes_sig.next(), "signature")?)
    } else {
        (DOMAINE_V2, signature_b64(lignes_sig.next(), "signature-ed25519")?)
    };
    let ml = if version == 2 { Some(signature_b64(lignes_sig.next(), "signature-mldsa65")?) } else { None };
    if lignes_sig.next() != Some("") || lignes_sig.next().is_some() {
        return Err(Erreur::new("accusé : la signature doit finir l'accusé"));
    }
    let m = message(domaine, corps);
    let ed: [u8; 64] =
        ed.as_slice().try_into().map_err(|_| Erreur::new("accusé : signature Ed25519 de 64 octets attendue"))?;
    publique
        .ed25519
        .verify_strict(&m, &Signature::from_bytes(&ed))
        .map_err(|_| Erreur::new("accusé : signature Ed25519 fausse"))?;
    if let Some(ml) = ml {
        publique.verifier_mldsa(&m, &ml).map_err(|_| Erreur::new("accusé : signature ML-DSA-65 fausse"))?;
    }
    Ok(Verifie { accuse, cle: indice, version })
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn exemple() -> Accuse {
        Accuse {
            id: "0123456789abcdef0123456789abcdef".to_owned(),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 1234,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            remis_le: 1_797_870_000,
            maillon: 7,
            empreinte_maillon: "c".repeat(64),
            classique: false,
        }
    }

    /// Clé hybride tirée de `n`.
    fn cle(n: u8) -> Cle {
        Cle::depuis_graines(&[n; 32], Some(&[n.wrapping_add(100); 32])).unwrap()
    }

    /// Clé d'avant (Ed25519 seule) tirée de `n`.
    fn ancienne(n: u8) -> Cle {
        Cle::depuis_graines(&[n; 32], None).unwrap()
    }

    fn ligne<'a>(texte: &'a str, debut: &str) -> &'a str {
        texte.lines().find(|l| l.starts_with(debut)).unwrap()
    }

    #[test]
    fn signe_puis_verifie_en_hybride() -> Result<(), Erreur> {
        let texte = exemple().signer(&cle(1))?;
        assert!(texte.starts_with("plisur-accuse v2\nid: 0123456789abcdef0123456789abcdef\n"));
        assert!(texte.contains("\nsignature-ed25519: ") && texte.contains("\nsignature-mldsa65: "));
        assert!(texte.len() < TAILLE_MAX, "{} octets", texte.len());
        let v = verifier(&texte, &[ancienne(5).publique(), cle(1).publique()])?;
        assert_eq!((v.accuse, v.cle, v.version), (exemple(), 1, 2));
        Ok(())
    }

    #[test]
    fn les_deux_signatures_sont_exigees() -> Result<(), Erreur> {
        let texte = exemple().signer(&cle(1))?;
        let autre = exemple().signer(&cle(2))?;
        let publique = [cle(1).publique()];
        for debut in ["signature-mldsa65: ", "signature-ed25519: "] {
            let falsifie = texte.replace(ligne(&texte, debut), ligne(&autre, debut));
            assert!(verifier(&falsifie, &publique).is_err(), "{debut} d'une autre clé acceptée");
        }
        let sans_mldsa = texte.replace(&format!("{}\n", ligne(&texte, "signature-mldsa65: ")), "");
        assert!(verifier(&sans_mldsa, &publique).is_err());
        Ok(())
    }

    #[test]
    fn accuses_d_avant_toujours_verifiables_mais_pas_de_repli() -> Result<(), Erreur> {
        let v1 = exemple().signer(&ancienne(3))?;
        assert!(v1.starts_with("plisur-accuse v1\n") && v1.contains("\nsignature: "));
        let v = verifier(&v1, &[cle(1).publique(), ancienne(3).publique()])?;
        assert_eq!((v.cle, v.version), (1, 1));
        // Un accusé v1 au nom de la moitié Ed25519 d'une clé hybride : refusé, même bien signé.
        let faux = exemple().signer(&ancienne(4))?;
        let e = verifier(&faux, &[cle(4).publique()]).unwrap_err().to_string();
        assert!(e.contains("clé hybride"), "{e}");
        Ok(())
    }

    #[test]
    fn depot_par_la_derogation_dit_dans_l_accuse() -> Result<(), Erreur> {
        let classique = Accuse { classique: true, ..exemple() };
        let texte = classique.signer(&cle(1))?;
        assert!(texte.contains("\ntransport: classique\ncle: "), "{texte}");
        let publique = [cle(1).publique()];
        assert_eq!(verifier(&texte, &publique)?.accuse, classique);
        // La ligne ne peut être ni retirée, ni ajoutée, ni changée après signature.
        assert!(verifier(&texte.replacen("transport: classique\n", "", 1), &publique).is_err());
        let pq = exemple().signer(&cle(1))?;
        assert!(verifier(&pq.replacen("\ncle: ", "\ntransport: classique\ncle: ", 1), &publique).is_err());
        assert!(verifier(&texte.replacen("transport: classique", "transport: quantique", 1), &publique).is_err());
        Ok(())
    }

    #[test]
    fn toute_retouche_est_refusee() -> Result<(), Erreur> {
        for c in [cle(1), ancienne(1)] {
            let texte = exemple().signer(&c)?;
            let publique = [c.publique()];
            for (avant, apres) in [
                ("taille: 1234", "taille: 1235"),
                ("taille: 1234", "taille: 01234"),
                ("deposant: dupont", "deposant: durand"),
                ("journal: 7 ", "journal: 8 "),
                ("\nid:", "\nid :"),
            ] {
                let falsifie = texte.replacen(avant, apres, 1);
                assert_ne!(falsifie, texte);
                assert!(verifier(&falsifie, &publique).is_err(), "{avant} → {apres} accepté");
            }
            assert!(verifier(&texte.replace('\n', "\r\n"), &publique).is_err());
            assert!(verifier(&format!("{texte}\n"), &publique).is_err());
            assert!(verifier(&format!("x{texte}"), &publique).is_err());
            assert!(verifier(&texte, &[cle(2).publique(), ancienne(2).publique()]).is_err(), "autre clé");
            // Version changée : la séparation de domaine ne vaut que pour la sienne.
            let autre_version = if c.hybride() {
                texte.replacen("plisur-accuse v2", "plisur-accuse v1", 1)
            } else {
                texte.replacen("plisur-accuse v1", "plisur-accuse v2", 1)
            };
            assert!(verifier(&autre_version, &publique).is_err());
        }
        Ok(())
    }

    #[test]
    fn signature_d_une_autre_cle_refusee_meme_avec_la_bonne_ligne_cle() -> Result<(), Erreur> {
        // Un faussaire signe avec sa clé mais écrit l'identifiant de la clé du vrai facteur.
        let vrai = cle(1).publique();
        let faux = exemple().signer(&cle(9))?;
        let maquille = faux.replace(&cle(9).publique().identifiant(), &vrai.identifiant());
        assert!(verifier(&maquille, &[vrai]).is_err());
        Ok(())
    }

    #[test]
    fn accuse_mal_forme_jamais_signe() {
        let mut a = exemple();
        a.deposant = "du pont".to_owned();
        assert!(a.signer(&cle(1)).is_err());
        let mut b = exemple();
        b.maillon = 0;
        assert!(b.signer(&cle(1)).is_err());
    }
}
