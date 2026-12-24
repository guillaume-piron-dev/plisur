//! Envoi en mode B (doc 04), par morceaux reprenables (#28), avec un manifeste signé (doc 05 § 3 et § 4).
//!
//! Le fichier est lu par morceaux de 8 Mio. Chaque morceau devient un fichier age chiffré pour le destinataire,
//! déposé à part : une coupure ne renvoie que le morceau en cours. Le clair d'un morceau commence par son en-tête :
//!
//! ```text
//! plisur-morceau v1
//! envoi: <32 hex>
//! numero: <de 1 à total>
//! total: <nombre de morceaux>
//! taille: <octets de données>
//!
//! <données>
//! ```
//!
//! Le **manifeste**, déposé en dernier (signal que l'envoi est complet), est lui aussi chiffré pour le destinataire :
//!
//! ```text
//! plisur-envoi v1
//! envoi: <32 hex>
//! de: <empreinte de l'expéditeur, 64 hex>
//! pour: <empreinte du destinataire, 64 hex>
//! nom: <nom d'origine>
//! taille: <octets>
//! sha256: <SHA-256 du clair entier>
//! taille_morceau: <octets>
//! morceaux: <nombre>
//! morceau: <SHA-256 du clair du morceau 1>          (une ligne par morceau, dans l'ordre)
//! cree_le: <secondes depuis 1970>
//! signature-ed25519: <base64url>
//! signature-mldsa65: <base64url>
//! ```
//!
//! Les deux signatures portent sur « `plisur-envoi-v1\0` » suivi de toutes les lignes au-dessus. `pour` empêche de
//! faire passer pour sien un envoi signé destiné à quelqu'un d'autre. L'expéditeur n'envoie qu'à un contact
//! vérifié, et s'arrête si sa clé change en cours d'envoi. L'état local (`envois/<envoi>.txt`) garde l'empreinte de
//! chaque morceau déposé : à la reprise, le fichier est relu et comparé ; s'il a changé, l'envoi s'arrête.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest as _, Sha256};

use crate::carnet::Carnet;
use crate::debit::{Debit, Sens};
use crate::identite::Identite;
use crate::nom::nom_de_fichier_valide;
use crate::{Erreur, dossier};

/// Taille d'un morceau.
pub const TAILLE_MORCEAU: u64 = 8 * 1024 * 1024;
/// Nombre de morceaux au plus (800 Gio à 8 Mio le morceau).
pub const MORCEAUX_MAX: u64 = 100_000;
/// Première ligne du clair d'un morceau.
pub const ENTETE_MORCEAU: &str = "plisur-morceau v1";
/// Première ligne du manifeste.
pub const ENTETE_MANIFESTE: &str = "plisur-envoi v1";
/// Séparation de domaine de la signature du manifeste.
pub const DOMAINE_MANIFESTE: &[u8] = b"plisur-envoi-v1\0";
/// Dossier des envois en cours, dans le dossier du client.
pub const DOSSIER: &str = "envois";
const ENTETE_ETAT: &str = "plisur-envoi-etat v1";

/// Où déposer les fichiers chiffrés : le serveur Plisur par SFTP ([`crate::ssh::DepotServeur`]), ou un dossier.
pub trait Depot {
    /// Dépose `contenu` sous `nom` ; ne rend la main qu'une fois le dépôt complet.
    fn deposer(&mut self, nom: &str, contenu: &[u8]) -> Result<(), Erreur>;
}

/// Dépôt dans un dossier (clé USB, partage, essais).
#[derive(Debug)]
pub struct DepotDossier {
    dossier: PathBuf,
}

impl DepotDossier {
    /// Dépôt dans `dossier` (créé s'il manque).
    pub fn new(dossier: &Path) -> Result<Self, Erreur> {
        dossier::preparer(dossier)?;
        Ok(DepotDossier { dossier: dossier.to_path_buf() })
    }
}

impl Depot for DepotDossier {
    fn deposer(&mut self, nom: &str, contenu: &[u8]) -> Result<(), Erreur> {
        if !nom_de_fichier_valide(nom) {
            return Err(Erreur::new("nom de dépôt invalide"));
        }
        dossier::ecrire_prive(&self.dossier.join(nom), contenu, false)
    }
}

