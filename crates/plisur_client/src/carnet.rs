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
//! compte: <son compte sur le serveur>                                             (après un envoi fini vers ce compte)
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
    /// Son compte sur le serveur, d'après le dernier envoi fini vers lui.
    pub compte: Option<String>,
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
    /// Clé déjà connue sous un autre nom : rien d'ajouté. Deux contacts pour une clé, et un fichier reçu porterait l'un
    /// ou l'autre nom.
    DejaConnue {
        /// Le contact qui a cette clé.
        nom: String,
    },
}

impl Ajout {
    /// Ce qu'il faut dire à l'utilisateur de l'ajout de la carte de `nom`.
    pub fn message(&self, nom: &str) -> String {
        let mut t = match self {
            Ajout::Nouveau => format!(
                "Contact « {nom} » ajouté, pas encore vérifié : comparez le numéro de sécurité avec lui, de vive voix \
                 (plisur contact numero \"{nom}\")."
            ),
            Ajout::Inchange => format!("Contact « {nom} » déjà connu avec cette carte : rien de changé."),
            Ajout::CleChangee => format!(
                "ATTENTION : la clé de « {nom} » a changé. Envoi bloqué jusqu'à une nouvelle vérification : \
                 appelez-le pour savoir pourquoi, puis comparez le nouveau numéro."
            ),
            Ajout::DejaConnue { nom: connu } => format!(
                "ATTENTION : la carte de « {nom} » porte la clé de votre contact « {connu} ». Rien n'est ajouté : \
                 c'est la même personne sous un autre nom, ou quelqu'un qui emprunte sa carte. Continuez avec « {connu} »."
            ),
        };
        if matches!(self, Ajout::Nouveau | Ajout::CleChangee) && crate::nom::ecritures_melees(nom) {
            t.push_str(
                "\nATTENTION : ce nom mêle des lettres de plusieurs alphabets : il peut imiter celui d'un autre contact.",
            );
        }
        t
    }
}

