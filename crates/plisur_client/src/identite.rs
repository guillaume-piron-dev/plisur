//! L'identité de l'utilisateur, née sur son poste et jamais ailleurs (doc 05 § 5) : rien n'est généré par le
//! serveur, rien ne lui est envoyé que la carte de contact.
//!
//! ```text
//! plisur-identite v1
//! nom: <nom affiché>
//! age: AGE-SECRET-KEY-PQ-1…        (identité age post-quantique : ML-KEM-768 + X25519)
//! recuperation: age1pq1…             (partie publique du kit de récupération ; son secret n'est jamais ici)
//! ed25519: <graine, base64url>       (clé de signature, partie Ed25519)
//! mldsa65: <graine, base64url>       (clé de signature, partie ML-DSA-65)
//! ```
//!
//! Fichier `identite.txt` du dossier du client, réservé à l'utilisateur (0600 sous Unix ; sous Windows, protégé en
//! plus par DPAPI : il ne s'ouvre que dans la session de l'utilisateur, sur ce poste), jamais écrasé. Les clés
//! secrètes sont effacées de la mémoire après usage. Sans elle, les fichiers reçus sont illisibles : le kit de
//! récupération ([`crate::kit`]), écrit à côté une seule fois, en garde une seconde identité.

use std::path::{Path, PathBuf};

use age::secrecy::ExposeSecret as _;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use plisur_signature::{CleHybride, SignatureHybride};
use zeroize::Zeroizing;

use crate::carte::Carte;
use crate::texte::{champs, nom_valide};
use crate::{Erreur, dossier};

/// Première ligne du fichier d'identité.
pub const ENTETE: &str = "plisur-identite v1";
/// Nom du fichier d'identité dans le dossier du client.
pub const FICHIER: &str = "identite.txt";

/// L'identité de l'utilisateur.
pub struct Identite {
    nom: String,
    age: age::pq::Identity,
    recuperation: String,
    signature: CleHybride,
}

impl std::fmt::Debug for Identite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identite").field("nom", &self.nom).finish_non_exhaustive()
    }
}

/// Chemin du fichier d'identité.
pub fn fichier(dossier_client: &Path) -> PathBuf {
    dossier_client.join(FICHIER)
}

fn graine_depuis(b64: &str, quoi: &str) -> Result<Zeroizing<[u8; 32]>, Erreur> {
    let octets = Zeroizing::new(
        URL_SAFE_NO_PAD.decode(b64).map_err(|_| Erreur::new(format!("identité : « {quoi} » illisible")))?,
    );
    let g: [u8; 32] =
        octets.as_slice().try_into().map_err(|_| Erreur::new(format!("identité : « {quoi} » de 32 octets attendu")))?;
    Ok(Zeroizing::new(g))
}

impl Identite {
    /// Crée une identité neuve pour `nom` dans le dossier du client ; refuse s'il en existe déjà une.
    pub fn creer(dossier_client: &Path, nom: &str) -> Result<Identite, Erreur> {
        if !nom_valide(nom) {
            return Err(Erreur::new(
                "nom refusé : de 1 à 64 caractères, sans espace au début ni à la fin, sans caractère de contrôle",
            ));
        }
        dossier::preparer(dossier_client)?;
        let f = fichier(dossier_client);
        if std::fs::symlink_metadata(&f).is_ok() {
            return Err(Erreur::new(format!(
                "{} existe déjà : une identité n'est jamais remplacée (les fichiers reçus deviendraient illisibles)",
                f.display()
            )));
        }
        let fichier_kit = dossier_client.join(crate::kit::FICHIER);
        if std::fs::symlink_metadata(&fichier_kit).is_ok() {
            return Err(Erreur::new(format!(
                "{} existe déjà, sans identité à côté : c'est le kit d'une autre identité, ou d'une création \
                 interrompue. Rangez-le ailleurs, puis recommencez",
                fichier_kit.display()
            )));
        }
        let age = age::pq::Identity::generate();
        let kit = crate::kit::Kit::generer(nom);
        let recuperation = kit.recuperation();
        let (ed, ml) = (plisur_signature::graine()?, plisur_signature::graine()?);
        let texte = Zeroizing::new(format!(
            "{ENTETE}\nnom: {nom}\nage: {}\nrecuperation: {recuperation}\ned25519: {}\nmldsa65: {}\n",
            age.to_string().expose_secret(),
            URL_SAFE_NO_PAD.encode(ed.as_ref()),
            URL_SAFE_NO_PAD.encode(ml.as_ref())
        ));
        let identite =
            Identite { nom: nom.to_owned(), age, recuperation, signature: CleHybride::depuis_graines(&ed, &ml)? };
        let empreinte = crate::envoi::hex(&identite.carte()?.empreinte());
        // Le kit d'abord : une identité sans kit ne se refait pas (elle n'est jamais remplacée), et sa carte
        // annoncerait une clé de récupération dont le secret est perdu. Un kit sans identité, lui, n'a encore rien à
        // rouvrir.
        kit.pour_carte(empreinte).ecrire(dossier_client)?;
        if let Err(e) = dossier::ecrire_secret(&f, texte.as_bytes(), true) {
            let _ = std::fs::remove_file(&fichier_kit);
            return Err(e);
        }
        Ok(identite)
    }

