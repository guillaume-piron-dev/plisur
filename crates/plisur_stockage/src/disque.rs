//! Stockage d'un compte sur disque : dépôts chiffrés au fil de l'eau, lecture des fichiers reçus et des accusés.
//!
//! Les chemins sont toujours construits ici à partir de composants validés ; jamais à partir d'un chemin reçu tel
//! quel. Le processus qui s'en sert est en plus enfermé par Landlock dans le dossier du compte (lot 1.3).

use crate::config::Configuration;
use crate::entete::{EntetePq, verifier_entete_pq};
use crate::manifeste::Contenu;
use crate::place::{Place, QUOTA_PAR_DEFAUT, Suivi};
use plisur_protocole::{CodeStatut, valider_composant};
use plisur_sftp::{Depot, DepotTermine, ErreurStockage, FichierLisible, Lecture, Manifeste, Stockage, Zone};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SUFFIXE_PARTIEL: &str = ".partiel";

/// Ouvre en lecture sans suivre de lien (`O_NOFOLLOW`) et sans attendre sur une FIFO (`O_NONBLOCK`, sans effet sur un
/// fichier ordinaire) : ce qui n'est pas un fichier ordinaire est ensuite refusé d'après le descripteur ouvert.
#[cfg(unix)]
fn ouvrir_sans_lien(chemin: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(chemin)
}

/// Hors Unix (essais seulement : le serveur ne tourne que sous Linux), un lien est refusé avant l'ouverture.
#[cfg(not(unix))]
fn ouvrir_sans_lien(chemin: &Path) -> std::io::Result<File> {
    if std::fs::symlink_metadata(chemin)?.file_type().is_symlink() {
        return Err(std::io::Error::other("lien refusé"));
    }
    File::open(chemin)
}

fn echec(message: &str) -> ErreurStockage {
    ErreurStockage::echec(message)
}

fn ecriture_impossible() -> ErreurStockage {
    echec("écriture impossible sur le serveur")
}

fn lecture_impossible() -> ErreurStockage {
    echec("lecture impossible sur le serveur")
}

fn introuvable() -> ErreurStockage {
    ErreurStockage { code: CodeStatut::NoSuchFile, message: "aucun fichier de ce nom".to_owned() }
}

fn refus(message: &str) -> ErreurStockage {
    ErreurStockage { code: CodeStatut::PermissionDenied, message: message.to_owned() }
}

fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Identifiant aléatoire de 128 bits : seul nom visible sur le disque.
fn identifiant() -> Result<String, ErreurStockage> {
    let mut octets = [0u8; 16];
    getrandom::fill(&mut octets).map_err(|_| echec("générateur aléatoire indisponible"))?;
    Ok(hex(&octets))
}

fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn chemin_avec(base: &Path, suffixe: &str) -> PathBuf {
    let mut s = base.as_os_str().to_owned();
    s.push(suffixe);
    PathBuf::from(s)
}

/// Crée un fichier qui n'existait pas, lisible par le seul propriétaire.
fn creer_exclusif(chemin: &Path) -> Result<File, ErreurStockage> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Lisible par le groupe : la boîte de sortie est au groupe du facteur (2770, setgid, créée par plisur-admin),
        // qui doit lire le chiffré pour le remettre ; aucun autre compte n'entre dans l'espace (0710).
        options.mode(0o640);
    }
    options.open(chemin).map_err(|_| ecriture_impossible())
}

/// Rend durable un renommage (Linux : il faut synchroniser le dossier lui-même).
fn synchroniser_dossier(chemin: &Path) -> Result<(), ErreurStockage> {
    #[cfg(unix)]
    {
        File::open(chemin).and_then(|d| d.sync_all()).map_err(|_| ecriture_impossible())?;
    }
    #[cfg(not(unix))]
    {
        let _ = chemin;
    }
    Ok(())
}

fn chiffreur(cles: &[age::pq::Recipient]) -> Result<age::Encryptor, ErreurStockage> {
    age::Encryptor::with_recipients(cles.iter().map(|c| c as &dyn age::Recipient))
        .map_err(|_| echec("chiffrement impossible"))
}

