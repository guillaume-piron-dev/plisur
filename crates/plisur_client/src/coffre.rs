//! Le coffre : des fichiers chiffrés pour soi, gardés dans un dossier de ce poste, **sans serveur ni contact**.
//!
//! Aucun format ni aucune cryptographie de plus : un élément du coffre est un envoi ordinaire ([`crate::envoi`]) que
//! l'on se fait à soi-même, chiffré pour sa clé de réception et pour celle de son kit de récupération, et signé.
//!
//! ```text
//! <coffre>/ma_carte.txt                                  la carte de son titulaire (rien de secret)
//! <coffre>/chiffre/<élément>/<envoi>.000001.morceau      le contenu, par morceaux
//! <coffre>/chiffre/<élément>/<envoi>.manifeste           nom, taille, empreintes, signés, déposé en dernier
//! ```
//!
//! Le dossier peut donc être copié ailleurs (disque externe, autre poste) : sans l'identité ni le kit, il ne montre que
//! le nombre d'éléments, leur taille et leurs dates. **Ranger** écrit l'élément à part, le relit entier depuis le
//! disque, le compare à l'original, puis seulement lui donne sa place ; l'original n'est jamais touché. **Ouvrir**
//! écrit une copie en clair, dans le dossier du client ; [`Coffre::effacer_copies`] retire celles qui n'ont pas changé.
//! Rien de tout cela n'entre dans l'historique des envois ni des reçus.

use std::collections::BTreeMap;
use std::io::{Read as _, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::carte::Carte;
use crate::envoi::{
    DOMAINE_MANIFESTE, ENTETE_MORCEAU, Manifeste, TAILLE_MORCEAU, chiffrer_pour, hex, identifiant, nombre_de_morceaux,
};
use crate::identite::Identite;
use crate::kit::Kit;
use crate::nom::{nom_d_arrivee, nom_de_fichier_valide};
use crate::{Erreur, dossier, ouverture};

/// Où est le coffre de ce poste, s'il n'est pas à sa place ordinaire (fichier du dossier du client).
pub const FICHIER: &str = "coffre.txt";
/// Les éléments, dans le dossier du coffre.
pub const ELEMENTS: &str = "chiffre";
/// La carte du titulaire, dans le dossier du coffre.
pub const CARTE: &str = "ma_carte.txt";
/// Les copies ouvertes, en clair, dans le dossier du client.
pub const OUVERTS: &str = "coffre_ouverts";
const ENTETE: &str = "plisur-coffre v1";
/// Un élément en cours d'écriture : caché, jamais lu.
const EN_COURS: &str = ".en_cours";

/// Un fichier du coffre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// Le nom de son dossier : ce qui le désigne.
    pub id: String,
    /// Nom d'origine.
    pub nom: String,
    /// Taille du fichier, en octets.
    pub taille: u64,
    /// Quand il a été rangé (secondes depuis 1970, UTC).
    pub range_le: u64,
    /// SHA-256 du contenu.
    pub sha256: String,
}

/// Ce que le coffre contient.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contenu {
    /// Les fichiers, du plus récent au plus ancien.
    pub elements: Vec<Element>,
    /// Éléments que cette identité n'ouvre pas : abîmés, incomplets, ou rangés par une autre identité.
    pub illisibles: usize,
}

/// Le coffre : un dossier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coffre {
    racine: PathBuf,
}

/// Ce qui ouvre un élément : une clé de déchiffrement, et la carte à qui il doit appartenir.
struct Titulaire<'a> {
    cle: &'a dyn age::Identity,
    carte: Carte,
}

/// Octets écrits, comptés et résumés au passage.
struct Resume<'a> {
    sortie: Option<&'a mut dyn Write>,
}

impl Write for Resume<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        match &mut self.sortie {
            Some(s) => s.write(b),
            None => Ok(b.len()),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.sortie.as_mut().map_or(Ok(()), |s| s.flush())
    }
}

fn erreur(chemin: &Path, e: &std::io::Error) -> Erreur {
    Erreur::new(format!("{} : {e}", chemin.display()))
}

