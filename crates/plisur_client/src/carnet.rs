//! Les contacts (doc 05 § 5) : la carte de chaque correspondant, et ce qu'on en sait. On n'envoie qu'à un contact
//! **vérifié** : son numéro de sécurité a été comparé de vive voix ou en personne. Une clé qui change pour un même
//! nom bloque l'envoi jusqu'à une nouvelle vérification : c'est exactement ce que ferait quelqu'un qui se fait passer
//! pour lui.
//!
//! Un fichier par contact dans `contacts/` (nommé d'après le nom du contact, haché) :
//!
//! ```text
//! plisur-contact v1
//! <la carte, sans sa première ligne>
//! verifie: <empreinte, 64 hex> <heure de la vérification, secondes depuis 1970>   (une fois vérifié)
//! ancienne: <empreinte de la clé d'avant, 64 hex>                                   (après un changement de clé)
//! ```

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::carte::{self, Carte};
use crate::texte::champs;
use crate::{Erreur, dossier};

/// Première ligne d'un fichier de contact.
pub const ENTETE: &str = "plisur-contact v1";
/// Dossier des contacts, dans le dossier du client.
pub const DOSSIER: &str = "contacts";

/// Ce qu'on sait d'un contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etat {
    /// Carte reçue, numéro de sécurité pas encore comparé : pas d'envoi.
    NonVerifie,
    /// Numéro comparé et confirmé, à cette heure.
    Verifie {
        /// Heure de la vérification (secondes depuis 1970, UTC).
        le: u64,
    },
    /// La clé a changé depuis la carte connue : pas d'envoi avant une nouvelle vérification.
    CleChangee {
        /// Empreinte de la clé d'avant (64 hex).
        ancienne: String,
    },
}

/// Un contact du carnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// Sa carte.
    pub carte: Carte,
    /// Ce qu'on en sait.
    pub etat: Etat,
}

/// Ce qu'a fait [`Carnet::ajouter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ajout {
    /// Contact nouveau, à vérifier.
    Nouveau,
    /// Même carte que celle déjà connue : rien de changé.
    Inchange,
    /// Même nom, autre clé : à vérifier de nouveau, envoi bloqué.
    CleChangee,
}

/// Pourquoi on ne peut pas envoyer à ce contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refus {
    /// Aucun contact de ce nom.
    Inconnu,
    /// Numéro de sécurité jamais comparé.
    NonVerifie,
    /// Clé changée depuis la dernière vérification.
    CleChangee,
}

impl std::fmt::Display for Refus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refus::Inconnu => "contact inconnu : ajoutez d'abord sa carte (plisur contact ajouter …)",
            Refus::NonVerifie => {
                "contact pas encore vérifié : comparez avec lui le numéro de sécurité, de vive voix ou en personne \
                 (plisur contact numero …), puis plisur contact verifier …"
            }
            Refus::CleChangee => {
                "la clé de ce contact a changé depuis votre vérification : envoi bloqué. Appelez-le pour savoir \
                 pourquoi (nouveau poste ?), comparez le nouveau numéro, puis vérifiez de nouveau"
            }
        })
    }
}

fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Le carnet de contacts du client.
#[derive(Debug)]
pub struct Carnet {
    dossier: PathBuf,
}

impl Carnet {
    /// Le carnet du dossier du client (créé s'il manque).
    pub fn ouvrir(dossier_client: &Path) -> Result<Carnet, Erreur> {
        let d = dossier_client.join(DOSSIER);
        dossier::preparer(dossier_client)?;
        dossier::preparer(&d)?;
        Ok(Carnet { dossier: d })
    }

    fn fichier(&self, nom: &str) -> PathBuf {
        let h = Sha256::digest(nom.as_bytes());
        self.dossier.join(format!("{}.contact", hex(h.get(..12).unwrap_or_default())))
    }

    fn ecrire(&self, contact: &Contact) -> Result<(), Erreur> {
        let carte = contact.carte.texte();
        let mut texte = format!("{ENTETE}\n{}", carte.strip_prefix(carte::ENTETE).unwrap_or(&carte).trim_start());
        match &contact.etat {
            Etat::NonVerifie => {}
            Etat::Verifie { le } => texte.push_str(&format!("verifie: {} {le}\n", hex(&contact.carte.empreinte()))),
            Etat::CleChangee { ancienne } => texte.push_str(&format!("ancienne: {ancienne}\n")),
        }
        dossier::ecrire_prive(&self.fichier(&contact.carte.nom), texte.as_bytes(), false)
    }