/// Par où la session est arrivée : le port principal (post-quantique seulement) ou celui de la dérogation D9, qui
/// accepte aussi un échange de clés classique. Chaque dépôt arrivé par la dérogation est marqué, pour le facteur
/// (`<id>.transport`, en clair : il ne lit pas le manifeste) et pour le destinataire (ligne du manifeste chiffré).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Transport {
    /// Port principal : échange de clés post-quantique obligatoire.
    #[default]
    PostQuantique,
    /// Port de la dérogation D9.
    Classique,
}

/// Suffixe de la marque de transport écrite à côté d'un dépôt arrivé par la dérogation D9.
pub const SUFFIXE_TRANSPORT: &str = ".transport";
/// Contenu exact de cette marque.
pub const MARQUE_CLASSIQUE: &str = "classique\n";

/// Le stockage d'un compte.
#[derive(Debug, Clone)]
pub struct StockageDisque {
    compte: String,
    dossier_compte: PathBuf,
    config: Configuration,
    transport: Transport,
    place: Place,
}

impl StockageDisque {
    /// Stockage du compte `compte`, rangé sous `racine_comptes/<compte>/`.
    pub fn new(compte: &str, racine_comptes: &Path, config: Configuration) -> Result<Self, ErreurStockage> {
        let compte = valider_composant(compte).map_err(|_| echec("compte invalide"))?.to_owned();
        let dossier_compte = racine_comptes.join(&compte);
        let place = Place::new(dossier_compte.join("sortie"), QUOTA_PAR_DEFAUT);
        Ok(StockageDisque { compte, dossier_compte, config, transport: Transport::PostQuantique, place })
    }

    /// Plafond, en octets, de ce que le compte peut avoir en attente de remise (EXG-16).
    #[must_use]
    pub fn avec_quota(mut self, quota: u64) -> Self {
        self.place = Place::new(self.dossier_compte.join("sortie"), quota);
        self
    }

    /// Les dépôts de cette session portent la marque de `transport`.
    #[must_use]
    pub fn avec_transport(mut self, transport: Transport) -> Self {
        self.transport = transport;
        self
    }

    fn dossier_lisible(&self, zone: Zone) -> Option<PathBuf> {
        match zone {
            Zone::Recus => Some(self.dossier_compte.join("entree")),
            Zone::Accuses => Some(self.dossier_compte.join("accuses")),
            Zone::Envoyer | Zone::Plisur => None,
        }
    }
}

enum Flux {
    /// Mode A : le clair entre, le chiffré sort.
    Chiffre(age::stream::StreamWriter<BufWriter<File>>),
    /// Mode B : déjà chiffré. `entete` garde le début du fichier tant que l'en-tête n'est pas vérifié.
    DejaChiffre { sortie: BufWriter<File>, entete: Option<Vec<u8>> },
}

/// Un dépôt en cours d'écriture.
pub struct DepotDisque {
    flux: Flux,
    hachage: Sha256,
    taille: u64,
    base: PathBuf,
    dossier: PathBuf,
    cles: Vec<age::pq::Recipient>,
    deposant: String,
    destinataire: String,
    mode: char,
    transport: Transport,
    suivi: Suivi,
    /// Verrou partagé (`flock`) sur le `.age.partiel`, tenu jusqu'à la remise ou l'abandon : le facteur ne balaie
    /// jamais un dépôt qu'une session tient encore (relecture par IA du 23/12, H3). Sous Linux seulement, où
    /// tournent le serveur et le facteur : sous Windows, un verrou partagé (`LockFileEx`) interdirait aussi d'écrire.
    _garde: Option<File>,
}

impl DepotDisque {
    fn partiel(&self) -> PathBuf {
        chemin_avec(&self.base, ".age.partiel")
    }
}

/// Un dépôt complet, en attente de son manifeste.
pub struct DepotTermineDisque {
    base: PathBuf,
    dossier: PathBuf,
    cles: Vec<age::pq::Recipient>,
    deposant: String,
    destinataire: String,
    mode: char,
    taille: u64,
    sha256: String,
    transport: Transport,
    /// Le même verrou que [`DepotDisque`] : un dépôt complet peut attendre sa remise des heures (le client remet au
    /// renommage, au dépôt suivant ou à la fin de session), sans écriture qui rafraîchisse sa date.
    _garde: Option<File>,
}

