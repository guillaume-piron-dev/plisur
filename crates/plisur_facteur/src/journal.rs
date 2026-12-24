//! Journal chaîné des remises (EXG-17).
//!
//! Une ligne par remise, champs séparés par une espace :
//!
//! ```text
//! <numéro> <heure> remise <id> <déposant> <destinataire> <taille> <sha256> <sha256_manifeste> <précédent> <empreinte>
//! ```
//!
//! `précédent` est l'empreinte de la ligne d'avant (64 zéros pour la première) ; `empreinte` est le SHA-256 de
//! « plisur-journal-v1\0 » suivi de la ligne sans son dernier champ. Les numéros se suivent à partir de 1. Retoucher,
//! retirer ou insérer une ligne casse la chaîne à cet endroit ; réécrire tout le journal se voit dans les accusés,
//! qui citent l'empreinte de leur maillon et sont signés (doc 10 § 4, contrôle 7). Le journal ne contient jamais de
//! nom de fichier d'origine.
//!
//! Les durées de conservation (ticket #38, [`crate::conservation`]) retirent le début du journal. La première ligne
//! devient alors une **ancre** : `ancre <numéro> <empreinte>`, le numéro et l'empreinte du dernier maillon retiré. La
//! ligne suivante doit porter le numéro d'après et citer cette empreinte : l'ancre ne peut pas être retouchée sans
//! casser la chaîne. Les numéros continuent après un retrait ; un accusé garde le numéro de son maillon.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::{Erreur, hex_valide, identifiant_valide, nom_valide, sha256_hex};

/// Séparation de domaine des empreintes du journal.
const DOMAINE: &str = "plisur-journal-v1\0";
/// « Précédent » de la première ligne.
pub const ORIGINE: &str = "0000000000000000000000000000000000000000000000000000000000000000";
/// Une remise.
const REMISE: &str = "remise";
/// Une remise d'un dépôt arrivé par le port de la dérogation D9 (échange de clés classique possible). L'empreinte du
/// maillon couvre ce mot : la marque ne peut pas être retirée après coup.
const REMISE_CLASSIQUE: &str = "remise-classique";
/// Premier mot de l'ancre d'un journal dont le début a été retiré.
const ANCRE: &str = "ancre";

/// Point de départ d'un journal dont le début a été retiré : le dernier maillon retiré.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ancre {
    /// Numéro du dernier maillon retiré.
    pub numero: u64,
    /// Son empreinte, que le maillon suivant cite.
    pub empreinte: String,
}

impl Ancre {
    /// La ligne écrite en tête du journal, fin de ligne comprise.
    pub fn ligne(&self) -> String {
        format!("{ANCRE} {} {}\n", self.numero, self.empreinte)
    }
}

/// Une remise, telle qu'elle est inscrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remise {
    /// Identifiant du dépôt.
    pub id: String,
    /// Compte qui a déposé.
    pub deposant: String,
    /// Compte qui reçoit.
    pub destinataire: String,
    /// Taille du contenu chiffré.
    pub taille: u64,
    /// Empreinte du contenu chiffré.
    pub sha256: String,
    /// Empreinte du manifeste chiffré.
    pub sha256_manifeste: String,
    /// Arrivé par la dérogation D9.
    pub classique: bool,
}

/// Une ligne du journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Maillon {
    /// Numéro, à partir de 1.
    pub numero: u64,
    /// Heure (secondes depuis 1970, UTC).
    pub horodatage: u64,
    /// La remise inscrite.
    pub remise: Remise,
    /// Empreinte du maillon précédent.
    pub precedent: String,
    /// Empreinte de ce maillon.
    pub empreinte: String,
}

impl Maillon {
    fn debut(numero: u64, horodatage: u64, r: &Remise, precedent: &str) -> String {
        let evenement = if r.classique { REMISE_CLASSIQUE } else { REMISE };
        format!(
            "{numero} {horodatage} {evenement} {} {} {} {} {} {} {precedent}",
            r.id, r.deposant, r.destinataire, r.taille, r.sha256, r.sha256_manifeste
        )
    }

    fn nouveau(numero: u64, horodatage: u64, remise: Remise, precedent: &str) -> Maillon {
        let empreinte =
            sha256_hex(format!("{DOMAINE}{}", Maillon::debut(numero, horodatage, &remise, precedent)).as_bytes());
        Maillon { numero, horodatage, remise, precedent: precedent.to_owned(), empreinte }
    }