    fn lire(chemin: &Path) -> Result<Contact, Erreur> {
        let texte = dossier::lire(chemin)?;
        let (v, options) = champs(
            &texte,
            "contact",
            ENTETE,
            &["nom", "age", "recuperation", "ed25519", "mldsa65"],
            &["verifie", "ancienne"],
        )?;
        let [nom, age, recuperation, ed, ml] = v.as_slice() else { return Err(Erreur::new("contact illisible")) };
        let carte = Carte::depuis_texte(&format!(
            "{}\nnom: {nom}\nage: {age}\nrecuperation: {recuperation}\ned25519: {ed}\nmldsa65: {ml}\n",
            carte::ENTETE
        ))?;
        let etat = match options.as_slice() {
            [Some(verifie), None] => {
                let (empreinte, le) =
                    verifie.split_once(' ').ok_or_else(|| Erreur::new("contact : « verifie » illisible"))?;
                let le = le.parse().map_err(|_| Erreur::new("contact : heure de vérification illisible"))?;
                // Une vérification ne vaut que pour la clé vérifiée.
                if empreinte == hex(&carte.empreinte()) {
                    Etat::Verifie { le }
                } else {
                    Etat::CleChangee { ancienne: empreinte.to_owned() }
                }
            }
            [None, Some(ancienne)] => Etat::CleChangee { ancienne: (*ancienne).to_owned() },
            [None, None] => Etat::NonVerifie,
            _ => return Err(Erreur::new("contact illisible")),
        };
        Ok(Contact { carte, etat })
    }

    /// Le contact de ce nom, s'il existe.
    pub fn trouver(&self, nom: &str) -> Result<Option<Contact>, Erreur> {
        let f = self.fichier(nom);
        if std::fs::symlink_metadata(&f).is_err() {
            return Ok(None);
        }
        let c = Carnet::lire(&f)?;
        if c.carte.nom != nom {
            return Err(Erreur::new(format!("{} : contact d'un autre nom", f.display())));
        }
        Ok(Some(c))
    }