/// Un fichier ouvert en lecture.
pub struct LectureFichier(File);

impl Stockage for StockageDisque {
    type Depot = DepotDisque;
    type Lecture = LectureFichier;

    fn relation_active(&mut self, _zone: Zone, destinataire: &str) -> Result<bool, ErreurStockage> {
        Ok(self.config.relations(&self.compte)?.contains(destinataire))
    }

    fn ouvrir_depot(&mut self, zone: Zone, destinataire: &str) -> Result<DepotDisque, ErreurStockage> {
        let mode = match zone {
            Zone::Envoyer => 'A',
            Zone::Plisur => 'B',
            Zone::Recus | Zone::Accuses => return Err(refus("lecture seule")),
        };
        let destinataire = valider_composant(destinataire).map_err(|_| echec("destinataire invalide"))?;
        let cles = self.config.destinataires(destinataire)?;
        let dossier = self.dossier_compte.join("sortie").join(destinataire);
        // La boîte est posée par « plisur-admin relation ajouter », avec les droits que le facteur attend. Sans elle, le
        // dépôt est refusé : créée ici, le facteur ne pourrait pas la lire (relecture du 23/12, B2).
        let suivi = self.place.ouvrir()?;
        let base = dossier.join(identifiant()?);
        let partiel = chemin_avec(&base, ".age.partiel");
        let fichier = creer_exclusif(&partiel)?;
        let garde = if cfg!(unix) {
            let Some(g) = fichier.try_clone().ok().filter(|g| g.try_lock_shared().is_ok()) else {
                let _ = std::fs::remove_file(&partiel);
                return Err(ecriture_impossible());
            };
            Some(g)
        } else {
            None
        };
        let sortie = BufWriter::new(fichier);
        let flux = match mode {
            'A' => match chiffreur(&cles).and_then(|c| c.wrap_output(sortie).map_err(|_| ecriture_impossible())) {
                Ok(w) => Flux::Chiffre(w),
                Err(e) => {
                    let _ = std::fs::remove_file(&partiel);
                    return Err(e);
                }
            },
            _ => Flux::DejaChiffre { sortie, entete: Some(Vec::new()) },
        };
        Ok(DepotDisque {
            flux,
            hachage: Sha256::new(),
            taille: 0,
            base,
            dossier,
            cles,
            deposant: self.compte.clone(),
            destinataire: destinataire.to_owned(),
            mode,
            transport: self.transport,
            suivi,
            _garde: garde,
        })
    }

