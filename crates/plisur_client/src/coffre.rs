//! Le coffre : des fichiers chiffrés pour soi, gardés dans un dossier de ce poste, **sans serveur ni contact**.
//!
//! Aucun format ni aucune cryptographie de plus : un élément du coffre est un envoi ordinaire ([`crate::envoi`]) que
//! l'on se fait à soi-même, chiffré pour sa clé de réception et pour celle de son kit de récupération, et signé.
//!
//! ```text
//! <coffre>/ma_carte.txt                                  la carte de son titulaire (rien de secret)
//! <coffre>/chiffre/<élément>/<envoi>.000001.morceau      le contenu, par morceaux
//! <coffre>/chiffre/<élément>/<envoi>.manifeste           nom, taille, empreintes, signés, déposé en dernier
//! <coffre>/rangement/<envoi>/                            les dossiers et les noms donnés : un envoi à soi, lui aussi
//! ```
//!
//! Le dossier peut donc être copié ailleurs (disque externe, autre poste) : sans l'identité ni le kit, il ne montre que
//! le nombre d'éléments, leur taille et leurs dates. **Ranger** écrit l'élément à part, le relit entier depuis le
//! disque, le compare à l'original, puis seulement lui donne sa place ; l'original n'est jamais touché. **Ouvrir**
//! écrit une copie en clair, dans le dossier du client ; [`Coffre::effacer_copies`] retire celles qui n'ont pas changé.
//! Rien de tout cela n'entre dans l'historique des envois ni des reçus.
//!
//! Les **dossiers** du coffre n'existent que dans le rangement ([`Rangement`]), chiffré et signé comme le reste : sur le
//! disque, rien ne dit leur nom ni ce qui est ensemble. Rangement perdu ou abîmé, aucun fichier ne l'est : tous se
//! montrent à la racine du coffre, sous leur nom d'origine.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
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
/// Le rangement (dossiers et noms donnés), dans le dossier du coffre.
pub const RANGEMENT: &str = "rangement";
/// La carte du titulaire, dans le dossier du coffre.
pub const CARTE: &str = "ma_carte.txt";
/// Les copies ouvertes, en clair, dans le dossier du client.
pub const OUVERTS: &str = "coffre_ouverts";
const ENTETE: &str = "plisur-coffre v1";
const ENTETE_RANGEMENT: &str = "plisur-rangement v1";
/// Dossiers l'un dans l'autre, au plus.
const PROFONDEUR_MAX: usize = 32;
/// Taille du rangement et d'un aperçu, au plus, en octets : ils se lisent en mémoire.
const RANGEMENT_MAX: u64 = 64 << 20;
/// Taille d'un texte montré en aperçu, au plus, en octets.
pub const APERCU_MAX: u64 = 1 << 20;
/// Ce que le système pose de lui-même dans un dossier : pas importé avec lui.
const DU_SYSTEME: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];
/// Un élément en cours d'écriture : caché, jamais lu.
const EN_COURS: &str = ".en_cours";

/// Un fichier du coffre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// Le nom de son dossier : ce qui le désigne.
    pub id: String,
    /// Son nom : celui d'origine, ou celui qu'on lui a donné depuis.
    pub nom: String,
    /// Son dossier dans le coffre (`Factures/2026`), vide à la racine.
    pub dossier: String,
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
    /// Tous les dossiers du coffre, par chemin (`Factures`, `Factures/2026`).
    pub dossiers: Vec<String>,
    /// Éléments que cette identité n'ouvre pas : abîmés, incomplets, ou rangés par une autre identité.
    pub illisibles: usize,
}

/// Ce que vise une action : un fichier (son [`Element::id`]) ou un dossier du coffre (son chemin).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cible {
    /// Un fichier.
    Fichier(String),
    /// Un dossier, avec tout ce qu'il contient.
    Dossier(String),
}

/// Ce qu'a fait un import.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Les fichiers rangés.
    pub ranges: Vec<Element>,
    /// Les dossiers créés.
    pub dossiers: usize,
    /// Fichiers laissés : le même est déjà là, identique.
    pub deja: usize,
    /// Ce qui n'est pas entré, et pourquoi.
    pub refus: Vec<String>,
}

/// Où est chaque fichier du coffre, et sous quel nom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Rangement {
    dossiers: BTreeSet<String>,
    /// Par élément : son dossier et son nom. Un fichier absent d'ici est à la racine, sous son nom d'origine.
    places: BTreeMap<String, (String, String)>,
    ecrit_le: u64,
    /// Les versions lues sur le disque, à retirer quand la suivante est en place.
    lus: Vec<PathBuf>,
}