    /// La ligne écrite dans le journal, fin de ligne comprise.
    pub fn ligne(&self) -> String {
        format!("{} {}\n", Maillon::debut(self.numero, self.horodatage, &self.remise, &self.precedent), self.empreinte)
    }
}

/// Une faute trouvée dans le journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurJournal {
    /// Ligne fautive, à partir de 1.
    pub ligne: u64,
    /// Ce qui ne va pas.
    pub raison: String,
}

impl std::fmt::Display for ErreurJournal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ligne {} : {}", self.ligne, self.raison)
    }
}

fn nombre(s: &str) -> Option<u64> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn lire_ligne(ligne: &str) -> Result<Maillon, String> {
    let champs: Vec<&str> = ligne.split(' ').collect();
    let [
        numero,
        horodatage,
        evenement,
        id,
        deposant,
        destinataire,
        taille,
        sha256,
        sha256_manifeste,
        precedent,
        empreinte,
    ] = champs.as_slice()
    else {
        return Err(format!("{} champs au lieu de 11", champs.len()));
    };
    let classique = match *evenement {
        REMISE => false,
        REMISE_CLASSIQUE => true,
        _ => return Err(format!("événement inconnu « {} »", evenement.escape_debug())),
    };
    let numero = nombre(numero).ok_or("numéro illisible")?;
    let horodatage = nombre(horodatage).ok_or("heure illisible")?;
    let taille = nombre(taille).ok_or("taille illisible")?;
    let forme = identifiant_valide(id)
        && nom_valide(deposant)
        && nom_valide(destinataire)
        && hex_valide(sha256, 64)
        && hex_valide(sha256_manifeste, 64)
        && hex_valide(precedent, 64)
        && hex_valide(empreinte, 64);
    if !forme {
        return Err("champ mal formé".to_owned());
    }
    let remise = Remise {
        id: (*id).to_owned(),
        deposant: (*deposant).to_owned(),
        destinataire: (*destinataire).to_owned(),
        taille,
        sha256: (*sha256).to_owned(),
        sha256_manifeste: (*sha256_manifeste).to_owned(),
        classique,
    };
    let m = Maillon::nouveau(numero, horodatage, remise, precedent);
    if m.empreinte != *empreinte {
        return Err("empreinte fausse : la ligne a été modifiée".to_owned());
    }
    Ok(m)
}

fn lire_ancre(ligne: &str) -> Result<Ancre, String> {
    let champs: Vec<&str> = ligne.split(' ').collect();
    let [mot, numero, empreinte] = champs.as_slice() else {
        return Err(format!("ancre : {} champs au lieu de 3", champs.len()));
    };
    if *mot != ANCRE {
        return Err("ancre attendue".to_owned());
    }
    let numero = nombre(numero).filter(|n| *n > 0).ok_or("ancre : numéro illisible")?;
    if !hex_valide(empreinte, 64) {
        return Err("ancre : empreinte mal formée".to_owned());
    }
    Ok(Ancre { numero, empreinte: (*empreinte).to_owned() })
}

/// Un journal relu et vérifié : son ancre s'il en a une, puis les maillons gardés, dans l'ordre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lu {
    /// Dernier maillon retiré par la conservation, s'il y en a eu.
    pub ancre: Option<Ancre>,
    /// Maillons gardés.
    pub maillons: Vec<Maillon>,
}

impl Lu {
    /// Numéro et empreinte du dernier maillon inscrit, gardé ou retiré (0 et l'origine si rien n'a jamais été
    /// inscrit). Le prochain maillon porte le numéro d'après.
    pub fn tete(&self) -> (u64, &str) {
        match (self.maillons.last(), &self.ancre) {
            (Some(m), _) => (m.numero, m.empreinte.as_str()),
            (None, Some(a)) => (a.numero, a.empreinte.as_str()),
            (None, None) => (0, ORIGINE),
        }
    }

    /// Nombre de maillons retirés par la conservation (le numéro de l'ancre).
    pub fn retires(&self) -> u64 {
        self.ancre.as_ref().map_or(0, |a| a.numero)
    }

    /// Le maillon gardé qui porte ce numéro.
    pub fn maillon(&self, numero: u64) -> Option<&Maillon> {
        let premier = self.maillons.first()?.numero;
        let indice = usize::try_from(numero.checked_sub(premier)?).ok()?;
        self.maillons.get(indice)
    }
}