    fn lister(&mut self, zone: Zone) -> Result<Vec<FichierLisible>, ErreurStockage> {
        let Some(dossier) = self.dossier_lisible(zone) else { return Ok(Vec::new()) };
        let entrees = match std::fs::read_dir(&dossier) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(lecture_impossible()),
        };
        let mut fichiers = Vec::new();
        for entree in entrees.flatten() {
            // `DirEntry::metadata` ne suit pas les liens : un lien symbolique n'est jamais listé.
            let Ok(meta) = entree.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
            if nom.ends_with(SUFFIXE_PARTIEL) || valider_composant(&nom).is_err() {
                continue;
            }
            let date = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .and_then(|d| u32::try_from(d.as_secs()).ok())
                .unwrap_or(0);
            fichiers.push(FichierLisible { nom, taille: meta.len(), date });
        }
        fichiers.sort_by(|a, b| a.nom.cmp(&b.nom));
        Ok(fichiers)
    }

    fn ouvrir_lecture(&mut self, zone: Zone, nom: &str) -> Result<(LectureFichier, FichierLisible), ErreurStockage> {
        let dossier = self.dossier_lisible(zone).ok_or_else(introuvable)?;
        let nom = valider_composant(nom).map_err(|_| introuvable())?;
        if nom.ends_with(SUFFIXE_PARTIEL) {
            return Err(introuvable());
        }
        let chemin = dossier.join(nom);
        // Ni lien ni dossier. Personne d'autre que le facteur n'écrit dans ces dossiers, le compte n'a pas de shell, et
        // l'enfermement de plisur-sftp interdit d'y créer un lien (Landlock, relecture par IA du 23/12, M2). En plus,
        // l'ouverture elle-même ne suit aucun lien, et la nature du fichier se lit sur le descripteur ouvert : rien ne
        // peut changer entre le contrôle et la lecture (contre-relecture du 24/12, R1).
        let fichier = ouvrir_sans_lien(&chemin).map_err(|_| introuvable())?;
        let meta = fichier.metadata().map_err(|_| introuvable())?;
        if !meta.is_file() {
            return Err(introuvable());
        }
        let date = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| u32::try_from(d.as_secs()).ok())
            .unwrap_or(0);
        Ok((LectureFichier(fichier), FichierLisible { nom: nom.to_owned(), taille: meta.len(), date }))
    }

    /// Seulement dans la boîte d'entrée, un fichier ordinaire sous son nom définitif (pas un `.partiel` que le facteur
    /// est en train d'écrire, pas un lien). Les accusés se gardent.
    fn supprimer(&mut self, zone: Zone, nom: &str) -> Result<(), ErreurStockage> {
        if zone != Zone::Recus {
            return Err(ErreurStockage {
                code: CodeStatut::PermissionDenied,
                message: "les accusés se gardent".into(),
            });
        }
        let dossier = self.dossier_lisible(zone).ok_or_else(introuvable)?;
        let nom = valider_composant(nom).map_err(|_| introuvable())?;
        if nom.ends_with(SUFFIXE_PARTIEL) {
            return Err(introuvable());
        }
        let chemin = dossier.join(nom);
        let meta = std::fs::symlink_metadata(&chemin).map_err(|_| introuvable())?;
        if !meta.is_file() {
            return Err(introuvable());
        }
        std::fs::remove_file(&chemin).map_err(|_| ErreurStockage::echec("effacement impossible"))?;
        File::open(&dossier).and_then(|d| d.sync_all()).map_err(|_| ErreurStockage::echec("effacement non confirmé"))
    }
}

impl Depot for DepotDisque {
    type Termine = DepotTermineDisque;

    fn ecrire(&mut self, donnees: &[u8]) -> Result<(), ErreurStockage> {
        let n = u64::try_from(donnees.len()).map_err(|_| ecriture_impossible())?;
        self.taille = self.taille.checked_add(n).ok_or_else(ecriture_impossible)?;
        self.suivi.avancer(n)?;
        self.hachage.update(donnees);
        match &mut self.flux {
            Flux::Chiffre(w) => w.write_all(donnees).map_err(|_| ecriture_impossible()),
            Flux::DejaChiffre { sortie, entete } => {
                let Some(tampon) = entete else {
                    return sortie.write_all(donnees).map_err(|_| ecriture_impossible());
                };
                tampon.extend_from_slice(donnees);
                match verifier_entete_pq(tampon) {
                    EntetePq::Incomplet => Ok(()),
                    EntetePq::Refuse(raison) => Err(refus(raison)),
                    EntetePq::Conforme(_) => {
                        sortie.write_all(tampon).map_err(|_| ecriture_impossible())?;
                        *entete = None;
                        Ok(())
                    }
                }
            }
        }
    }

    fn terminer(self) -> Result<DepotTermineDisque, ErreurStockage> {
        let partiel = self.partiel();
        let DepotDisque {
            flux,
            hachage,
            taille,
            base,
            dossier,
            cles,
            deposant,
            destinataire,
            mode,
            transport,
            suivi: _,
            _garde,
        } = self;
        let resultat = (|| -> Result<(), ErreurStockage> {
            let tampon = match flux {
                Flux::Chiffre(w) => w.finish().map_err(|_| ecriture_impossible())?,
                Flux::DejaChiffre { sortie, entete: None } => sortie,
                Flux::DejaChiffre { entete: Some(_), .. } => {
                    return Err(refus("fichier incomplet : ce n'est pas un fichier age valide"));
                }
            };
            let fichier = tampon.into_inner().map_err(|_| ecriture_impossible())?;
            fichier.sync_all().map_err(|_| ecriture_impossible())
        })();
        if let Err(e) = resultat {
            let _ = std::fs::remove_file(&partiel);
            return Err(e);
        }
        let sha256 = hex(hachage.finalize().as_slice());
        Ok(DepotTermineDisque { base, dossier, cles, deposant, destinataire, mode, taille, sha256, transport, _garde })
    }