/// Le chemin de `nom` dans `dossier`.
fn chemin(dossier: &str, nom: &str) -> String {
    if dossier.is_empty() { nom.to_owned() } else { format!("{dossier}/{nom}") }
}

/// Le dossier et le nom d'un chemin du coffre.
fn separer(c: &str) -> (&str, &str) {
    c.rsplit_once('/').unwrap_or(("", c))
}

/// `c` est-il `dossier` ou dedans ?
fn est_dans(c: &str, dossier: &str) -> bool {
    c == dossier || c.strip_prefix(dossier).is_some_and(|reste| reste.starts_with('/'))
}

/// `c`, une fois le dossier `de` devenu `vers`.
fn suivre(c: &str, de: &str, vers: &str) -> Option<String> {
    est_dans(c, de).then(|| format!("{vers}{}", c.strip_prefix(de).unwrap_or_default()))
}

fn chemin_valide(c: &str) -> bool {
    !c.is_empty() && c.split('/').count() <= PROFONDEUR_MAX && c.split('/').all(nom_de_fichier_valide)
}

/// `nom`, ou « nom (2) » si un autre le porte déjà (sans tenir compte des majuscules, comme Windows et macOS).
fn nom_libre(nom: &str, pris: &BTreeSet<String>) -> String {
    if !pris.contains(&nom.to_lowercase()) {
        return nom.to_owned();
    }
    let (base, fin) = match nom.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b, format!(".{e}")),
        _ => (nom, String::new()),
    };
    (2u32..).map(|i| format!("{base} ({i}){fin}")).find(|n| !pris.contains(&n.to_lowercase())).unwrap_or_default()
}

impl Rangement {
    fn depuis_texte(t: &str) -> Option<Rangement> {
        let mut r = Rangement::default();
        for l in t.strip_prefix(ENTETE_RANGEMENT)?.strip_prefix('\n')?.lines() {
            if let Some(d) = l.strip_prefix("dossier: ") {
                r.dossiers.insert(chemin_valide(d).then(|| d.to_owned())?);
            } else {
                let (id, c) = l.strip_prefix("fichier: ")?.split_once(' ')?;
                if !id_valide(id) || !chemin_valide(c) {
                    return None;
                }
                let (d, n) = separer(c);
                r.places.insert(id.to_owned(), (d.to_owned(), n.to_owned()));
            }
        }
        r.completer();
        Some(r)
    }

    fn texte(&self) -> String {
        let mut t = format!("{ENTETE_RANGEMENT}\n");
        for d in &self.dossiers {
            t.push_str(&format!("dossier: {d}\n"));
        }
        for (id, (d, n)) in &self.places {
            t.push_str(&format!("fichier: {id} {}\n", chemin(d, n)));
        }
        t
    }

    /// Un dossier cité existe, et ceux qui le contiennent aussi.
    fn completer(&mut self) {
        let mut tous = std::mem::take(&mut self.dossiers);
        tous.extend(self.places.values().map(|(d, _)| d.clone()));
        for d in tous {
            let mut c = d.as_str();
            while !c.is_empty() {
                self.dossiers.insert(c.to_owned());
                c = separer(c).0;
            }
        }
    }

    /// Un dossier du coffre, ou la racine (vide).
    fn existe(&self, dossier: &str) -> Result<(), Erreur> {
        if dossier.is_empty() || self.dossiers.contains(dossier) {
            return Ok(());
        }
        Err(Erreur::new(format!("le dossier « {dossier} » n'est plus dans le coffre")))
    }

    /// Un dossier `c` créé, avec ses parents ; vrai s'il n'existait pas. Un dossier de même nom, majuscules mises à
    /// part, est le même.
    fn creer(&mut self, c: &str) -> (String, bool) {
        let (parent, nom) = separer(c);
        let parent = if parent.is_empty() { String::new() } else { self.creer(parent).0 };
        let voulu = chemin(&parent, nom);
        let bas = voulu.to_lowercase();
        if let Some(deja) = self.dossiers.iter().find(|d| d.to_lowercase() == bas) {
            return (deja.clone(), false);
        }
        self.dossiers.insert(voulu.clone());
        (voulu, true)
    }
}