    /// Lit l'identité du dossier du client.
    pub fn lire(dossier_client: &Path) -> Result<Identite, Erreur> {
        let f = fichier(dossier_client);
        if std::fs::symlink_metadata(&f).is_err() {
            return Err(Erreur::new(format!(
                "pas d'identité dans {} : créez-la d'abord (plisur identite creer --nom …)",
                dossier_client.display()
            )));
        }
        let texte = dossier::lire_secret(&f)?;
        crate::kit::proteger_ancien(dossier_client);
        let (v, _) = champs(&texte, "identité", ENTETE, &["nom", "age", "recuperation", "ed25519", "mldsa65"], &[])?;
        let [nom, age, recuperation, ed, ml] = v.as_slice() else { return Err(Erreur::new("identité illisible")) };
        if !nom_valide(nom) {
            return Err(Erreur::new("identité : nom illisible"));
        }
        let age: age::pq::Identity =
            age.parse().map_err(|e| Erreur::new(format!("identité : identité age illisible ({e})")))?;
        recuperation
            .parse::<age::pq::Recipient>()
            .map_err(|_| Erreur::new("identité : clé de récupération illisible"))?;
        let signature = CleHybride::depuis_graines(&*graine_depuis(ed, "ed25519")?, &*graine_depuis(ml, "mldsa65")?)?;
        Ok(Identite { nom: (*nom).to_owned(), age, recuperation: (*recuperation).to_owned(), signature })
    }

    /// Le nom affiché.
    pub fn nom(&self) -> &str {
        &self.nom
    }

    /// Son nom, pour nommer un fichier à donner : lettres, chiffres et tirets, le reste en « _ ».
    pub fn nom_de_fichier(&self) -> String {
        self.nom().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect()
    }

    /// La carte de contact, à donner à ses correspondants.
    pub fn carte(&self) -> Result<Carte, Erreur> {
        Carte::nouvelle(&self.nom, &self.age.to_public().to_string(), &self.recuperation, self.signature.publique())
    }

    /// Le kit `kit` appartient-il à cette identité ? (sa clé publique est celle de la carte)
    pub fn verifier_kit(&self, kit: &crate::kit::Kit) -> Result<(), Erreur> {
        let carte = self.carte()?;
        if kit.recuperation() != carte.recuperation || kit.carte() != crate::envoi::hex(&carte.empreinte()) {
            return Err(Erreur::new(
                "ce kit n'appartient pas à cette identité : il ne rouvrirait pas vos fichiers ; gardez celui qui a \
                 été écrit à la création de votre identité",
            ));
        }
        Ok(())
    }

    /// L'identité age, pour déchiffrer ce qu'on reçoit.
    pub fn age(&self) -> &age::pq::Identity {
        &self.age
    }