    /// Tous les contacts, par nom ; un fichier illisible est une erreur (jamais ignoré en silence).
    pub fn lister(&self) -> Result<Vec<Contact>, Erreur> {
        let entrees =
            std::fs::read_dir(&self.dossier).map_err(|e| Erreur::new(format!("{} : {e}", self.dossier.display())))?;
        let mut contacts = Vec::new();
        for e in entrees.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "contact") {
                contacts.push(Carnet::lire(&p)?);
            }
        }
        contacts.sort_by(|a, b| a.carte.nom.cmp(&b.carte.nom));
        Ok(contacts)
    }

    /// Ajoute la carte d'un correspondant. Pour un nom déjà connu avec une autre clé, la nouvelle carte remplace
    /// l'ancienne, mais l'envoi est bloqué jusqu'à une nouvelle vérification.
    pub fn ajouter(&self, carte: Carte) -> Result<Ajout, Erreur> {
        match self.trouver(&carte.nom)? {
            None => {
                self.ecrire(&Contact { carte, etat: Etat::NonVerifie })?;
                Ok(Ajout::Nouveau)
            }
            Some(c) if c.carte.empreinte() == carte.empreinte() => Ok(Ajout::Inchange),
            Some(c) => {
                let ancienne = match c.etat {
                    Etat::CleChangee { ancienne } => ancienne,
                    _ => hex(&c.carte.empreinte()),
                };
                self.ecrire(&Contact { carte, etat: Etat::CleChangee { ancienne } })?;
                Ok(Ajout::CleChangee)
            }
        }
    }

    /// Le numéro de sécurité à comparer avec ce contact.
    pub fn numero(&self, nom: &str, moi: &Carte) -> Result<String, Erreur> {
        let c = self.trouver(nom)?.ok_or_else(|| Erreur::new(Refus::Inconnu.to_string()))?;
        Ok(carte::numero_de_securite(moi, &c.carte))
    }

    /// Marque le contact vérifié si `saisi` est bien le numéro de sécurité (seuls les chiffres comptent). Un numéro
    /// différent ne change rien et dit de ne pas envoyer.
    pub fn verifier(&self, nom: &str, saisi: &str, moi: &Carte, maintenant: u64) -> Result<(), Erreur> {
        let c = self.trouver(nom)?.ok_or_else(|| Erreur::new(Refus::Inconnu.to_string()))?;
        let attendu = carte::seulement_les_chiffres(&carte::numero_de_securite(moi, &c.carte));
        if carte::seulement_les_chiffres(saisi) != attendu {
            return Err(Erreur::new(
                "le numéro ne correspond pas : rien n'est marqué vérifié. N'envoyez rien à ce contact ; comparez de \
                 nouveau, de vive voix ou en personne",
            ));
        }
        self.ecrire(&Contact { carte: c.carte, etat: Etat::Verifie { le: maintenant } })
    }

    /// La carte d'un contact à qui l'on peut envoyer, ou pourquoi on ne peut pas.
    pub fn pour_envoyer(&self, nom: &str) -> Result<Result<Carte, Refus>, Erreur> {
        Ok(match self.trouver(nom)? {
            None => Err(Refus::Inconnu),
            Some(Contact { carte, etat: Etat::Verifie { .. } }) => Ok(carte),
            Some(Contact { etat: Etat::NonVerifie, .. }) => Err(Refus::NonVerifie),
            Some(Contact { etat: Etat::CleChangee { .. }, .. }) => Err(Refus::CleChangee),
        })
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::carte::tests::carte;

    #[test]
    fn pas_d_envoi_avant_verification() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        let (moi, bob) = (carte("Alice", 1), carte("Bob", 2));
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Err(Refus::Inconnu));
        assert_eq!(carnet.ajouter(bob.clone()).unwrap(), Ajout::Nouveau);
        assert_eq!(carnet.ajouter(bob.clone()).unwrap(), Ajout::Inchange);
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Err(Refus::NonVerifie));
        // Un mauvais numéro ne vérifie rien.
        let numero = carnet.numero("Bob", &moi).unwrap();
        let mut faux: Vec<char> = carte::seulement_les_chiffres(&numero).chars().collect();
        if let Some(c) = faux.first_mut() {
            *c = if *c == '9' { '0' } else { '9' };
        }
        assert!(carnet.verifier("Bob", &faux.iter().collect::<String>(), &moi, 10).is_err());
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Err(Refus::NonVerifie));
        // Le bon numéro, tapé avec d'autres espaces.
        carnet.verifier("Bob", &numero.replace(' ', ""), &moi, 10).unwrap();
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Ok(bob.clone()));
        assert_eq!(carnet.lister().unwrap(), vec![Contact { carte: bob, etat: Etat::Verifie { le: 10 } }]);
    }

    #[test]
    fn cle_changee_bloque_jusqu_a_la_nouvelle_verification() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        let (moi, bob) = (carte("Alice", 1), carte("Bob", 2));
        carnet.ajouter(bob.clone()).unwrap();
        carnet.verifier("Bob", &carnet.numero("Bob", &moi).unwrap(), &moi, 10).unwrap();
        // Quelqu'un envoie une carte « Bob » avec une autre clé.
        assert_eq!(carnet.ajouter(carte("Bob", 9)).unwrap(), Ajout::CleChangee);
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Err(Refus::CleChangee));
        let attendu = Etat::CleChangee { ancienne: hex(&bob.empreinte()) };
        assert_eq!(carnet.trouver("Bob").unwrap().unwrap().etat, attendu);
        // L'ancienne empreinte reste celle de la clé vérifiée, même après une autre carte.
        carnet.ajouter(carte("Bob", 8)).unwrap();
        assert_eq!(carnet.trouver("Bob").unwrap().unwrap().etat, attendu);
        // Nouvelle vérification de la carte en place : l'envoi reprend.
        let actuelle = carnet.trouver("Bob").unwrap().unwrap().carte;
        carnet.verifier("Bob", &carnet.numero("Bob", &moi).unwrap(), &moi, 20).unwrap();
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Ok(actuelle));
    }

    #[test]
    fn fichier_retouche_ne_vaut_pas_verification() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        let (moi, bob) = (carte("Alice", 1), carte("Bob", 2));
        carnet.ajouter(bob.clone()).unwrap();
        carnet.verifier("Bob", &carnet.numero("Bob", &moi).unwrap(), &moi, 10).unwrap();
        // La carte remplacée dans le fichier, la ligne « verifie » gardée : elle ne vaut plus.
        let f = carnet.fichier("Bob");
        let texte = std::fs::read_to_string(&f).unwrap();
        let sans_entete = |c: &Carte| c.texte().replacen("plisur-carte v1\n", "", 1);
        let retouche = texte.replacen(&sans_entete(&bob), &sans_entete(&carte("Bob", 7)), 1);
        assert_ne!(retouche, texte);
        std::fs::write(&f, retouche).unwrap();
        assert_eq!(carnet.pour_envoyer("Bob").unwrap(), Err(Refus::CleChangee));
        std::fs::write(&f, "n'importe quoi\n").unwrap();
        assert!(carnet.lister().is_err(), "un fichier illisible n'est jamais ignoré");
    }
}