/// Un nom donné par l'utilisateur, à un fichier ou à un dossier.
fn nom_donne(nom: &str) -> Result<String, Erreur> {
    let nom = nom.trim();
    if nom_de_fichier_valide(nom) {
        return Ok(nom.to_owned());
    }
    Err(Erreur::new(format!(
        "« {nom} » ne peut pas servir de nom : évitez / \\ : * ? \" < > | et le point final (Windows les refuse)"
    )))
}

/// Un fichier à importer : sa source, son dossier dans le coffre, sa taille.
struct AImporter {
    source: PathBuf,
    dossier: String,
    taille: u64,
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
            return Err(Erreur::new(format!("« {nom} » est un dossier : il s'importe avec tout ce qu'il contient")));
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
            let mut f = std::fs::File::open(source).map_err(|e| erreur(source, &e))?;
            let m = ecrire(identite, &carte, (&mut f, source), (nom, m.len(), maintenant), &envoi, &en_cours, suivi)?;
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
        self.sous_dossiers(ELEMENTS)
    }

    fn sous_dossiers(&self, ou: &str) -> Result<Vec<(String, PathBuf)>, Erreur> {
        let d = self.racine.join(ou);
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

    /// Le rangement du coffre : le plus récent de ceux qui se lisent, vide s'il n'y en a pas.
    fn rangement(&self, titulaire: &Titulaire<'_>) -> Rangement {
        let mut lus = Vec::new();
        let mut dernier = Rangement::default();
        for (_, d) in self.sous_dossiers(RANGEMENT).unwrap_or_default() {
            // Un antivirus ou une synchronisation tient parfois un fichier un instant : passer outre ferait écrire un
            // rangement neuf sans les dossiers de celui-ci.
            let lu = lire_element(titulaire, &d).or_else(|_| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                lire_element(titulaire, &d)
            });
            let Ok(lu) = lu else { continue };
            let Some(mut r) = en_memoire(titulaire, &lu, RANGEMENT_MAX)
                .ok()
                .and_then(|o| String::from_utf8(o).ok())
                .and_then(|t| Rangement::depuis_texte(&t))
            else {
                continue;
            };
            lus.push(d);
            r.ecrit_le = lu.0.cree_le;
            if r.ecrit_le >= dernier.ecrit_le {
                dernier = r;
            }
        }
        dernier.lus = lus;
        dernier
    }

    /// Écrit le rangement `r` à côté du précédent, le relit, puis retire le précédent : une coupure laisse l'un ou
    /// l'autre, jamais rien.
    fn garder_le_rangement(&self, identite: &Identite, r: &Rangement, maintenant: u64) -> Result<(), Erreur> {
        let ici = self.racine.join(RANGEMENT);
        dossier::preparer(&self.racine)?;
        dossier::preparer(&ici)?;
        let carte = identite.carte()?;
        self.garder_la_carte(&carte)?;
        let envoi = identifiant()?;
        let en_cours = ici.join(format!(".{envoi}{EN_COURS}"));
        dossier::preparer(&en_cours)?;
        let texte = r.texte();
        let taille = u64::try_from(texte.len()).map_err(|_| Erreur::new("rangement trop grand"))?;
        if taille > RANGEMENT_MAX {
            let _ = std::fs::remove_dir_all(&en_cours);
            return Err(Erreur::new("trop de fichiers et de dossiers pour un seul coffre"));
        }
        let quand = maintenant.max(r.ecrit_le.saturating_add(1));
        let fait = (|| {
            let quoi = ("rangement.txt".to_owned(), taille, quand);
            let source = (&mut texte.as_bytes() as &mut dyn Read, ici.as_path());
            ecrire(identite, &carte, source, quoi, &envoi, &en_cours, &mut |_, _| {})?;
            let titulaire = Titulaire { cle: identite.age(), carte };
            if en_memoire(&titulaire, &lire_element(&titulaire, &en_cours)?, RANGEMENT_MAX)? != texte.as_bytes() {
                return Err(Erreur::new("le contrôle a échoué : le rangement du coffre n'a pas changé"));
            }
            mettre_en_place(&en_cours, &ici.join(&envoi))
        })();
        if fait.is_err() {
            let _ = std::fs::remove_dir_all(&en_cours);
            return fait;
        }
        for d in &r.lus {
            // Restée là (antivirus), l'ancienne version est plus vieille : elle ne sera pas choisie.
            let _ = std::fs::remove_dir_all(d);
        }
        Ok(())
    }

    /// Les noms pris dans `dossier`, en minuscules : fichiers et dossiers.
    fn noms_pris(c: &Contenu, r: &Rangement, dossier: &str) -> BTreeSet<String> {
        let fichiers = c.elements.iter().filter(|e| e.dossier == dossier).map(|e| e.nom.to_lowercase());
        let dossiers = r.dossiers.iter().map(|d| separer(d)).filter(|(p, _)| *p == dossier);
        fichiers.chain(dossiers.map(|(_, n)| n.to_lowercase())).collect()
    }

    /// Range des fichiers et des dossiers entiers dans le dossier `vers` du coffre (vide : la racine). Un refus
    /// n'empêche pas les autres. Un dossier de même nom est complété ; un fichier de même nom entre sous « nom (2) »,
    /// ou pas du tout s'il est identique. Les originaux ne bougent pas.
    pub fn importer(
        &self,
        identite: &Identite,
        sources: &[PathBuf],
        vers: &str,
        maintenant: u64,
        suivi: &mut dyn FnMut(u64, u64),
    ) -> Result<Bilan, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let mut r = self.rangement(&titulaire);
        r.existe(vers)?;
        let mut contenu = self.lister(identite)?;
        let (mut b, mut plan) = (Bilan::default(), Vec::new());
        for s in sources {
            self.prevoir(s, vers, &mut r, &mut plan, &mut b);
        }
        let total = plan.iter().fold(0u64, |t, p| t.saturating_add(p.taille));
        let mut faits = 0u64;
        for p in plan {
            let nom = p.source.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
            let la: Vec<&Element> = contenu.elements.iter().filter(|e| e.dossier == p.dossier).collect();
            let pareil = |e: &&Element| {
                e.nom.to_lowercase() == nom.to_lowercase()
                    && ouverture::est_le_fichier(&p.source, (e.taille, &e.sha256))
            };
            if la.iter().any(pareil) {
                b.deja = b.deja.saturating_add(1);
            } else {
                match self.ranger(identite, &p.source, maintenant, &mut |f, _| suivi(faits.saturating_add(f), total)) {
                    Ok(mut e) => {
                        e.nom = nom_libre(&e.nom, &Self::noms_pris(&contenu, &r, &p.dossier));
                        e.dossier.clone_from(&p.dossier);
                        r.places.insert(e.id.clone(), (e.dossier.clone(), e.nom.clone()));
                        contenu.elements.push(e.clone());
                        b.ranges.push(e);
                    }
                    Err(e) => b.refus.push(format!("{nom} : {e}")),
                }
            }
            faits = faits.saturating_add(p.taille);
            suivi(faits, total);
        }
        if !b.ranges.is_empty() || b.dossiers > 0 {
            self.garder_le_rangement(identite, &r, maintenant)?;
        }
        Ok(b)
    }

    /// Ajoute `source` à ce qui est à importer dans `vers` ; un dossier, avec tout ce qu'il contient. Un lien n'est pas
    /// suivi : il pourrait mener n'importe où, ou en rond.
    fn prevoir(&self, source: &Path, vers: &str, r: &mut Rangement, plan: &mut Vec<AImporter>, b: &mut Bilan) {
        let nom = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut refuser = |pourquoi: &str| b.refus.push(format!("{nom} : {pourquoi}"));
        let m = match std::fs::symlink_metadata(source) {
            Ok(m) => m,
            Err(e) => return refuser(&e.to_string()),
        };
        if m.is_file() {
            return plan.push(AImporter { source: source.to_path_buf(), dossier: vers.to_owned(), taille: m.len() });
        }
        if !m.is_dir() {
            return refuser("un raccourci ou un lien n'entre pas au coffre ; prenez le fichier lui-même");
        }
        let vrai = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let (ici, coffre) = (vrai(source), vrai(&self.racine));
        if ici.starts_with(&coffre) || coffre.starts_with(&ici) {
            return refuser("ce dossier contient le coffre lui-même");
        }
        let voulu = chemin(vers, &nom);
        if !chemin_valide(&voulu) {
            return refuser("nom de dossier refusé, ou trop de dossiers l'un dans l'autre");
        }
        let enfants = match std::fs::read_dir(source) {
            Ok(e) => e,
            Err(e) => return refuser(&e.to_string()),
        };
        let (dedans, neuf) = r.creer(&voulu);
        b.dossiers = b.dossiers.saturating_add(usize::from(neuf));
        let mut enfants: Vec<PathBuf> = enfants.flatten().map(|e| e.path()).collect();
        enfants.sort();
        for e in enfants {
            let bas = e.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !DU_SYSTEME.contains(&bas.as_str()) {
                self.prevoir(&e, &dedans, r, plan, b);
            }
        }
    }

    /// Ouvre le rangement et la liste, laisse `faire` les changer, puis garde le rangement.
    fn ranger_autrement<T>(
        &self,
        identite: &Identite,
        maintenant: u64,
        faire: impl FnOnce(&Contenu, &mut Rangement) -> Result<T, Erreur>,
    ) -> Result<T, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let mut r = self.rangement(&titulaire);
        let avant = r.clone();
        let rendu = faire(&self.lister(identite)?, &mut r)?;
        if r != avant {
            self.garder_le_rangement(identite, &r, maintenant)?;
        }
        Ok(rendu)
    }

    /// Crée le dossier `nom` dans `parent` ; rend son chemin.
    pub fn creer_dossier(
        &self,
        identite: &Identite,
        parent: &str,
        nom: &str,
        maintenant: u64,
    ) -> Result<String, Erreur> {
        let nom = nom_donne(nom)?;
        self.ranger_autrement(identite, maintenant, |c, r| {
            r.existe(parent)?;
            if Self::noms_pris(c, r, parent).contains(&nom.to_lowercase()) {
                return Err(Erreur::new(format!("« {nom} » existe déjà ici")));
            }
            let voulu = chemin(parent, &nom);
            if !chemin_valide(&voulu) {
                return Err(Erreur::new("trop de dossiers l'un dans l'autre"));
            }
            r.dossiers.insert(voulu.clone());
            Ok(voulu)
        })
    }

    /// Donne le nom `nom` à `cible`, qui reste où elle est.
    pub fn renommer(&self, identite: &Identite, cible: &Cible, nom: &str, maintenant: u64) -> Result<(), Erreur> {
        let nom = nom_donne(nom)?;
        self.ranger_autrement(identite, maintenant, |c, r| {
            let (dossier, ancien) = match cible {
                Cible::Fichier(id) => trouver(c, id).map(|e| (e.dossier.clone(), e.nom.clone()))?,
                Cible::Dossier(d) => {
                    r.existe(d)?;
                    let (p, n) = separer(d);
                    (p.to_owned(), n.to_owned())
                }
            };
            let mut pris = Self::noms_pris(c, r, &dossier);
            pris.remove(&ancien.to_lowercase());
            if pris.contains(&nom.to_lowercase()) {
                return Err(Erreur::new(format!("« {nom} » existe déjà ici")));
            }
            match cible {
                Cible::Fichier(id) => {
                    r.places.insert(id.clone(), (dossier, nom));
                }
                Cible::Dossier(d) => porter(r, d, &chemin(&dossier, &nom)),
            }
            Ok(())
        })
    }

    /// Déplace `cibles` dans le dossier `vers` du coffre (vide : la racine) ; rend combien ont bougé. Un nom déjà pris
    /// là-bas devient « nom (2) ».
    pub fn deplacer(
        &self,
        identite: &Identite,
        cibles: &[Cible],
        vers: &str,
        maintenant: u64,
    ) -> Result<usize, Erreur> {
        self.ranger_autrement(identite, maintenant, |c, r| {
            r.existe(vers)?;
            let mut pris = Self::noms_pris(c, r, vers);
            let mut bouges = 0usize;
            for cible in cibles {
                let (de, ancien) = match cible {
                    Cible::Fichier(id) => trouver(c, id).map(|e| (e.dossier.clone(), e.nom.clone()))?,
                    Cible::Dossier(d) => {
                        r.existe(d)?;
                        if est_dans(vers, d) {
                            return Err(Erreur::new(format!("« {} » ne peut pas aller dans lui-même", separer(d).1)));
                        }
                        let (p, n) = separer(d);
                        (p.to_owned(), n.to_owned())
                    }
                };
                if de == vers {
                    continue;
                }
                let nom = nom_libre(&ancien, &pris);
                pris.insert(nom.to_lowercase());
                match cible {
                    Cible::Fichier(id) => {
                        r.places.insert(id.clone(), (vers.to_owned(), nom));
                    }
                    Cible::Dossier(d) => porter(r, d, &chemin(vers, &nom)),
                }
                bouges = bouges.saturating_add(1);
            }
            if !r.dossiers.iter().all(|d| chemin_valide(d)) {
                return Err(Erreur::new("trop de dossiers l'un dans l'autre"));
            }
            Ok(bouges)
        })
    }

    /// Les fichiers que visent `cibles`, contenu des dossiers compris, chacun une fois.
    fn vises<'a>(c: &'a Contenu, cibles: &[Cible]) -> Vec<&'a Element> {
        let vise = |e: &Element| {
            cibles.iter().any(|cible| match cible {
                Cible::Fichier(id) => *id == e.id,
                Cible::Dossier(d) => est_dans(&e.dossier, d),
            })
        };
        c.elements.iter().filter(|e| vise(e)).collect()
    }

    /// Retire `cibles` du coffre, pour de bon, avec tout ce que contiennent les dossiers ; rend le nombre de fichiers
    /// effacés. Les originaux et les copies ouvertes ne bougent pas.
    pub fn retirer_tous(&self, identite: &Identite, cibles: &[Cible], maintenant: u64) -> Result<usize, Erreur> {
        self.ranger_autrement(identite, maintenant, |c, r| {
            let vises = Self::vises(c, cibles);
            for e in &vises {
                self.retirer(&e.id)?;
                r.places.remove(&e.id);
            }
            for cible in cibles {
                if let Cible::Dossier(d) = cible {
                    r.dossiers.retain(|x| !est_dans(x, d));
                }
            }
            Ok(vises.len())
        })
    }

    /// Écrit une copie vérifiée, en clair, de `cibles` dans le dossier existant `vers`, avec leurs sous-dossiers et sans
    /// rien écraser ; rend les fichiers et dossiers écrits dans `vers`.
    pub fn sortir_tous(&self, identite: &Identite, cibles: &[Cible], vers: &Path) -> Result<Vec<PathBuf>, Erreur> {
        if !vers.is_dir() {
            return Err(Erreur::new(format!("{} : un dossier existant est attendu", vers.display())));
        }
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let c = self.lister(identite)?;
        let mut faits = Vec::new();
        for cible in cibles {
            match cible {
                Cible::Fichier(id) => {
                    let e = trouver(&c, id)?;
                    let lu = lire_element(&titulaire, &self.place(id)?)?;
                    faits.push(ecrire_clair(&titulaire, &lu, &e.nom, vers)?);
                }
                Cible::Dossier(d) => {
                    if !c.dossiers.contains(d) {
                        return Err(Erreur::new(format!("le dossier « {d} » n'est plus dans le coffre")));
                    }
                    let haut = dossier_neuf(vers, separer(d).1)?;
                    let place = |x: &str| {
                        let reste = x.strip_prefix(d.as_str()).unwrap_or_default();
                        reste.split('/').filter(|n| !n.is_empty()).fold(haut.clone(), |p, n| p.join(n))
                    };
                    for x in c.dossiers.iter().filter(|x| est_dans(x, d)) {
                        let ici = place(x);
                        std::fs::create_dir_all(&ici).map_err(|e| erreur(&ici, &e))?;
                    }
                    for e in Self::vises(&c, std::slice::from_ref(cible)) {
                        let lu = lire_element(&titulaire, &self.place(&e.id)?)?;
                        ecrire_clair(&titulaire, &lu, &e.nom, &place(&e.dossier))?;
                    }
                    faits.push(haut);
                }
            }
        }
        Ok(faits)
    }

    /// Prépare `cibles` pour un « Coller » ailleurs : des copies en clair, dans le dossier du client, que
    /// [`Coffre::effacer_copies`] retire ensuite.
    pub fn copier(&self, identite: &Identite, dossier_client: &Path, cibles: &[Cible]) -> Result<Vec<PathBuf>, Erreur> {
        let copies = dossier_client.join(OUVERTS);
        dossier::preparer(&copies)?;
        let vers = copies.join(format!("copie_{}", identifiant()?));
        dossier::preparer(&vers)?;
        self.sortir_tous(identite, cibles, &vers).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&vers);
        })
    }

    /// Le texte de l'élément `id`, lu en mémoire : rien n'est écrit en clair sur le disque.
    pub fn texte(&self, identite: &Identite, id: &str) -> Result<String, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let lu = lire_element(&titulaire, &self.place(id)?)?;
        if lu.0.taille > APERCU_MAX {
            return Err(Erreur::new("fichier trop grand pour l'aperçu (1 Mio au plus) : ouvrez-le"));
        }
        let octets = en_memoire(&titulaire, &lu, APERCU_MAX)?;
        let pas_du_texte = || Erreur::new("ce fichier n'est pas du texte : ouvrez-le avec son programme");
        let t = String::from_utf8(octets).map_err(|_| pas_du_texte())?;
        if t.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')) {
            return Err(pas_du_texte());
        }
        Ok(t.strip_prefix('\u{feff}').unwrap_or(&t).replace("\r\n", "\n"))
    }

    /// Ce que le coffre contient, d'après les manifestes signés : le contenu des fichiers n'est pas lu.
    pub fn lister(&self, identite: &Identite) -> Result<Contenu, Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let mut c = Contenu::default();
        let mut r = self.rangement(&titulaire);
        c.dossiers = std::mem::take(&mut r.dossiers).into_iter().collect();
        for (id, d) in self.dossiers()? {
            match lire_element(&titulaire, &d) {
                Ok((m, _)) => {
                    let mut e = element(id, m);
                    if let Some((dossier, nom)) = r.places.remove(&e.id) {
                        (e.dossier, e.nom) = (dossier, nom);
                    }
                    c.elements.push(e);
                }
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
        let nom = self.rangement(&titulaire).places.remove(id).map_or_else(|| lu.0.nom.clone(), |(_, n)| n);
        let copies = dossier_client.join(OUVERTS);
        dossier::preparer(&copies)?;
        let vers = copies.join(&lu.0.envoi);
        dossier::preparer(&vers)?;
        for f in fichiers(&vers) {
            if ouverture::est_le_fichier(&f, (lu.0.taille, &lu.0.sha256)) {
                return Ok(f);
            }
        }
        ecrire_clair(&titulaire, &lu, &nom, &vers)
    }

    /// Retire l'élément `id` du coffre, pour de bon. Le fichier d'origine et les copies ouvertes ne bougent pas.
    pub fn retirer(&self, id: &str) -> Result<(), Erreur> {
        let d = self.place(id)?;
        std::fs::remove_dir_all(&d).map_err(|e| erreur(&d, &e))
    }

    /// Combien de copies ouvertes, en clair, sont encore sur ce poste.
    pub fn copies_en_clair(dossier_client: &Path) -> usize {
        copies(&dossier_client.join(OUVERTS)).len()
    }

    /// Efface les copies ouvertes restées identiques à ce que garde le coffre. Une copie modifiée, ou dont l'élément
    /// n'est plus au coffre, n'est jamais effacée. Rend le nombre d'effacées et le chemin de celles qui restent.
    pub fn effacer_copies(&self, identite: &Identite, dossier_client: &Path) -> Result<(usize, Vec<PathBuf>), Erreur> {
        let titulaire = Titulaire { cle: identite.age(), carte: identite.carte()? };
        let gardes: BTreeSet<(u64, String)> = self
            .dossiers()?
            .iter()
            .filter_map(|(_, d)| lire_element(&titulaire, d).ok())
            .map(|(m, _)| (m.taille, m.sha256))
            .collect();
        let ouverts = dossier_client.join(OUVERTS);
        let (mut effacees, mut restent) = (0usize, Vec::new());
        for f in copies(&ouverts) {
            let taille = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
            let mut memes = gardes.iter().filter(|(t, _)| *t == taille);
            if memes.any(|(t, h)| ouverture::est_le_fichier(&f, (*t, h))) && std::fs::remove_file(&f).is_ok() {
                effacees = effacees.saturating_add(1);
            } else {
                restent.push(f);
            }
        }
        retirer_les_vides(&ouverts);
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
        let ancien = Coffre::new(ancien);
        let mut r_ancien = ancien.rangement(&titulaire);
        let mut r = self.rangement(&Titulaire { cle: identite.age(), carte: identite.carte()? });
        let avant = r.clone();
        r.dossiers.append(&mut r_ancien.dossiers);
        let elements = self.elements();
        dossier::preparer(&self.racine)?;
        dossier::preparer(&elements)?;
        let (mut repris, mut refuses) = (0usize, 0usize);
        for (id, d) in ancien.dossiers()? {
            let Ok(lu) = lire_element(&titulaire, &d) else {
                refuses = refuses.saturating_add(1);
                continue;
            };
            let (ou, nom) = r_ancien.places.remove(&id).unwrap_or_else(|| (String::new(), lu.0.nom.clone()));
            if deja.iter().any(|(n, h)| *n == nom && *h == lu.0.sha256) {
                continue;
            }
            // En clair le temps de le chiffrer de nouveau, dans un dossier à nous seuls, effacé ensuite.
            let passage = elements.join(format!(".{}.reprise", identifiant()?));
            dossier::preparer(&passage)?;
            let range = ecrire_clair(&titulaire, &lu, &nom, &passage)
                .and_then(|clair| self.ranger(identite, &clair, lu.0.cree_le, suivi));
            let _ = std::fs::remove_dir_all(&passage);
            let e = range?;
            r.places.insert(e.id, (ou, e.nom));
            repris = repris.saturating_add(1);
        }
        if r != avant {
            self.garder_le_rangement(identite, &r, r.ecrit_le)?;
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
    Element { id, nom: m.nom, dossier: String::new(), taille: m.taille, range_le: m.cree_le, sha256: m.sha256 }
}

fn trouver<'a>(c: &'a Contenu, id: &str) -> Result<&'a Element, Erreur> {
    c.elements.iter().find(|e| e.id == id).ok_or_else(|| Erreur::new("ce fichier n'est plus dans le coffre"))
}