/// Lit et vérifie un journal entier : l'ancre éventuelle (première ligne seulement), la forme de chaque ligne, des
/// numéros qui se suivent à partir de celui d'après l'ancre (1 sans ancre), la chaîne des empreintes, une remise
/// jamais inscrite deux fois. Le numéro de ligne d'une faute est celui du fichier.
pub fn lire(texte: &str) -> Result<Lu, ErreurJournal> {
    let mut lu = Lu::default();
    let mut ids = std::collections::BTreeSet::new();
    if texte.is_empty() {
        return Ok(lu);
    }
    let Some(corps) = texte.strip_suffix('\n') else {
        let n = u64::try_from(texte.split('\n').count()).unwrap_or(u64::MAX);
        return Err(ErreurJournal {
            ligne: n,
            raison: "dernière ligne incomplète (écriture interrompue ?)".to_owned(),
        });
    };
    for (i, ligne) in corps.split('\n').enumerate() {
        let n = u64::try_from(i).unwrap_or(u64::MAX).saturating_add(1);
        let faute = |raison: String| ErreurJournal { ligne: n, raison };
        if i == 0 && ligne.split(' ').next() == Some(ANCRE) {
            lu.ancre = Some(lire_ancre(ligne).map_err(faute)?);
            continue;
        }
        let m = lire_ligne(ligne).map_err(faute)?;
        let (avant, attendu) = lu.tete();
        let suit = m.precedent == attendu;
        let numero_attendu = avant.checked_add(1).ok_or_else(|| faute("numéro hors limites".to_owned()))?;
        if m.numero != numero_attendu {
            return Err(faute(format!("numéro {} au lieu de {numero_attendu} : ligne retirée ou insérée", m.numero)));
        }
        if !suit {
            return Err(faute("ne suit pas la ligne précédente : chaîne rompue".to_owned()));
        }
        if !ids.insert(m.remise.id.clone()) {
            return Err(faute("remise inscrite deux fois".to_owned()));
        }
        lu.maillons.push(m);
    }
    Ok(lu)
}

/// Sépare les lignes entières d'un journal de la fin d'une écriture coupée (disque plein, coupure de courant) : tout ce
/// qui suit le dernier saut de ligne. Un accusé n'est signé qu'une fois sa ligne entière et synchronisée : une ligne
/// coupée n'a jamais été citée. Si quelqu'un retirait le dernier saut de ligne d'un maillon cité, l'accusé citerait un
/// maillon absent, et la vérification le dirait.
pub fn separer_ligne_coupee(texte: &str) -> (&str, &str) {
    let fin = texte.rfind('\n').map_or(0, |i| i.saturating_add(1));
    texte.split_at_checked(fin).unwrap_or((texte, ""))
}

/// Vérifie un journal entier (voir [`lire`]) et rend les maillons gardés, dans l'ordre.
pub fn verifier(texte: &str) -> Result<Vec<Maillon>, ErreurJournal> {
    lire(texte).map(|l| l.maillons)
}

/// Écrit `texte` à la place du fichier `chemin` (le journal, ou une note à côté) : à côté (`.nouveau`), synchronisé, puis renommé d'un coup. Une
/// coupure laisse l'ancien journal ou le nouveau, jamais un mélange.
pub(crate) fn remplacer(chemin: &Path, texte: &str) -> Result<(), Erreur> {
    let faute = |p: &Path, e: std::io::Error| Erreur::new(format!("{} : {e}", p.display()));
    let mut nom = chemin.as_os_str().to_owned();
    nom.push(".nouveau");
    let nouveau = PathBuf::from(nom);
    match std::fs::remove_file(&nouveau) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(faute(&nouveau, e)),
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o640).custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = options.open(&nouveau).map_err(|e| faute(&nouveau, e))?;
    let ecrit = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            f.set_permissions(std::fs::Permissions::from_mode(0o640))?;
        }
        f.write_all(texte.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&nouveau, chemin)
    })();
    if let Err(e) = ecrit {
        let _ = std::fs::remove_file(&nouveau);
        return Err(faute(chemin, e));
    }
    if let Some(dossier) = chemin.parent() {
        std::fs::File::open(dossier).and_then(|d| d.sync_all()).map_err(|e| faute(dossier, e))?;
    }
    Ok(())
}

/// Le journal du facteur, relu et vérifié en entier à l'ouverture.
#[derive(Debug)]
pub struct Journal {
    chemin: PathBuf,
    lu: Lu,
    /// Ce qui a été réparé à l'ouverture, à dire dans le bilan.
    reparation: Option<String>,
    /// Une écriture a échoué : le contenu du disque n'est plus certain, plus rien n'est ajouté par cet objet.
    en_panne: bool,
}