/// Chiffre `clair` pour `pour` (age, destinataire post-quantique).
pub fn chiffrer(pour: &age::pq::Recipient, clair: &[u8]) -> Result<Vec<u8>, Erreur> {
    chiffrer_pour(std::slice::from_ref(pour), clair)
}

/// Chiffre `clair` pour plusieurs destinataires post-quantiques (la clé de réception et celle du kit).
pub fn chiffrer_pour(pour: &[age::pq::Recipient], clair: &[u8]) -> Result<Vec<u8>, Erreur> {
    let e = age::Encryptor::with_recipients(pour.iter().map(|r| r as &dyn age::Recipient))
        .map_err(|_| Erreur::new("chiffrement impossible"))?;
    let mut sortie = Vec::with_capacity(clair.len().saturating_add(4096));
    let mut w = e.wrap_output(&mut sortie).map_err(|_| Erreur::new("chiffrement impossible"))?;
    w.write_all(clair).map_err(|_| Erreur::new("chiffrement impossible"))?;
    w.finish().map_err(|_| Erreur::new("chiffrement impossible"))?;
    Ok(sortie)
}

/// Octets en hexadécimal minuscule (empreintes des cartes, des morceaux, des fichiers).
pub fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

fn nombre_de_morceaux(taille: u64, taille_morceau: u64) -> Result<u64, Erreur> {
    let n = taille.div_ceil(taille_morceau.max(1)).max(1);
    if n > MORCEAUX_MAX {
        return Err(Erreur::new("fichier trop gros pour un seul envoi"));
    }
    Ok(n)
}

/// Le texte signé d'un manifeste (sans les lignes de signature).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifeste {
    /// Identifiant de l'envoi.
    pub envoi: String,
    /// Empreinte de l'expéditeur.
    pub de: String,
    /// Empreinte du destinataire.
    pub pour: String,
    /// Nom d'origine.
    pub nom: String,
    /// Taille du clair.
    pub taille: u64,
    /// SHA-256 du clair entier.
    pub sha256: String,
    /// Taille d'un morceau.
    pub taille_morceau: u64,
    /// SHA-256 du clair de chaque morceau, dans l'ordre.
    pub morceaux: Vec<String>,
    /// Heure de l'envoi.
    pub cree_le: u64,
}

impl Manifeste {
    /// Les lignes signées.
    pub fn corps(&self) -> String {
        let mut t = format!(
            "{ENTETE_MANIFESTE}\nenvoi: {}\nde: {}\npour: {}\nnom: {}\ntaille: {}\nsha256: {}\ntaille_morceau: {}\nmorceaux: {}\n",
            self.envoi,
            self.de,
            self.pour,
            self.nom,
            self.taille,
            self.sha256,
            self.taille_morceau,
            self.morceaux.len()
        );
        for m in &self.morceaux {
            t.push_str(&format!("morceau: {m}\n"));
        }
        t.push_str(&format!("cree_le: {}\n", self.cree_le));
        t
    }

    /// Le manifeste signé par l'identité de l'expéditeur.
    pub fn signer(&self, identite: &Identite) -> Result<String, Erreur> {
        let corps = self.corps();
        let mut message = DOMAINE_MANIFESTE.to_vec();
        message.extend_from_slice(corps.as_bytes());
        let s = identite.signer(&message)?;
        Ok(format!(
            "{corps}signature-ed25519: {}\nsignature-mldsa65: {}\n",
            URL_SAFE_NO_PAD.encode(s.ed25519),
            URL_SAFE_NO_PAD.encode(&s.mldsa)
        ))
    }
}

/// L'état local d'un envoi, pour le reprendre après une coupure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Etat {
    envoi: String,
    pour: String,
    pour_empreinte: String,
    source: PathBuf,
    nom: String,
    taille: u64,
    taille_morceau: u64,
    cree_le: u64,
    envoyes: Vec<String>,
    termine: bool,
}