/// Un nom d'élément sûr : celui d'un dossier du coffre, sans séparateur ni point au début.
fn id_valide(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Coffre {
    /// Le coffre qui est dans `racine` (rien n'est créé).
    pub fn new(racine: &Path) -> Coffre {
        Coffre { racine: racine.to_path_buf() }
    }

    /// Le coffre de ce poste : celui qu'on a choisi, sinon `defaut`.
    pub fn du_poste(dossier_client: &Path, defaut: &Path) -> Coffre {
        let choisi = dossier::lire(&dossier_client.join(FICHIER)).ok().and_then(|t| {
            let chemin = t.strip_prefix(ENTETE)?.strip_prefix("\ndossier: ")?.strip_suffix('\n')?;
            (!chemin.contains('\n')).then(|| PathBuf::from(chemin)).filter(|c| c.is_absolute())
        });
        Coffre::new(choisi.as_deref().unwrap_or(defaut))
    }

    /// Prend `racine` (un dossier existant, vide ou déjà coffre) comme coffre de ce poste. L'ancien reste où il est.
    pub fn choisir(dossier_client: &Path, racine: &Path) -> Result<Coffre, Erreur> {
        if !racine.is_absolute() || !racine.is_dir() {
            return Err(Erreur::new(format!("{} : un dossier existant est attendu", racine.display())));
        }
        let texte = racine.to_str().filter(|t| !t.contains('\n'));
        let texte = texte.ok_or_else(|| Erreur::new("chemin du dossier illisible"))?;
        dossier::ecrire_prive(
            &dossier_client.join(FICHIER),
            format!("{ENTETE}\ndossier: {texte}\n").as_bytes(),
            false,
        )?;
        Ok(Coffre::new(racine))
    }

    /// Le dossier du coffre.
    pub fn racine(&self) -> &Path {
        &self.racine
    }

    fn elements(&self) -> PathBuf {
        self.racine.join(ELEMENTS)
    }

    fn place(&self, id: &str) -> Result<PathBuf, Erreur> {
        let d = self.elements().join(id);
        // Un vrai dossier, jamais un lien : retirer un élément n'efface rien ailleurs.
        if !id_valide(id) || !std::fs::symlink_metadata(&d).is_ok_and(|m| m.is_dir()) {
            return Err(Erreur::new("cet élément n'est plus dans le coffre"));
        }
        Ok(d)
    }

    /// Range une copie chiffrée de `source`, relue depuis le disque et comparée avant d'être annoncée. `suivi` reçoit
    /// les octets chiffrés et la taille. L'original n'est ni modifié ni effacé.
    pub fn ranger(
        &self,
        identite: &Identite,
        source: &Path,
        maintenant: u64,
        suivi: &mut dyn FnMut(u64, u64),
    ) -> Result<Element, Erreur> {
        let m = std::fs::metadata(source).map_err(|e| erreur(source, &e))?;
        let nom = source.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        if m.is_dir() {
            return Err(Erreur::new(format!(
                "« {nom} » est un dossier : compressez-le d'abord en ZIP, puis rangez le ZIP"
            )));
        }
        if !m.is_file() {
            return Err(Erreur::new(format!("{} : un fichier est attendu", source.display())));
        }
        if !nom_de_fichier_valide(&nom) {
            return Err(Erreur::new(format!(
                "nom de fichier refusé (« {nom} ») : il doit être valable sous Windows, Linux et macOS"
            )));
        }
        let elements = self.elements();
        dossier::preparer(&self.racine)?;
        dossier::preparer(&elements)?;
        let carte = identite.carte()?;
        self.garder_la_carte(&carte)?;
        let envoi = identifiant()?;
        let en_cours = elements.join(format!(".{envoi}{EN_COURS}"));
        dossier::preparer(&en_cours)?;
        let fait = (|| {
            let m = ecrire(identite, &carte, source, (nom, m.len(), maintenant), &envoi, &en_cours, suivi)?;
            // « Rangé » veut dire « se rouvre à l'identique » : relu du disque, morceau par morceau, contre l'original.
            let titulaire = Titulaire { cle: identite.age(), carte };
            let relu = lire_element(&titulaire, &en_cours)?;
            if relu.0 != m {
                return Err(Erreur::new("le contrôle a échoué : rien n'est rangé"));
            }
            relire(&titulaire, &relu, &mut Resume { sortie: None })?;
            let place = elements.join(&envoi);
            mettre_en_place(&en_cours, &place)?;
            Ok(element(envoi.clone(), m))
        })();
        if fait.is_err() {
            let _ = std::fs::remove_dir_all(&en_cours);
        }
        fait
    }

    /// Écrit la carte du titulaire à côté des éléments, si elle n'y est pas : elle dit à qui ils sont, sans l'identité.
    fn garder_la_carte(&self, carte: &Carte) -> Result<(), Erreur> {
        let f = self.racine.join(CARTE);
        if std::fs::symlink_metadata(&f).is_ok() {
            return Ok(());
        }
        dossier::ecrire_prive(&f, carte.texte().as_bytes(), true)
    }

    /// Les dossiers des éléments, par nom.
    fn dossiers(&self) -> Result<Vec<(String, PathBuf)>, Erreur> {
        let d = self.elements();
        let entrees = match std::fs::read_dir(&d) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(erreur(&d, &e)),
        };
        let mut v: Vec<_> = entrees
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| Some((e.file_name().into_string().ok().filter(|n| id_valide(n))?, e.path())))
            .collect();
        v.sort();
        Ok(v)
    }

    /// Ce que le coffre contient, d'après les manifestes signés : le contenu des fichiers n'est pas lu.
    pub fn lister(&self, identite: &Identite) -> Result<Contenu, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let mut c = Contenu::default();
        for (id, d) in self.dossiers()? {
            match lire_element(&titulaire, &d) {
                Ok((m, _)) => c.elements.push(element(id, m)),
                Err(_) => c.illisibles = c.illisibles.saturating_add(1),
            }
        }
        c.elements.sort_by(|a, b| b.range_le.cmp(&a.range_le).then_with(|| a.nom.cmp(&b.nom)));
        Ok(c)
    }

    /// Ouvre l'élément `id` : une copie vérifiée, **en clair**, dans le dossier du client. Déjà ouverte et inchangée,
    /// la même copie est rendue ; modifiée, elle est gardée et une autre s'écrit à côté.
    pub fn ouvrir(&self, identite: &Identite, dossier_client: &Path, id: &str) -> Result<PathBuf, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let lu = lire_element(&titulaire, &self.place(id)?)?;
        let copies = dossier_client.join(OUVERTS);
        dossier::preparer(&copies)?;
        let vers = copies.join(&lu.0.envoi);
        dossier::preparer(&vers)?;
        for f in fichiers(&vers) {
            if ouverture::est_le_fichier(&f, (lu.0.taille, &lu.0.sha256)) {
                return Ok(f);
            }
        }
        ecrire_clair(&titulaire, &lu, &vers)
    }

    /// Écrit une copie vérifiée, en clair, de l'élément `id` dans le dossier existant `vers`, sans rien écraser.
    pub fn sortir(&self, identite: &Identite, id: &str, vers: &Path) -> Result<PathBuf, Erreur> {
        if !vers.is_dir() {
            return Err(Erreur::new(format!("{} : un dossier existant est attendu", vers.display())));
        }
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        ecrire_clair(&titulaire, &lire_element(&titulaire, &self.place(id)?)?, vers)
    }

    /// Retire l'élément `id` du coffre, pour de bon. Le fichier d'origine et les copies ouvertes ne bougent pas.
    pub fn retirer(&self, id: &str) -> Result<(), Erreur> {
        let d = self.place(id)?;
        std::fs::remove_dir_all(&d).map_err(|e| erreur(&d, &e))
    }

    /// Combien de copies ouvertes, en clair, sont encore sur ce poste.
    pub fn copies_en_clair(dossier_client: &Path) -> usize {
        dossiers_ouverts(dossier_client).iter().map(|d| fichiers(d).len()).sum()
    }

    /// Efface les copies ouvertes restées identiques à ce que garde le coffre. Une copie modifiée, ou dont l'élément
    /// n'est plus au coffre, n'est jamais effacée. Rend le nombre d'effacées et le chemin de celles qui restent.
    pub fn effacer_copies(&self, identite: &Identite, dossier_client: &Path) -> Result<(usize, Vec<PathBuf>), Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let gardes: BTreeMap<String, (u64, String)> = self
            .dossiers()?
            .iter()
            .filter_map(|(_, d)| lire_element(&titulaire, d).ok())
            .map(|(m, _)| (m.envoi, (m.taille, m.sha256)))
            .collect();
        let (mut effacees, mut restent) = (0usize, Vec::new());
        for d in dossiers_ouverts(dossier_client) {
            let connu = d.file_name().and_then(|n| n.to_str()).and_then(|n| gardes.get(n));
            for f in fichiers(&d) {
                let pareille = connu.is_some_and(|(t, h)| ouverture::est_le_fichier(&f, (*t, h)));
                if pareille && std::fs::remove_file(&f).is_ok() {
                    effacees = effacees.saturating_add(1);
                } else {
                    restent.push(f);
                }
            }
            // Ne part que s'il est vide.
            let _ = std::fs::remove_dir(&d);
        }
        Ok((effacees, restent))
    }

    /// Reprend le coffre `ancien`, rangé par une identité perdue, avec son kit de récupération : chaque élément est
    /// rouvert, vérifié contre la carte gardée dans l'ancien coffre (dont le kit porte l'empreinte), puis rangé ici pour
    /// l'identité de ce poste. Ce qui y est déjà n'est pas rangé deux fois. L'ancien coffre n'est pas modifié. Rend le
    /// nombre de repris, et ce qui ne s'ouvre pas.
    pub fn reprendre(
        &self,
        identite: &Identite,
        ancien: &Path,
        kit: &Kit,
        suivi: &mut dyn FnMut(u64, u64),
    ) -> Result<(usize, usize), Erreur> {
        let carte = Carte::depuis_texte(&dossier::lire(&ancien.join(CARTE))?)?;
        if hex(&carte.empreinte()) != kit.carte() {
            return Err(Erreur::new("ce kit n'est pas celui du coffre : rien n'est repris"));
        }
        let titulaire = Titulaire { cle: kit.age(), carte };
        let deja: Vec<(String, String)> =
            self.lister(identite)?.elements.into_iter().map(|e| (e.nom, e.sha256)).collect();
        let elements = self.elements();
        dossier::preparer(&self.racine)?;
        dossier::preparer(&elements)?;
        let (mut repris, mut refuses) = (0usize, 0usize);
        for (_, d) in Coffre::new(ancien).dossiers()? {
            let Ok(lu) = lire_element(&titulaire, &d) else {
                refuses = refuses.saturating_add(1);
                continue;
            };
            if deja.iter().any(|(n, h)| *n == lu.0.nom && *h == lu.0.sha256) {
                continue;
            }
            // En clair le temps de le chiffrer de nouveau, dans un dossier à nous seuls, effacé ensuite.
            let passage = elements.join(format!(".{}.reprise", identifiant()?));
            dossier::preparer(&passage)?;
            let r = ecrire_clair(&titulaire, &lu, &passage)
                .and_then(|clair| self.ranger(identite, &clair, lu.0.cree_le, suivi));
            let _ = std::fs::remove_dir_all(&passage);
            r?;
            repris = repris.saturating_add(1);
        }
        Ok((repris, refuses))
    }
}