    fn abandonner(self) {
        let partiel = self.partiel();
        drop(self.flux);
        let _ = std::fs::remove_file(partiel);
    }
}

impl DepotTermineDisque {
    fn ecrire_manifeste(&self, manifeste: &Manifeste) -> Result<(), ErreurStockage> {
        let texte = Contenu {
            mode: self.mode,
            nom: &manifeste.nom,
            taille: self.taille,
            sha256: &self.sha256,
            deposant: &self.deposant,
            destinataire: &self.destinataire,
            depose_le: maintenant(),
            modifie_le: manifeste.date_modification,
            classique: self.transport == Transport::Classique,
        }
        .texte();
        let partiel = chemin_avec(&self.base, ".manifeste.age.partiel");
        let fichier = creer_exclusif(&partiel)?;
        let resultat = (|| -> Result<(), ErreurStockage> {
            let mut w =
                chiffreur(&self.cles)?.wrap_output(BufWriter::new(fichier)).map_err(|_| ecriture_impossible())?;
            w.write_all(texte.as_bytes()).map_err(|_| ecriture_impossible())?;
            let f = w.finish().map_err(|_| ecriture_impossible())?.into_inner().map_err(|_| ecriture_impossible())?;
            f.sync_all().map_err(|_| ecriture_impossible())?;
            std::fs::rename(&partiel, chemin_avec(&self.base, ".manifeste.age")).map_err(|_| ecriture_impossible())
        })();
        if resultat.is_err() {
            let _ = std::fs::remove_file(&partiel);
        }
        resultat
    }
}

impl DepotTermineDisque {
    fn ecrire_marque(&self) -> Result<(), ErreurStockage> {
        if self.transport != Transport::Classique {
            return Ok(());
        }
        let mut f = creer_exclusif(&chemin_avec(&self.base, SUFFIXE_TRANSPORT))?;
        f.write_all(MARQUE_CLASSIQUE.as_bytes()).map_err(|_| ecriture_impossible())?;
        f.sync_all().map_err(|_| ecriture_impossible())
    }
}

impl DepotTermine for DepotTermineDisque {
    fn remettre(self, manifeste: &Manifeste) -> Result<(), ErreurStockage> {
        if manifeste.taille != self.taille {
            self.abandonner();
            return Err(echec("taille incohérente : dépôt abandonné"));
        }
        let partiel = chemin_avec(&self.base, ".age.partiel");
        // Le manifeste d'abord, puis la marque de transport s'il y a lieu, puis le nom définitif du contenu : c'est ce
        // renommage que guette le facteur. Sans marque écrite, pas de dépôt (jamais un dépôt classique non marqué).
        let resultat = self
            .ecrire_manifeste(manifeste)
            .and_then(|()| self.ecrire_marque())
            .and_then(|()| {
                std::fs::rename(&partiel, chemin_avec(&self.base, ".age")).map_err(|_| ecriture_impossible())
            })
            .and_then(|()| synchroniser_dossier(&self.dossier));
        if resultat.is_err() {
            let _ = std::fs::remove_file(&partiel);
            let _ = std::fs::remove_file(chemin_avec(&self.base, ".manifeste.age"));
            let _ = std::fs::remove_file(chemin_avec(&self.base, SUFFIXE_TRANSPORT));
        }
        resultat
    }

    fn abandonner(self) {
        let _ = std::fs::remove_file(chemin_avec(&self.base, ".age.partiel"));
    }
}

impl Lecture for LectureFichier {
    fn lire(&mut self, decalage: u64, longueur: u32) -> Result<Vec<u8>, ErreurStockage> {
        self.0.seek(SeekFrom::Start(decalage)).map_err(|_| lecture_impossible())?;
        let mut donnees = Vec::new();
        Read::by_ref(&mut self.0)
            .take(u64::from(longueur))
            .read_to_end(&mut donnees)
            .map_err(|_| lecture_impossible())?;
        Ok(donnees)
    }
}