impl Etat {
    pub(crate) fn texte(&self) -> Result<String, Erreur> {
        let source = self.source.to_str().ok_or_else(|| Erreur::new("chemin du fichier illisible"))?;
        let mut t = format!(
            "{ENTETE_ETAT}\nenvoi: {}\npour: {}\npour_empreinte: {}\nsource: {source}\nnom: {}\ntaille: {}\n\
             taille_morceau: {}\ncree_le: {}\n",
            self.envoi, self.pour, self.pour_empreinte, self.nom, self.taille, self.taille_morceau, self.cree_le
        );
        for (i, h) in self.envoyes.iter().enumerate() {
            t.push_str(&format!("envoye: {} {h}\n", i.saturating_add(1)));
        }
        if self.termine {
            t.push_str("termine: oui\n");
        }
        Ok(t)
    }

    pub(crate) fn depuis_texte(texte: &str) -> Result<Etat, Erreur> {
        let illisible = || Erreur::new("état d'envoi illisible");
        let corps = texte.strip_suffix('\n').ok_or_else(illisible)?;
        let mut lignes = corps.split('\n');
        if lignes.next() != Some(ENTETE_ETAT) {
            return Err(illisible());
        }
        let mut champ = |cle: &str| {
            lignes.next().and_then(|l| l.strip_prefix(cle)).and_then(|l| l.strip_prefix(": ")).ok_or_else(illisible)
        };
        let nombre = |v: &str| v.parse::<u64>().map_err(|_| illisible());
        let mut e = Etat {
            envoi: champ("envoi")?.to_owned(),
            pour: champ("pour")?.to_owned(),
            pour_empreinte: champ("pour_empreinte")?.to_owned(),
            source: PathBuf::from(champ("source")?),
            nom: champ("nom")?.to_owned(),
            taille: nombre(champ("taille")?)?,
            taille_morceau: nombre(champ("taille_morceau")?)?,
            cree_le: nombre(champ("cree_le")?)?,
            envoyes: Vec::new(),
            termine: false,
        };
        for l in lignes {
            if e.termine {
                return Err(illisible());
            }
            if l == "termine: oui" {
                e.termine = true;
                continue;
            }
            let (n, h) = l.strip_prefix("envoye: ").and_then(|r| r.split_once(' ')).ok_or_else(illisible)?;
            if nombre(n)? != u64::try_from(e.envoyes.len()).unwrap_or(u64::MAX).saturating_add(1)
                || h.len() != 64
                || !h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            {
                return Err(illisible());
            }
            e.envoyes.push(h.to_owned());
        }
        if e.texte()? != texte {
            return Err(illisible());
        }
        Ok(e)
    }
}

/// Ce qu'a fait [`Envoi::poursuivre`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bilan {
    /// Morceaux déposés cette fois.
    pub deposes: u64,
    /// L'avis « connexion lente » (#53), si la liaison l'a été pendant cet envoi.
    pub avis: Option<String>,
    /// Morceaux déjà déposés avant (reprise).
    pub deja: u64,
    /// Nombre total de morceaux.
    pub total: u64,
    /// Le manifeste a été déposé : l'envoi est complet.
    pub termine: bool,
}

/// Où en est un envoi, après chaque morceau déposé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avancement {
    /// Numéro du morceau qui vient d'être déposé (à partir de 1).
    pub morceau: u64,
    /// Nombre total de morceaux.
    pub total: u64,
    /// Octets du fichier partis jusqu'ici (morceaux déjà déposés lors d'une reprise compris).
    pub octets_faits: u64,
    /// Taille du fichier.
    pub octets_total: u64,
    /// Débit mesuré pendant cet envoi, en octets par seconde.
    pub debit: Option<u64>,
    /// L'avis à montrer si la liaison est lente.
    pub avis: Option<String>,
}

/// Un envoi tel que l'écran Envoyés le montre, d'après son état sur le poste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resume {
    /// Identifiant de l'envoi.
    pub id: String,
    /// Contact destinataire.
    pub pour: String,
    /// Nom du fichier envoyé.
    pub nom: String,
    /// Taille du fichier, en octets.
    pub taille: u64,
    /// Début de l'envoi (secondes depuis 1970, UTC).
    pub cree_le: u64,
    /// Morceaux déjà déposés.
    pub deposes: u64,
    /// Morceaux en tout.
    pub morceaux: u64,
    /// Manifeste signé déposé : l'envoi est complet sur le serveur.
    pub termine: bool,
}