/// Donne sa place à un élément fini. Sous Windows, un antivirus qui lit les fichiers tout juste écrits fait refuser le
/// renommage un court instant : on insiste deux secondes.
fn mettre_en_place(en_cours: &Path, place: &Path) -> Result<(), Erreur> {
    let mut essais = 0u8;
    loop {
        match std::fs::rename(en_cours, place) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && essais < 20 => {
                essais = essais.saturating_add(1);
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(erreur(place, &e)),
        }
    }
}

fn element(id: String, m: Manifeste) -> Element {
    Element { id, nom: m.nom, taille: m.taille, range_le: m.cree_le, sha256: m.sha256 }
}

/// Les dossiers des copies ouvertes (un par élément ouvert).
fn dossiers_ouverts(dossier_client: &Path) -> Vec<PathBuf> {
    let Ok(e) = std::fs::read_dir(dossier_client.join(OUVERTS)) else { return Vec::new() };
    e.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// Les fichiers ordinaires d'un dossier, sauf les écritures en cours de Plisur.
fn fichiers(d: &Path) -> Vec<PathBuf> {
    let Ok(e) = std::fs::read_dir(d) else { return Vec::new() };
    let mut v: Vec<PathBuf> = e
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| !e.file_name().to_str().is_some_and(ouverture::est_provisoire))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// Chiffre `source` dans `vers`, par morceaux, puis le manifeste signé.
fn ecrire(
    identite: &Identite,
    carte: &Carte,
    source: &Path,
    (nom, taille, maintenant): (String, u64, u64),
    envoi: &str,
    vers: &Path,
    suivi: &mut dyn FnMut(u64, u64),
) -> Result<Manifeste, Erreur> {
    let destinataires = carte.destinataires()?;
    let total = nombre_de_morceaux(taille, TAILLE_MORCEAU)?;
    let change = || Erreur::new("le fichier a changé pendant qu'on le rangeait : recommencez quand il ne bouge plus");
    let mut f = std::fs::File::open(source).map_err(|e| erreur(source, &e))?;
    let (mut h, mut morceaux, mut faits) = (Sha256::new(), Vec::new(), 0u64);
    let mut tampon = Vec::new();
    for numero in 1..=total {
        tampon.clear();
        let attendu = TAILLE_MORCEAU.min(taille.saturating_sub(faits));
        (&mut f).take(attendu).read_to_end(&mut tampon).map_err(|e| erreur(source, &e))?;
        if u64::try_from(tampon.len()).ok() != Some(attendu) {
            return Err(change());
        }
        h.update(&tampon);
        morceaux.push(hex(&Sha256::digest(&tampon)));
        let mut clair =
            format!("{ENTETE_MORCEAU}\nenvoi: {envoi}\nnumero: {numero}\ntotal: {total}\ntaille: {attendu}\n\n")
                .into_bytes();
        clair.extend_from_slice(&tampon);
        let chemin = vers.join(format!("{envoi}.{numero:06}.morceau"));
        dossier::ecrire_prive(&chemin, &chiffrer_pour(&destinataires, &clair)?, true)?;
        faits = faits.saturating_add(attendu);
        suivi(faits, taille);
    }
    if f.read(&mut [0u8; 1]).map_err(|e| erreur(source, &e))? != 0 {
        return Err(change());
    }
    let moi = hex(&carte.empreinte());
    let m = Manifeste {
        envoi: envoi.to_owned(),
        de: moi.clone(),
        pour: moi,
        nom,
        taille,
        sha256: hex(&h.finalize()),
        taille_morceau: TAILLE_MORCEAU,
        morceaux,
        cree_le: maintenant,
    };
    let texte = m.signer(identite)?;
    let chemin = vers.join(format!("{envoi}.manifeste"));
    dossier::ecrire_prive(&chemin, &chiffrer_pour(&destinataires, texte.as_bytes())?, true)?;
    Ok(m)
}

/// Un élément lu : son manifeste vérifié, et ses morceaux dans l'ordre.
type Lu = (Manifeste, BTreeMap<u64, PathBuf>);

/// Lit et vérifie le manifeste d'un élément : signé par son titulaire, pour lui-même, au nom sûr, et complet.
fn lire_element(titulaire: &Titulaire<'_>, d: &Path) -> Result<Lu, Erreur> {
    let fichiers = fichiers(d);
    let mut manifestes = fichiers.iter().filter(|p| p.extension().is_some_and(|e| e == "manifeste"));
    let (Some(chemin), None) = (manifestes.next(), manifestes.next()) else {
        return Err(Erreur::new("élément incomplet"));
    };
    let texte = ouverture::lire_manifeste_recu(&[titulaire.cle], chemin)?;
    let (m, signature) = ouverture::lire_manifeste(&texte)?;
    let moi = hex(&titulaire.carte.empreinte());
    if m.de != moi || m.pour != moi {
        return Err(Erreur::new("rangé par une autre identité"));
    }
    let mut message = DOMAINE_MANIFESTE.to_vec();
    message.extend_from_slice(m.corps().as_bytes());
    titulaire.carte.signature.verifier(&message, &signature).map_err(|_| Erreur::new("signature fausse"))?;
    if !nom_de_fichier_valide(&m.nom) {
        return Err(Erreur::new("nom de fichier dangereux : refusé"));
    }
    let n = u64::try_from(m.morceaux.len()).unwrap_or(u64::MAX);
    let morceaux: BTreeMap<u64, PathBuf> =
        (1..=n).map(|i| (i, d.join(format!("{}.{i:06}.morceau", m.envoi)))).filter(|(_, p)| p.is_file()).collect();
    if u64::try_from(morceaux.len()).ok() != Some(n) {
        return Err(Erreur::new("élément incomplet : il lui manque des morceaux"));
    }
    Ok((m, morceaux))
}

/// Déchiffre et vérifie tout le contenu d'un élément vers `sortie`.
fn relire(titulaire: &Titulaire<'_>, (m, morceaux): &Lu, sortie: &mut Resume<'_>) -> Result<(), Erreur> {
    ouverture::assembler_vers(&[titulaire.cle], m, morceaux, sortie, &"copie en clair")
}

/// Écrit le contenu d'un élément dans `vers`, sous son nom ou un nom libre, entier ou pas du tout.
fn ecrire_clair(titulaire: &Titulaire<'_>, lu: &Lu, vers: &Path) -> Result<PathBuf, Erreur> {
    let provisoire = vers.join(ouverture::nom_provisoire(&lu.0.envoi));
    let _ = std::fs::remove_file(&provisoire);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let fait = (|| {
        let mut f = options.open(&provisoire).map_err(|e| erreur(&provisoire, &e))?;
        relire(titulaire, lu, &mut Resume { sortie: Some(&mut f) })?;
        f.sync_all().map_err(|e| erreur(&provisoire, &e))?;
        drop(f);
        // Le coffre ne sait plus si le fichier venait d'Internet : la prudence de Windows et de macOS est gardée.
        ouverture::marquer_venu_d_internet(&provisoire);
        let neutralise = nom_d_arrivee(&lu.0.nom);
        ouverture::placer_libre(&provisoire, vers, neutralise.as_deref().unwrap_or(&lu.0.nom), &mut |_| Ok(()))
    })();
    if fait.is_err() {
        let _ = std::fs::remove_file(&provisoire);
    }
    fait
}