/// Le dossier `de` devient `vers`, avec tout ce qu'il contient.
fn porter(r: &mut Rangement, de: &str, vers: &str) {
    r.dossiers = r.dossiers.iter().map(|d| suivre(d, de, vers).unwrap_or_else(|| d.clone())).collect();
    for (d, _) in r.places.values_mut() {
        if let Some(neuf) = suivre(d, de, vers) {
            *d = neuf;
        }
    }
}

/// Un dossier neuf dans `vers`, nommé `nom` ou « nom (2) ».
fn dossier_neuf(vers: &Path, nom: &str) -> Result<PathBuf, Erreur> {
    let mut i = 1u32;
    loop {
        let d = vers.join(if i == 1 { nom.to_owned() } else { format!("{nom} ({i})") });
        match std::fs::create_dir(&d) {
            Ok(()) => return Ok(d),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && i < 10_000 => i = i.saturating_add(1),
            Err(e) => return Err(erreur(&d, &e)),
        }
    }
}

/// Les sous-dossiers d'un dossier, sans suivre les liens.
fn vrais_dossiers(d: &Path) -> Vec<PathBuf> {
    let Ok(e) = std::fs::read_dir(d) else { return Vec::new() };
    e.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// Toutes les copies en clair sous `d`.
fn copies(d: &Path) -> Vec<PathBuf> {
    let mut v = fichiers(d);
    for s in vrais_dossiers(d) {
        v.append(&mut copies(&s));
    }
    v
}

/// Retire les dossiers vides sous `d`, et `d` lui-même s'il l'est devenu.
fn retirer_les_vides(d: &Path) {
    for s in vrais_dossiers(d) {
        retirer_les_vides(&s);
    }
    let _ = std::fs::remove_dir(d);
}

/// Le contenu d'un élément, en mémoire, `max` octets au plus.
fn en_memoire(titulaire: &Titulaire<'_>, lu: &Lu, max: u64) -> Result<Vec<u8>, Erreur> {
    if lu.0.taille > max {
        return Err(Erreur::new("trop grand pour être lu en mémoire"));
    }
    let mut v = Vec::new();
    relire(titulaire, lu, &mut Resume { sortie: Some(&mut v) })?;
    Ok(v)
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

/// Chiffre `f` (lu dans `source`) dans `vers`, par morceaux, puis le manifeste signé.
fn ecrire(
    identite: &Identite,
    carte: &Carte,
    (f, source): (&mut dyn Read, &Path),
    (nom, taille, maintenant): (String, u64, u64),
    envoi: &str,
    vers: &Path,
    suivi: &mut dyn FnMut(u64, u64),
) -> Result<Manifeste, Erreur> {
    let destinataires = carte.destinataires()?;
    let total = nombre_de_morceaux(taille, TAILLE_MORCEAU)?;
    let change = || Erreur::new("le fichier a changé pendant qu'on le rangeait : recommencez quand il ne bouge plus");
    let (mut h, mut morceaux, mut faits) = (Sha256::new(), Vec::new(), 0u64);
    let mut tampon = Vec::new();
    for numero in 1..=total {
        tampon.clear();
        let attendu = TAILLE_MORCEAU.min(taille.saturating_sub(faits));
        (&mut *f).take(attendu).read_to_end(&mut tampon).map_err(|e| erreur(source, &e))?;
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

/// Écrit le contenu d'un élément dans `vers`, sous le nom `nom` ou un nom libre, entier ou pas du tout.
fn ecrire_clair(titulaire: &Titulaire<'_>, lu: &Lu, nom: &str, vers: &Path) -> Result<PathBuf, Erreur> {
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
        let neutralise = nom_d_arrivee(nom);
        ouverture::placer_libre(&provisoire, vers, neutralise.as_deref().unwrap_or(nom), &mut |_| Ok(()))
    })();
    if fait.is_err() {
        let _ = std::fs::remove_file(&provisoire);
    }
    fait
}