/// Un envoi, nouveau ou repris.
#[derive(Debug)]
pub struct Envoi {
    fichier_etat: PathBuf,
    etat: Etat,
}

fn dossier_envois(dossier_client: &Path) -> PathBuf {
    dossier_client.join(DOSSIER)
}

/// Un identifiant d'envoi aléatoire (128 bits).
fn identifiant() -> Result<String, Erreur> {
    let g = plisur_signature::graine()?;
    Ok(hex(g.get(..16).unwrap_or_default()))
}

impl Envoi {
    /// Commence l'envoi de `source` à `contact` (vérifié), par morceaux de [`TAILLE_MORCEAU`].
    pub fn nouveau(
        dossier_client: &Path,
        carnet: &Carnet,
        contact: &str,
        source: &Path,
        maintenant: u64,
    ) -> Result<Envoi, Erreur> {
        Envoi::nouveau_par(dossier_client, carnet, contact, source, maintenant, TAILLE_MORCEAU)
    }

    /// Comme [`Envoi::nouveau`], avec une taille de morceau choisie (essais).
    pub fn nouveau_par(
        dossier_client: &Path,
        carnet: &Carnet,
        contact: &str,
        source: &Path,
        maintenant: u64,
        taille_morceau: u64,
    ) -> Result<Envoi, Erreur> {
        let carte = carnet.pour_envoyer(contact)?.map_err(|r| Erreur::new(r.to_string()))?;
        let m = std::fs::metadata(source).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
        if !m.is_file() {
            return Err(Erreur::new(format!("{} : un fichier est attendu", source.display())));
        }
        let nom = source.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        if !nom_de_fichier_valide(&nom) {
            return Err(Erreur::new(format!(
                "nom de fichier refusé (« {nom} ») : il doit être valable sous Windows, Linux et macOS"
            )));
        }
        let source = std::fs::canonicalize(source).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
        if source.to_str().is_none_or(|s| s.contains('\n')) {
            return Err(Erreur::new("chemin du fichier illisible"));
        }
        nombre_de_morceaux(m.len(), taille_morceau)?;
        let etat = Etat {
            envoi: identifiant()?,
            pour: contact.to_owned(),
            pour_empreinte: hex(&carte.empreinte()),
            source,
            nom,
            taille: m.len(),
            taille_morceau: taille_morceau.max(1),
            cree_le: maintenant,
            envoyes: Vec::new(),
            termine: false,
        };
        let d = dossier_envois(dossier_client);
        dossier::preparer(dossier_client)?;
        dossier::preparer(&d)?;
        let envoi = Envoi { fichier_etat: d.join(format!("{}.txt", etat.envoi)), etat };
        envoi.garder()?;
        Ok(envoi)
    }