    /// Signe `message` (qui porte sa séparation de domaine) par Ed25519 et ML-DSA-65.
    pub fn signer(&self, message: &[u8]) -> Result<SignatureHybride, Erreur> {
        Ok(self.signature.signer(message)?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn creee_sur_le_poste_relue_a_l_identique() {
        let d = tempfile::tempdir().unwrap();
        let dossier = d.path().join("client");
        let i = Identite::creer(&dossier, "Zoé Martin").unwrap();
        let carte = i.carte().unwrap();
        assert!(carte.age.starts_with("age1pq1"), "{}", carte.age);
        let relue = Identite::lire(&dossier).unwrap();
        assert_eq!(relue.nom(), "Zoé Martin");
        assert_eq!(relue.carte().unwrap(), carte);
        // La signature de l'identité relue se vérifie avec la carte.
        let s = relue.signer(b"plisur-essai\0message").unwrap();
        carte.signature.verifier(b"plisur-essai\0message", &s).unwrap();
        // Jamais remplacée.
        let e = Identite::creer(&dossier, "Autre").unwrap_err().to_string();
        assert!(e.contains("jamais remplacée"), "{e}");
        assert_eq!(Identite::lire(&dossier).unwrap().carte().unwrap(), carte);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(fichier(&dossier)).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600);
        }
        // Le kit, écrit à côté une seule fois, appartient à cette identité ; son secret n'est pas dans l'identité.
        let kit = crate::kit::Kit::lire(&dossier.join(crate::kit::FICHIER)).unwrap();
        relue.verifier_kit(&kit).unwrap();
        assert!(!dossier::lire_secret(&fichier(&dossier)).unwrap().contains(kit.texte().lines().last().unwrap()));
        // Sous Windows, aucune clé secrète en clair sur le disque.
        let disque = std::fs::read_to_string(fichier(&dossier)).unwrap();
        assert_eq!(disque.contains("AGE-SECRET-KEY"), !plisur_dpapi::DISPONIBLE);
        // Deux identités ne se ressemblent pas.
        let autre = Identite::creer(&d.path().join("autre"), "Zoé Martin").unwrap();
        assert_ne!(autre.carte().unwrap().empreinte(), carte.empreinte());
        assert!(autre.verifier_kit(&kit).is_err(), "le kit d'une autre identité est refusé");
    }

    /// Jamais d'identité sans son kit (relecture du 24/12, point 5) : si l'un des deux ne s'écrit pas, il ne reste ni
    /// l'un ni l'autre, et la création se recommence.
    #[test]
    fn ni_identite_sans_kit_ni_kit_sans_identite() {
        for bloque in [crate::kit::FICHIER, FICHIER] {
            let d = tempfile::tempdir().unwrap();
            // Un dossier à la place du fichier provisoire : cette écriture-là échoue.
            let obstacle = d.path().join(format!(".{bloque}.nouveau"));
            std::fs::create_dir(&obstacle).unwrap();
            assert!(Identite::creer(d.path(), "Zoé").is_err(), "{bloque}");
            assert!(!fichier(d.path()).exists() && !d.path().join(crate::kit::FICHIER).exists(), "{bloque}");
            std::fs::remove_dir(&obstacle).unwrap();
            Identite::creer(d.path(), "Zoé").unwrap();
        }
    }

    #[test]
    fn fichier_abime_refuse() {
        let d = tempfile::tempdir().unwrap();
        assert!(Identite::lire(d.path()).unwrap_err().to_string().contains("créez-la d'abord"));
        Identite::creer(d.path(), "Zoé").unwrap();
        let f = fichier(d.path());
        let texte = dossier::lire_secret(&f).unwrap();
        for (avant, apres) in [("ed25519: ", "ed25519: A"), ("age: AGE-", "age: XGE-"), ("nom: Zoé", "nom:  Zoé")] {
            std::fs::write(&f, texte.replacen(avant, apres, 1)).unwrap();
            assert!(Identite::lire(d.path()).is_err(), "{avant}");
        }
        assert!(Identite::creer(d.path().join("x").as_path(), " Zoé").is_err());
    }
}