impl Journal {
    /// Ouvre le journal (absent : vide), sous le verrou du journal. Un journal qui ne se vérifie pas est refusé : le
    /// facteur s'arrête plutôt que d'écrire à la suite d'une chaîne rompue. Seule exception : la dernière ligne, laissée
    /// sans fin par une écriture coupée, est retirée (voir [`separer_ligne_coupee`]) et [`Journal::reparation`] le dit.
    pub fn ouvrir(chemin: &Path) -> Result<Journal, Erreur> {
        let texte = match std::fs::read_to_string(chemin) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(Erreur::new(format!("{} : {e}", chemin.display()))),
        };
        let (entier, coupee) = separer_ligne_coupee(&texte);
        let lu = lire(entier).map_err(|e| Erreur::new(format!("journal {} altéré, {e}", chemin.display())))?;
        let reparation = if coupee.is_empty() {
            None
        } else {
            let longueur = u64::try_from(entier.len()).map_err(|_| Erreur::new("journal trop long"))?;
            let f = ouvrir_en_ajout(chemin)?;
            raccourcir(&f, longueur).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
            Some(format!(
                "dernière ligne du journal, coupée en pleine écriture, retirée ({} octets, jamais citée par un accusé)",
                coupee.len()
            ))
        };
        Ok(Journal { chemin: chemin.to_path_buf(), lu, reparation, en_panne: false })
    }

    /// Ce qui a été réparé à l'ouverture, s'il y a eu lieu.
    pub fn reparation(&self) -> Option<&str> {
        self.reparation.as_deref()
    }

    /// Le maillon gardé qui inscrit la remise `id`, s'il existe.
    pub fn remise(&self, id: &str) -> Option<&Maillon> {
        self.lu.maillons.iter().find(|m| m.remise.id == id)
    }

    /// Numéro et empreinte du dernier maillon inscrit (0 et l'origine si rien n'a jamais été inscrit) : le nombre de
    /// remises inscrites depuis le début, retirées comprises.
    pub fn tete(&self) -> (u64, &str) {
        self.lu.tete()
    }

    /// Les maillons gardés, dans l'ordre.
    pub fn maillons(&self) -> &[Maillon] {
        &self.lu.maillons
    }

    /// L'ancre, si le début du journal a été retiré.
    pub fn ancre(&self) -> Option<&Ancre> {
        self.lu.ancre.as_ref()
    }

    /// Retire les maillons jusqu'au numéro `k` compris (durées de conservation) : la première ligne devient l'ancre
    /// `ancre <k> <empreinte du maillon k>`, suivie des maillons gardés tels quels. Rend les maillons retirés ; aucun
    /// si `k` est déjà derrière l'ancre. Le nouveau texte est relu et vérifié avant d'être écrit.
    pub fn retirer_jusqu_a(&mut self, k: u64) -> Result<Vec<Maillon>, Erreur> {
        if k <= self.lu.retires() {
            return Ok(Vec::new());
        }
        let position = self
            .lu
            .maillons
            .iter()
            .position(|m| m.numero == k)
            .ok_or_else(|| Erreur::new(format!("maillon {k} absent du journal : rien retiré")))?;
        let fin = position.checked_add(1).ok_or_else(|| Erreur::new("position hors limites"))?;
        let dernier = self.lu.maillons.get(position).ok_or_else(|| Erreur::new("position hors limites"))?;
        let ancre = Ancre { numero: k, empreinte: dernier.empreinte.clone() };
        let mut texte = ancre.ligne();
        for m in self.lu.maillons.get(fin..).unwrap_or_default() {
            texte.push_str(&m.ligne());
        }
        let relu = lire(&texte).map_err(|e| Erreur::new(format!("nouveau journal incohérent, {e} : rien retiré")))?;
        if relu.tete() != self.lu.tete() {
            return Err(Erreur::new("nouveau journal sans la même tête : rien retiré"));
        }
        remplacer(&self.chemin, &texte)?;
        let retires: Vec<Maillon> = self.lu.maillons.drain(..fin).collect();
        self.lu.ancre = Some(ancre);
        Ok(retires)
    }

    /// Inscrit une remise et rend son maillon, écrit et synchronisé sur disque. Refuse, sans rien écrire, une remise
    /// que [`lire`] ne saurait pas relire : une seule ligne mal formée rendrait tout le journal illisible, et sa chaîne
    /// invérifiable. Une écriture qui échoue est annulée, et ce journal n'accepte plus rien : la tournée suivante le
    /// relit depuis le disque.
    pub fn ajouter(&mut self, remise: Remise, horodatage: u64) -> Result<Maillon, Erreur> {
        if self.en_panne {
            return Err(Erreur::new(
                "une écriture du journal vient d'échouer : plus rien inscrit avant la tournée suivante",
            ));
        }
        if !remise_bien_formee(&remise) {
            return Err(Erreur::new("remise mal formée : rien inscrit au journal"));
        }
        if self.remise(&remise.id).is_some() {
            return Err(Erreur::new("remise déjà inscrite"));
        }
        let (n, precedent) = self.tete();
        let numero = n.checked_add(1).ok_or_else(|| Erreur::new("journal plein"))?;
        let m = Maillon::nouveau(numero, horodatage, remise, precedent);
        let f = ouvrir_en_ajout(&self.chemin)?;
        if let Err(e) = inscrire(&f, m.ligne().as_bytes()) {
            self.en_panne = true;
            return Err(Erreur::new(format!("{} : {e}", self.chemin.display())));
        }
        self.lu.maillons.push(m.clone());
        Ok(m)
    }
}