    /// Reprend l'envoi `id`.
    pub fn reprendre(dossier_client: &Path, id: &str) -> Result<Envoi, Erreur> {
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Erreur::new("identifiant d'envoi invalide"));
        }
        let f = dossier_envois(dossier_client).join(format!("{id}.txt"));
        let etat = Etat::depuis_texte(&dossier::lire(&f)?)?;
        if etat.envoi != id {
            return Err(Erreur::new("état d'envoi illisible"));
        }
        Ok(Envoi { fichier_etat: f, etat })
    }

    /// Les envois pas encore terminés : (identifiant, contact, nom du fichier).
    pub fn en_cours(dossier_client: &Path) -> Result<Vec<(String, String, String)>, Erreur> {
        let d = dossier_envois(dossier_client);
        let Ok(entrees) = std::fs::read_dir(&d) else { return Ok(Vec::new()) };
        let mut v = Vec::new();
        for e in entrees.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "txt") {
                let etat = Etat::depuis_texte(&dossier::lire(&p)?)?;
                if !etat.termine {
                    v.push((etat.envoi, etat.pour, etat.nom));
                }
            }
        }
        v.sort();
        Ok(v)
    }

    /// Tous les envois connus de ce poste, terminés ou non : (identifiant, destinataire, nom du fichier).
    pub fn tous(dossier_client: &Path) -> Result<Vec<(String, String, String)>, Erreur> {
        let d = dossier_envois(dossier_client);
        let Ok(entrees) = std::fs::read_dir(&d) else { return Ok(Vec::new()) };
        let mut v = Vec::new();
        for e in entrees.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "txt") {
                let etat = Etat::depuis_texte(&dossier::lire(&p)?)?;
                v.push((etat.envoi, etat.pour, etat.nom));
            }
        }
        v.sort();
        Ok(v)
    }

    /// Tous les envois connus de ce poste, du plus récent au plus ancien, et le nombre d'états illisibles : sautés,
    /// jamais devinés (un état abîmé ne cache pas les autres).
    pub fn resumes(dossier_client: &Path) -> (Vec<Resume>, usize) {
        let d = dossier_envois(dossier_client);
        let Ok(entrees) = std::fs::read_dir(&d) else { return (Vec::new(), 0) };
        let (mut v, mut illisibles) = (Vec::new(), 0usize);
        for e in entrees.flatten() {
            let p = e.path();
            if !p.extension().is_some_and(|x| x == "txt") {
                continue;
            }
            let lu = dossier::lire(&p).and_then(|t| Etat::depuis_texte(&t)).and_then(|etat| {
                let morceaux = nombre_de_morceaux(etat.taille, etat.taille_morceau)?;
                Ok(Resume {
                    deposes: u64::try_from(etat.envoyes.len()).unwrap_or(u64::MAX),
                    morceaux,
                    id: etat.envoi,
                    pour: etat.pour,
                    nom: etat.nom,
                    taille: etat.taille,
                    cree_le: etat.cree_le,
                    termine: etat.termine,
                })
            });
            match lu {
                Ok(r) => v.push(r),
                Err(_) => illisibles = illisibles.saturating_add(1),
            }
        }
        v.sort_by(|a, b| b.cree_le.cmp(&a.cree_le).then_with(|| a.id.cmp(&b.id)));
        (v, illisibles)
    }

    /// Identifiant de l'envoi.
    pub fn id(&self) -> &str {
        &self.etat.envoi
    }

    fn garder(&self) -> Result<(), Erreur> {
        dossier::ecrire_prive(&self.fichier_etat, self.etat.texte()?.as_bytes(), false)
    }
}
impl Envoi {
    /// Nom de dépôt du morceau `numero`.
    pub fn nom_morceau(&self, numero: u64) -> String {
        format!("{}.{numero:06}.morceau", self.etat.envoi)
    }

    /// Nom de dépôt du manifeste.
    pub fn nom_manifeste(&self) -> String {
        format!("{}.manifeste", self.etat.envoi)
    }

    /// Dépose les morceaux qui manquent, puis le manifeste signé. Après une coupure, rappeler cette fonction (sur
    /// [`Envoi::reprendre`]) ne redépose que ce qui manque.
    pub fn poursuivre(&mut self, identite: &Identite, carnet: &Carnet, depot: &mut dyn Depot) -> Result<Bilan, Erreur> {
        self.poursuivre_suivi(identite, carnet, depot, &mut |_| {})
    }