/// Le contact dont la clé a cette empreinte (hexadécimal). Un carnet d'avant peut en avoir deux pour la même : le
/// vérifié d'abord.
pub(crate) fn par_empreinte<'c>(contacts: &'c [Contact], empreinte: &str) -> Option<&'c Contact> {
    let mut les_siens = contacts.iter().filter(|c| hex(&c.carte.empreinte()) == empreinte);
    let premier = les_siens.next()?;
    let verifie = |c: &&Contact| matches!(c.etat, Etat::Verifie { .. });
    if verifie(&premier) { Some(premier) } else { les_siens.find(verifie).or(Some(premier)) }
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

    /// Le dossier du client auquel appartient ce carnet.
    pub(crate) fn dossier_client(&self) -> &Path {
        self.dossier.parent().unwrap_or(&self.dossier)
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
        if let Some(c) = &contact.compte {
            texte.push_str(&format!("compte: {c}\n"));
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
            &["verifie", "ancienne", "compte"],
        )?;
        let [nom, age, recuperation, ed, ml] = v.as_slice() else { return Err(Erreur::new("contact illisible")) };
        let carte = Carte::depuis_texte(&format!(
            "{}\nnom: {nom}\nage: {age}\nrecuperation: {recuperation}\ned25519: {ed}\nmldsa65: {ml}\n",
            carte::ENTETE
        ))?;
        let [verifie, ancienne, compte] = options.as_slice() else { return Err(Erreur::new("contact illisible")) };
        let compte = compte.map(str::to_owned);
        if compte.as_deref().is_some_and(|c| !crate::ssh::compte_valide(c)) {
            return Err(Erreur::new("contact : compte illisible"));
        }
        let etat = match (verifie, ancienne) {
            (Some(verifie), None) => {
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
            (None, Some(ancienne)) => Etat::CleChangee { ancienne: (*ancienne).to_owned() },
            (None, None) => Etat::NonVerifie,
            _ => return Err(Erreur::new("contact illisible")),
        };
        Ok(Contact { carte, etat, compte })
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
        // Vérifié ici, pas à la lecture : un contact déjà au carnet doit rester lisible.
        if carte.nom.chars().any(crate::nom::caractere_invisible) {
            return Err(Erreur::new("nom de contact refusé : il contient un caractère invisible"));
        }
        let empreinte = carte.empreinte();
        if let Some(c) =
            self.lister()?.into_iter().find(|c| c.carte.nom != carte.nom && c.carte.empreinte() == empreinte)
        {
            return Ok(Ajout::DejaConnue { nom: c.carte.nom });
        }
        match self.trouver(&carte.nom)? {
            None => {
                self.ecrire(&Contact { carte, etat: Etat::NonVerifie, compte: None })?;
                Ok(Ajout::Nouveau)
            }
            Some(c) if c.carte.empreinte() == carte.empreinte() => Ok(Ajout::Inchange),
            Some(c) => {
                let ancienne = match c.etat {
                    Etat::CleChangee { ancienne } => ancienne,
                    _ => hex(&c.carte.empreinte()),
                };
                self.ecrire(&Contact { carte, etat: Etat::CleChangee { ancienne }, compte: c.compte })?;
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
        self.ecrire(&Contact { carte: c.carte, etat: Etat::Verifie { le: maintenant }, compte: c.compte })
    }

    /// Retient le compte de ce contact sur le serveur, après un envoi fini vers lui.
    pub(crate) fn noter_compte(&self, nom: &str, compte: &str) -> Result<(), Erreur> {
        match self.trouver(nom)? {
            Some(c) if c.compte.as_deref() != Some(compte) => {
                self.ecrire(&Contact { compte: Some(compte.to_owned()), ..c })
            }
            _ => Ok(()),
        }
    }

    /// Contrôle le compte qu'un agent IA propose pour ce contact : refusé si un envoi est déjà parti vers un autre (un
    /// texte lu par l'agent a pu le lui souffler). Rend vrai si aucun envoi n'a encore dit quel est le sien.
    pub fn compte_propose(&self, nom: &str, compte: &str) -> Result<bool, Erreur> {
        match self.trouver(nom)?.and_then(|c| c.compte) {
            None => Ok(true),
            Some(c) if c == compte => Ok(false),
            Some(c) => Err(Erreur::new(format!(
                "« {nom} » reçoit d'habitude sur le compte « {c} », pas « {compte} » : refusé. S'il en a changé, \
                 faites vous-même le prochain envoi (plisur envoyer, ou la fenêtre)"
            ))),
        }
    }

    /// La carte d'un contact à qui l'on peut envoyer, ou pourquoi on ne peut pas.
    pub fn pour_envoyer(&self, nom: &str) -> Result<Result<Carte, Refus>, Erreur> {
        Ok(match self.trouver(nom)? {
            None => Err(Refus::Inconnu),
            Some(Contact { carte, etat: Etat::Verifie { .. }, .. }) => Ok(carte),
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
        assert_eq!(
            carnet.lister().unwrap(),
            vec![Contact { carte: bob, etat: Etat::Verifie { le: 10 }, compte: None }]
        );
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

    /// Relecture du 23/12, B4 : une clé n'a qu'un nom au carnet ; un nom qui en imite un autre est signalé.
    #[test]
    fn une_cle_un_seul_nom() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        let (moi, bob) = (carte("Alice", 1), carte("Bob", 2));
        carnet.ajouter(bob.clone()).unwrap();
        carnet.verifier("Bob", &carnet.numero("Bob", &moi).unwrap(), &moi, 10).unwrap();
        let sous_un_autre_nom = Carte { nom: "Banque".to_owned(), ..bob.clone() };
        let r = carnet.ajouter(sous_un_autre_nom.clone()).unwrap();
        assert_eq!(r, Ajout::DejaConnue { nom: "Bob".to_owned() });
        assert!(r.message("Banque").contains("votre contact « Bob »") && carnet.trouver("Banque").unwrap().is_none());
        // Un carnet d'avant qui a déjà les deux : le contact vérifié donne son nom au fichier reçu.
        carnet.ecrire(&Contact { carte: sous_un_autre_nom, etat: Etat::NonVerifie, compte: None }).unwrap();
        let contacts = carnet.lister().unwrap();
        assert_eq!(contacts.len(), 2);
        assert_eq!(par_empreinte(&contacts, &hex(&bob.empreinte())).unwrap().carte.nom, "Bob");
        assert!(par_empreinte(&contacts, "00").is_none());
        // « Bоb » avec un « о » cyrillique.
        let r = carnet.ajouter(carte("B\u{43e}b", 3)).unwrap();
        assert!(r == Ajout::Nouveau && r.message("B\u{43e}b").contains("plusieurs alphabets"));
        assert!(
            !Ajout::Nouveau.message("Zoé").contains("alphabets") && !Ajout::Nouveau.message("Борис").contains("alph")
        );
    }

    /// Relecture du 23/12, B5 : le compte d'un contact est retenu, à travers une vérification et un changement de clé.
    #[test]
    fn compte_retenu_et_autre_compte_refuse_a_l_agent() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        let moi = carte("Alice", 1);
        carnet.ajouter(carte("Bob", 2)).unwrap();
        assert!(carnet.compte_propose("Bob", "bob").unwrap(), "premier envoi");
        carnet.noter_compte("Bob", "bob").unwrap();
        carnet.verifier("Bob", &carnet.numero("Bob", &moi).unwrap(), &moi, 10).unwrap();
        assert!(!carnet.compte_propose("Bob", "bob").unwrap());
        assert!(carnet.compte_propose("Bob", "eve").unwrap_err().to_string().contains("« bob », pas « eve »"));
        carnet.ajouter(carte("Bob", 9)).unwrap();
        assert!(carnet.compte_propose("Bob", "eve").is_err());
        // Fait par la personne elle-même, un envoi vers un autre compte change ce qu'on retient.
        carnet.noter_compte("Bob", "bob2").unwrap();
        assert!(!carnet.compte_propose("Bob", "bob2").unwrap());
        let f = carnet.fichier("Bob");
        std::fs::write(&f, std::fs::read_to_string(&f).unwrap().replace("compte: bob2", "compte: ../x")).unwrap();
        assert!(carnet.trouver("Bob").is_err());
    }

    #[test]
    fn nom_au_caractere_invisible_refuse() {
        let d = tempfile::tempdir().unwrap();
        let carnet = Carnet::ouvrir(d.path()).unwrap();
        carnet.ajouter(carte("Bob", 2)).unwrap();
        assert!(carnet.ajouter(carte("Bo\u{ad}b", 3)).unwrap_err().to_string().contains("invisible"));
        assert_eq!(carnet.lister().unwrap().len(), 1);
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