/// Ouvre le journal pour écrire à la suite (créé s'il manque), sans suivre un lien.
fn ouvrir_en_ajout(chemin: &Path) -> Result<std::fs::File, Erreur> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o640).custom_flags(libc::O_NOFOLLOW);
    }
    options.open(chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))
}

/// Ramène le journal à `longueur` octets, sur le disque.
fn raccourcir(f: &std::fs::File, longueur: u64) -> std::io::Result<()> {
    f.set_len(longueur).and_then(|()| f.sync_all())
}

/// Écrit une ligne entière et la synchronise, ou remet le fichier à sa longueur d'avant et rend l'erreur : jamais de
/// ligne coupée sur laquelle la suivante viendrait se coller. Si même le retour en arrière échoue, l'ouverture suivante
/// retirera la ligne coupée.
fn inscrire(mut f: &std::fs::File, ligne: &[u8]) -> std::io::Result<()> {
    let avant = f.metadata()?.len();
    f.write_all(ligne).and_then(|()| f.sync_all()).inspect_err(|_| {
        let _ = raccourcir(f, avant);
    })
}

/// Les champs d'une remise, tels que [`lire`] les exige (mêmes contrôles que la lecture d'une ligne).
fn remise_bien_formee(r: &Remise) -> bool {
    identifiant_valide(&r.id)
        && nom_valide(&r.deposant)
        && nom_valide(&r.destinataire)
        && hex_valide(&r.sha256, 64)
        && hex_valide(&r.sha256_manifeste, 64)
}

/// Verrou exclusif sur le dossier du journal. Chaque tournée le prend avant de lire sa clé, et `plisur-admin facteur
/// rotation` le prend pour changer la clé : jamais deux tournées à la fois, jamais de tournée pendant une rotation.
/// Relâché quand il est lâché (fin du processus comprise).
#[derive(Debug)]
pub struct Verrou {
    _dossier: Option<std::fs::File>,
}