    /// Comme [`Envoi::poursuivre`], en disant où en est l'envoi après chaque morceau déposé : `suivi` reçoit
    /// l'avancement, le débit mesuré et, si la liaison est lente, l'avis à montrer (#53).
    pub fn poursuivre_suivi(
        &mut self,
        identite: &Identite,
        carnet: &Carnet,
        depot: &mut dyn Depot,
        suivi: &mut dyn FnMut(&Avancement),
    ) -> Result<Bilan, Erreur> {
        let total = nombre_de_morceaux(self.etat.taille, self.etat.taille_morceau)?;
        let deja = u64::try_from(self.etat.envoyes.len()).unwrap_or(u64::MAX);
        if self.etat.termine {
            return Ok(Bilan { deposes: 0, avis: None, deja, total, termine: true });
        }
        // Le destinataire doit être encore vérifié, avec la même clé qu'au début.
        let carte = carnet.pour_envoyer(&self.etat.pour)?.map_err(|r| Erreur::new(r.to_string()))?;
        if hex(&carte.empreinte()) != self.etat.pour_empreinte {
            return Err(Erreur::new(
                "la clé du destinataire a changé depuis le début de cet envoi : envoi arrêté ; vérifiez-le de nouveau, \
                 puis recommencez l'envoi",
            ));
        }
        let destinataires = carte.destinataires()?;
        let change = || {
            Erreur::new(
                "le fichier a changé depuis le début de cet envoi : envoi arrêté ; recommencez-le avec la version actuelle",
            )
        };
        let source = &self.etat.source;
        let mut f = std::fs::File::open(source).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
        if f.metadata().map(|m| m.len()).ok() != Some(self.etat.taille) {
            return Err(change());
        }
        let mut total_h = Sha256::new();
        let mut morceaux = Vec::new();
        let mut deposes = 0u64;
        let mut tampon = Vec::new();
        let mut debit = Debit::default();
        let mut avis = None;
        for numero in 1..=total {
            tampon.clear();
            let attendu = self.etat.taille_morceau.min(
                self.etat.taille.saturating_sub(numero.saturating_sub(1).saturating_mul(self.etat.taille_morceau)),
            );
            (&mut f)
                .take(attendu)
                .read_to_end(&mut tampon)
                .map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
            if u64::try_from(tampon.len()).ok() != Some(attendu) {
                return Err(change());
            }
            total_h.update(&tampon);
            let h = hex(&Sha256::digest(&tampon));
            let indice = usize::try_from(numero.saturating_sub(1)).unwrap_or(usize::MAX);
            if let Some(connu) = self.etat.envoyes.get(indice) {
                if *connu != h {
                    return Err(change());
                }
            } else {
                let mut clair = format!(
                    "{ENTETE_MORCEAU}\nenvoi: {}\nnumero: {numero}\ntotal: {total}\ntaille: {attendu}\n\n",
                    self.etat.envoi
                )
                .into_bytes();
                clair.extend_from_slice(&tampon);
                let chiffre = chiffrer_pour(&destinataires, &clair)?;
                // Seul le dépôt est chronométré : le chiffrement sur le poste ne dit rien de la liaison.
                let debut = Instant::now();
                depot.deposer(&self.nom_morceau(numero), &chiffre)?;
                debit.ajouter(u64::try_from(chiffre.len()).unwrap_or(u64::MAX), debut.elapsed());
                self.etat.envoyes.push(h.clone());
                self.garder()?;
                deposes = deposes.saturating_add(1);
                let faits = numero.saturating_mul(self.etat.taille_morceau).min(self.etat.taille);
                avis = debit.avis(self.etat.taille.saturating_sub(faits), Sens::Envoi);
                suivi(&Avancement {
                    morceau: numero,
                    total,
                    octets_faits: faits,
                    octets_total: self.etat.taille,
                    debit: debit.octets_par_s(),
                    avis: avis.clone(),
                });
            }
            morceaux.push(h);
        }
        let mut reste = [0u8; 1];
        if f.read(&mut reste).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))? != 0 {
            return Err(change());
        }
        let manifeste = Manifeste {
            envoi: self.etat.envoi.clone(),
            de: hex(&identite.carte()?.empreinte()),
            pour: self.etat.pour_empreinte.clone(),
            nom: self.etat.nom.clone(),
            taille: self.etat.taille,
            sha256: hex(&total_h.finalize()),
            taille_morceau: self.etat.taille_morceau,
            morceaux,
            cree_le: self.etat.cree_le,
        };
        let texte = manifeste.signer(identite)?;
        depot.deposer(&self.nom_manifeste(), &chiffrer_pour(&destinataires, texte.as_bytes())?)?;
        self.etat.termine = true;
        self.garder()?;
        Ok(Bilan { deposes, avis, deja, total, termine: true })
    }
}