/// Prend le verrou du dossier `dossier` sans attendre : `None` s'il est déjà pris. Hors Unix (Plisur côté serveur est
/// Linux seulement, doc 19), un verrou vide, pour que les essais tournent partout.
pub fn verrouiller(dossier: &Path) -> Result<Option<Verrou>, Erreur> {
    #[cfg(unix)]
    {
        let f = std::fs::File::open(dossier).map_err(|e| Erreur::new(format!("{} : {e}", dossier.display())))?;
        match f.try_lock() {
            Ok(()) => Ok(Some(Verrou { _dossier: Some(f) })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(Erreur::new(format!("verrou de {} : {e}", dossier.display()))),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dossier;
        Ok(Some(Verrou { _dossier: None }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remise(n: u8) -> Remise {
        Remise {
            id: format!("{n:02x}").repeat(16),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 100,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            classique: false,
        }
    }

    #[test]
    fn remise_mal_formee_refusee_sans_rien_ecrire() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        j.ajouter(remise(1), 1_797_870_000)?;
        let avant = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        let fautes: [fn(&mut Remise); 6] = [
            |r| r.id = "depot-2".to_owned(),
            |r| r.deposant = "du pont".to_owned(),
            |r| r.destinataire = "Cabinet".to_owned(),
            |r| r.destinataire = "cabinet\nremise 9".to_owned(),
            |r| r.sha256 = "a".repeat(63),
            |r| r.sha256_manifeste = "B".repeat(64),
        ];
        for (k, faute) in fautes.iter().enumerate() {
            let mut r = remise(2);
            faute(&mut r);
            assert!(j.ajouter(r, 1_797_870_060).is_err(), "faute {k} acceptée");
        }
        let apres = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        assert_eq!(apres, avant, "rien d'écrit");
        assert_eq!(j.tete().0, 1);
        assert_eq!(verifier(&apres).map_err(|e| Erreur::new(e.to_string()))?.len(), 1);
        // la remise bien formée passe toujours
        j.ajouter(remise(2), 1_797_870_060)?;
        Ok(())
    }

    #[test]
    fn remise_par_la_derogation_inscrite_et_relue() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        j.ajouter(remise(1), 1_797_870_000)?;
        j.ajouter(Remise { classique: true, ..remise(2) }, 1_797_870_060)?;
        let texte = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        assert!(texte.lines().nth(1).is_some_and(|l| l.contains(" remise-classique ")), "{texte}");
        let m = verifier(&texte).map_err(|e| Erreur::new(e.to_string()))?;
        assert_eq!(m.iter().map(|m| m.remise.classique).collect::<Vec<_>>(), [false, true]);
        // La marque est couverte par l'empreinte : la retirer casse la chaîne.
        let retiree = texte.replacen(" remise-classique ", " remise ", 1);
        assert_eq!(verifier(&retiree).map_err(|e| e.ligne), Err(2));
        Ok(())
    }

    fn journal(n: u8) -> Result<(tempfile::TempDir, PathBuf, String), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        for i in 1..=n {
            j.ajouter(remise(i), 1_797_870_000)?;
        }
        let texte = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        Ok((d, chemin, texte))
    }

    #[test]
    fn chaine_relue_et_poursuivie() -> Result<(), Erreur> {
        let (_d, chemin, texte) = journal(3)?;
        let maillons = verifier(&texte).map_err(|e| Erreur::new(e.to_string()))?;
        assert_eq!(maillons.len(), 3);
        assert_eq!(maillons.first().map(|m| m.precedent.as_str()), Some(ORIGINE));
        let mut j = Journal::ouvrir(&chemin)?;
        assert_eq!(j.tete().0, 3);
        assert!(j.remise(&remise(2).id).is_some());
        let m = j.ajouter(remise(4), 1)?;
        assert_eq!(m.numero, 4);
        let relu = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        assert_eq!(verifier(&relu).map_err(|e| Erreur::new(e.to_string()))?.len(), 4);
        Ok(())
    }

    #[test]
    fn alteration_d_une_ligne_detectee() -> Result<(), Erreur> {
        let (_d, chemin, texte) = journal(3)?;
        let lignes: Vec<&str> = texte.lines().collect();
        let deuxieme = lignes.get(1).copied().unwrap_or_default();
        // Une taille retouchée : l'empreinte de la ligne 2 ne correspond plus.
        let falsifie = texte.replacen(deuxieme, &deuxieme.replacen(" 100 ", " 999 ", 1), 1);
        assert_eq!(verifier(&falsifie).map_err(|e| e.ligne), Err(2));
        // Ligne retirée : numérotation rompue.
        let sans = format!(
            "{}\n{}\n",
            lignes.first().copied().unwrap_or_default(),
            lignes.get(2).copied().unwrap_or_default()
        );
        assert_eq!(verifier(&sans).map_err(|e| e.ligne), Err(2));
        // Ligne 2 recalculée entièrement par un faussaire : c'est la ligne 3 qui ne suit plus.
        let m2 =
            Maillon::nouveau(2, 5, remise(9), lignes.first().and_then(|l| l.rsplit(' ').next()).unwrap_or_default());
        let refaite = texte.replacen(deuxieme, m2.ligne().trim_end(), 1);
        assert_eq!(verifier(&refaite).map_err(|e| e.ligne), Err(3));
        // Dernière ligne coupée.
        assert_eq!(verifier(texte.trim_end_matches('\n')).map_err(|e| e.ligne), Err(3));
        // Le facteur refuse d'écrire à la suite d'un journal altéré.
        std::fs::write(&chemin, &falsifie).map_err(|e| Erreur::new(e.to_string()))?;
        assert!(Journal::ouvrir(&chemin).is_err());
        Ok(())
    }

    /// Relecture du 24/12 : une ligne coupée (disque plein, coupure) arrêtait le facteur et fermait le service. Elle est
    /// retirée à l'ouverture, et la chaîne reprend ; rien d'autre n'est jamais réparé.
    #[test]
    fn ligne_coupee_retiree_a_l_ouverture_et_rien_d_autre() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        j.ajouter(remise(1), 1)?;
        let bon = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        let suivante = j.ajouter(remise(2), 2)?.ligne();
        for coupe in [1, suivante.len() / 2, suivante.len().saturating_sub(1)] {
            let moitie = suivante.get(..coupe).unwrap_or_default();
            std::fs::write(&chemin, format!("{bon}{moitie}")).map_err(|e| Erreur::new(e.to_string()))?;
            let mut j = Journal::ouvrir(&chemin)?;
            assert!(j.reparation().is_some_and(|r| r.contains("coupée")), "{coupe}");
            assert_eq!(std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?, bon);
            j.ajouter(remise(3), 3)?;
            assert_eq!(Journal::ouvrir(&chemin)?.maillons().len(), 2);
        }
        // Une ligne altérée avant la coupure n'est jamais réparée, et le fichier n'est pas touché.
        let altere = format!("{}{}", bon.replacen("dupont", "durand", 1), "moitie");
        std::fs::write(&chemin, &altere).map_err(|e| Erreur::new(e.to_string()))?;
        assert!(Journal::ouvrir(&chemin).is_err());
        assert_eq!(std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(e.to_string()))?, altere);
        Ok(())
    }

    /// Une écriture qui échoue (`/dev/full` : « No space left on device ») rend l'erreur, et ce journal n'inscrit plus
    /// rien : la remise suivante de la même tournée ne se colle pas à une ligne coupée.
    #[cfg(target_os = "linux")]
    #[test]
    fn ecriture_echouee_plus_rien_inscrit_par_ce_journal() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        j.ajouter(remise(1), 1)?;
        let bon = std::fs::read(&chemin).map_err(|e| Erreur::new(e.to_string()))?;
        j.chemin = PathBuf::from("/dev/full");
        assert!(j.ajouter(remise(2), 2).is_err_and(|e| e.to_string().contains("No space left")));
        j.chemin.clone_from(&chemin);
        assert!(j.ajouter(remise(3), 3).is_err_and(|e| e.to_string().contains("tournée suivante")));
        assert_eq!(std::fs::read(&chemin).map_err(|e| Erreur::new(e.to_string()))?, bon);
        assert_eq!(j.tete().0, 1, "la remise ratée n'est pas comptée");
        assert_eq!(Journal::ouvrir(&chemin)?.maillons().len(), 1);
        Ok(())
    }

    #[test]
    fn remise_en_double_refusee() -> Result<(), Erreur> {
        let d = tempfile::tempdir().map_err(|e| Erreur::new(e.to_string()))?;
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin)?;
        j.ajouter(remise(1), 1)?;
        assert!(j.ajouter(remise(1), 2).is_err(), "le facteur n'inscrit jamais deux fois la même remise");
        // Écrite à la main, la seconde inscription est vue à la vérification.
        let m1 = Maillon::nouveau(1, 1, remise(1), ORIGINE);
        let m2 = Maillon::nouveau(2, 2, remise(1), &m1.empreinte);
        assert_eq!(verifier(&format!("{}{}", m1.ligne(), m2.ligne())).map_err(|e| e.ligne), Err(2));
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod essais_ancre {
    use super::*;

    fn remise(n: u8) -> Remise {
        Remise {
            id: format!("{n:02x}").repeat(16),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 100,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            classique: false,
        }
    }

    fn journal(n: u8) -> (tempfile::TempDir, PathBuf, Journal) {
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin).unwrap();
        for i in 1..=n {
            j.ajouter(remise(i), 1_797_870_000).unwrap();
        }
        (d, chemin, j)
    }

    #[test]
    fn debut_retire_ancre_ecrite_et_chaine_poursuivie() {
        let (_d, chemin, mut j) = journal(4);
        let tete = (j.tete().0, j.tete().1.to_owned());
        let e2 = j.maillons()[1].empreinte.clone();
        let retires = j.retirer_jusqu_a(2).unwrap();
        assert_eq!(retires.iter().map(|m| m.numero).collect::<Vec<_>>(), [1, 2]);
        let texte = std::fs::read_to_string(&chemin).unwrap();
        assert_eq!(texte.lines().next().unwrap(), format!("ancre 2 {e2}"));
        let lu = lire(&texte).unwrap();
        assert_eq!(lu.retires(), 2);
        assert_eq!(lu.maillons.iter().map(|m| m.numero).collect::<Vec<_>>(), [3, 4]);
        assert_eq!(lu.maillon(4).map(|m| m.remise.id.clone()), Some(remise(4).id));
        assert!(lu.maillon(2).is_none(), "retiré");
        // Rouvert : même tête, et la remise suivante porte le numéro 5.
        let mut j = Journal::ouvrir(&chemin).unwrap();
        assert_eq!((j.tete().0, j.tete().1.to_owned()), tete);
        assert_eq!(j.ajouter(remise(5), 1_797_870_100).unwrap().numero, 5);
        let lu = lire(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
        assert_eq!(lu.maillons.len(), 3);
        // Déjà derrière l'ancre : rien ; numéro inconnu : refusé.
        assert!(j.retirer_jusqu_a(1).unwrap().is_empty());
        assert!(j.retirer_jusqu_a(9).is_err());
    }

    #[test]
    fn tout_retire_l_ancre_seule_porte_la_tete() {
        let (_d, chemin, mut j) = journal(3);
        let e3 = j.maillons()[2].empreinte.clone();
        assert_eq!(j.retirer_jusqu_a(3).unwrap().len(), 3);
        assert_eq!(std::fs::read_to_string(&chemin).unwrap(), format!("ancre 3 {e3}\n"));
        let mut j = Journal::ouvrir(&chemin).unwrap();
        assert_eq!(j.tete(), (3, e3.as_str()));
        let m = j.ajouter(remise(4), 1).unwrap();
        assert_eq!((m.numero, m.precedent.as_str()), (4, e3.as_str()));
        assert!(lire(&std::fs::read_to_string(&chemin).unwrap()).is_ok());
    }

    #[test]
    fn ancre_retouchee_ou_mal_placee_refusee() {
        let (_d, chemin, mut j) = journal(3);
        j.retirer_jusqu_a(1).unwrap();
        let texte = std::fs::read_to_string(&chemin).unwrap();
        let ancre = texte.lines().next().unwrap().to_owned();
        let empreinte = ancre.rsplit(' ').next().unwrap().to_owned();
        let autre = if empreinte.starts_with('0') { "1" } else { "0" };
        let fausse = format!("{autre}{}", &empreinte[1..]);
        // Empreinte de l'ancre changée : la ligne suivante ne la suit plus.
        assert_eq!(lire(&texte.replacen(&empreinte, &fausse, 1)).map_err(|e| e.ligne), Err(2));
        // Numéro de l'ancre changé : la numérotation ne suit plus.
        assert_eq!(lire(&texte.replacen("ancre 1 ", "ancre 7 ", 1)).map_err(|e| e.ligne), Err(2));
        // Ancre retirée : le premier maillon gardé ne part pas de l'origine.
        let sans: String = texte.lines().skip(1).map(|l| format!("{l}\n")).collect();
        assert_eq!(lire(&sans).map_err(|e| e.ligne), Err(1));
        // Ancre ailleurs qu'en tête, ou mal formée.
        let deuxieme = texte.lines().nth(1).unwrap();
        assert_eq!(lire(&format!("{ancre}\n{ancre}\n{deuxieme}\n")).map_err(|e| e.ligne), Err(2));
        for mauvaise in [
            format!("ancre 0 {empreinte}"),
            format!("ancre 01 {empreinte}"),
            format!("ancre 1 {}", empreinte.to_uppercase()),
            format!("ancre 1 {empreinte} en_trop"),
            "ancre 1".to_owned(),
        ] {
            let t = texte.replacen(&ancre, &mauvaise, 1);
            assert_eq!(lire(&t).map_err(|e| e.ligne), Err(1), "{mauvaise}");
        }
        // Le facteur refuse d'écrire à la suite d'une ancre retouchée.
        std::fs::write(&chemin, texte.replacen(&empreinte, &fausse, 1)).unwrap();
        assert!(Journal::ouvrir(&chemin).is_err());
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod essais_verrou {
    use super::verrouiller;

    #[test]
    fn un_seul_detenteur_a_la_fois() {
        let d = tempfile::tempdir().unwrap();
        let premier = verrouiller(d.path()).unwrap();
        assert!(premier.is_some());
        assert!(verrouiller(d.path()).unwrap().is_none(), "déjà pris");
        drop(premier);
        assert!(verrouiller(d.path()).unwrap().is_some(), "relâché");
    }
}
