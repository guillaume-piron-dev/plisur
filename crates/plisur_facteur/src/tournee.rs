//! Une tournée du facteur.
//!
//! Pour chaque dépôt terminé `comptes/<déposant>/sortie/<destinataire>/<id>.age` (le stockage n'écrit ce nom
//! qu'après le manifeste `<id>.manifeste.age`) :
//!
//! 1. la relation existe encore et le destinataire reçoit encore (sinon le dépôt est **retenu**, pas remis) ;
//! 2. l'en-tête age des deux fichiers est revérifié (doc 10 § 3) : rien que des destinataires post-quantiques, sinon
//!    le dépôt est retenu ;
//! 3. le manifeste puis le contenu sont copiés dans `comptes/<destinataire>/entree/` sous un nom en `.partiel`,
//!    synchronisés, puis renommés ; l'empreinte du chiffré est calculée pendant la copie ;
//! 4. la remise est inscrite au journal (une seule fois) ;
//! 5. l'accusé signé est écrit dans `comptes/<déposant>/accuses/<id>.accuse` (une seule fois) ;
//! 6. la sortie est effacée : manifeste, marque de transport, puis contenu (dont la présence déclenche la remise).
//!
//! Un dépôt arrivé par la dérogation D9 porte une marque `<id>.transport` (« classique ») : la remise est inscrite
//! comme telle au journal et dans l'accusé. Une fois inscrite, c'est le journal qui fait foi, marque présente ou non.
//!
//! Chaque étape retrouve le travail d'une tournée interrompue : une copie déjà faite est comparée octet pour octet
//! (par empreinte) au lieu d'être refaite, une remise déjà inscrite n'est pas inscrite deux fois. Les fichiers sont
//! ouverts sans suivre les liens symboliques. Le facteur ne déchiffre rien.
//!
//! Chaque boîte de sortie est ensuite **balayée** : ce qu'un `plisur-sftp` tué net en plein dépôt a laissé (il n'a pu
//! rien nettoyer) est effacé une fois resté [`DELAI_INTERROMPU`] sans écriture (voir [`balayer_interrompus`]).

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use plisur_stockage::{Configuration, EntetePq, MARQUE_CLASSIQUE, SUFFIXE_TRANSPORT, occupation, verifier_entete_pq};
use sha2::{Digest as _, Sha256};

use crate::accuse::Accuse;
use crate::cle::Cle;
use crate::journal::{Journal, Maillon, Remise};
use crate::{Erreur, hex, identifiant_valide, nom_valide};

/// Où le facteur travaille.
#[derive(Debug, Clone)]
pub struct Chemins {
    /// Configuration (`/etc/plisur`) : profils et relations.
    pub config: PathBuf,
    /// Espaces des comptes (`/srv/plisur/comptes`).
    pub comptes: PathBuf,
    /// Fichier du journal (`/var/lib/plisur/journal/journal.txt`).
    pub journal: PathBuf,
}

/// Un dépôt vu pendant la tournée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vu {
    /// Identifiant du dépôt.
    pub id: String,
    /// Compte qui a déposé.
    pub deposant: String,
    /// Compte destinataire.
    pub destinataire: String,
}

/// Ce que la tournée a fait.
#[derive(Debug, Default)]
pub struct Bilan {
    /// Dépôts remis.
    pub remis: Vec<Vu>,
    /// Dépôts laissés dans la sortie, avec la raison (relation retirée, destinataire qui ne reçoit plus…).
    pub retenus: Vec<(Vu, String)>,
    /// Dépôts qui n'ont pas pu être remis, avec la raison.
    pub erreurs: Vec<(Vu, String)>,
    /// Dossiers illisibles.
    pub dossiers_illisibles: Vec<String>,
    /// Restes de dépôts interrompus effacés : déposant, destinataire, nom du fichier.
    pub balayes: Vec<(String, String, String)>,
    /// Tête du journal après la tournée : numéro et empreinte du dernier maillon inscrit (retirés compris).
    pub tete: (u64, String),
    /// Ligne coupée retirée du journal à l'ouverture, s'il y en avait une.
    pub journal_repare: Option<String>,
}

enum Issue {
    Remis,
    Retenu(&'static str),
}

/// Fait une tournée complète. Un journal altéré arrête tout avant la moindre remise.
pub fn tournee(chemins: &Chemins, cle: &Cle, maintenant: u64) -> Result<Bilan, Erreur> {
    let mut journal = Journal::ouvrir(&chemins.journal)?;
    let mut recu = BTreeMap::new();
    let mut bilan = Bilan { journal_repare: journal.reparation().map(str::to_owned), ..Bilan::default() };
    for deposant in sous_dossiers(&chemins.comptes)? {
        let sortie = chemins.comptes.join(&deposant).join("sortie");
        let destinataires = match sous_dossiers(&sortie) {
            Ok(v) => v,
            Err(e) => {
                bilan.dossiers_illisibles.push(e.to_string());
                continue;
            }
        };
        for destinataire in destinataires {
            let boite = sortie.join(&destinataire);
            let ids = match depots_termines(&boite) {
                Ok(v) => v,
                Err(e) => {
                    bilan.dossiers_illisibles.push(e.to_string());
                    continue;
                }
            };
            for id in ids {
                let vu = Vu { id, deposant: deposant.clone(), destinataire: destinataire.clone() };
                match remettre(&vu, &boite, chemins, &mut journal, &mut recu, cle, maintenant) {
                    Ok(Issue::Remis) => bilan.remis.push(vu),
                    Ok(Issue::Retenu(raison)) => bilan.retenus.push((vu, raison.to_owned())),
                    Err(e) => bilan.erreurs.push((vu, e.to_string())),
                }
            }
            match balayer_interrompus(&boite, maintenant) {
                Ok(noms) => {
                    bilan.balayes.extend(noms.into_iter().map(|n| (deposant.clone(), destinataire.clone(), n)));
                }
                Err(e) => bilan.dossiers_illisibles.push(e.to_string()),
            }
        }
    }
    let (n, empreinte) = journal.tete();
    bilan.tete = (n, empreinte.to_owned());
    Ok(bilan)
}

/// Sous-dossiers de `dossier` dont le nom est un nom de compte, triés ; jamais un lien symbolique. Absent : vide.
pub(crate) fn sous_dossiers(dossier: &Path) -> Result<Vec<String>, Erreur> {
    let entrees = match std::fs::read_dir(dossier) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", dossier.display()))),
    };
    let mut noms = Vec::new();
    for entree in entrees.flatten() {
        // `DirEntry::file_type` ne suit pas les liens.
        let Ok(type_) = entree.file_type() else { continue };
        let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
        if type_.is_dir() && nom_valide(&nom) {
            noms.push(nom);
        }
    }
    noms.sort();
    Ok(noms)
}

/// Identifiants des dépôts terminés d'une boîte de sortie (`<id>.age`, fichier ordinaire), triés.
fn depots_termines(boite: &Path) -> Result<Vec<String>, Erreur> {
    let entrees = std::fs::read_dir(boite).map_err(|e| Erreur::new(format!("{} : {e}", boite.display())))?;
    let mut ids = Vec::new();
    for entree in entrees.flatten() {
        let Ok(type_) = entree.file_type() else { continue };
        let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
        if let Some(id) = nom.strip_suffix(".age")
            && type_.is_file()
            && identifiant_valide(id)
        {
            ids.push(id.to_owned());
        }
    }
    ids.sort();
    Ok(ids)
}

/// Temps sans écriture après lequel un dépôt est tenu pour interrompu : OpenSSH ferme une session dont la liaison est
/// perdue en une minute environ (`ClientAliveInterval`), et un dépôt en cours écrit sans cesse. Un dépôt qu'une session
/// tient encore (verrou partagé) n'est jamais tenu pour interrompu, quel que soit son âge.
pub const DELAI_INTERROMPU: u64 = 3600;

/// Âge d'un fichier en secondes à l'heure `maintenant` ; une date dans le futur donne 0 (jamais tenu pour vieux).
pub(crate) fn age_de(meta: &std::fs::Metadata, maintenant: u64) -> u64 {
    let modifie =
        meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(u64::MAX, |d| d.as_secs());
    maintenant.saturating_sub(modifie)
}

/// Efface d'une boîte de sortie les restes d'un dépôt interrompu (un `plisur-sftp` tué net ne nettoie rien) restés
/// [`DELAI_INTERROMPU`] sans écriture : `<id>.age.partiel`, et un manifeste `<id>.manifeste.age` ou une marque
/// `<id>.transport` sans contenu terminé `<id>.age` ni dépôt en cours. Seulement des fichiers ordinaires à
/// l'identifiant valide : jamais un lien, un dossier ou un autre nom. Rend les noms effacés, triés.
pub fn balayer_interrompus(boite: &Path, maintenant: u64) -> Result<Vec<String>, Erreur> {
    let entrees = std::fs::read_dir(boite).map_err(|e| Erreur::new(format!("{} : {e}", boite.display())))?;
    let mut balayes = Vec::new();
    for entree in entrees.flatten() {
        // `DirEntry::file_type` et `DirEntry::metadata` ne suivent pas les liens.
        let Ok(type_) = entree.file_type() else { continue };
        let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
        if !type_.is_file() {
            continue;
        }
        let (id, partiel) = if let Some(id) = nom.strip_suffix(".age.partiel") {
            (id, true)
        } else if let Some(id) = nom.strip_suffix(".manifeste.age").or_else(|| nom.strip_suffix(SUFFIXE_TRANSPORT)) {
            (id, false)
        } else {
            continue;
        };
        if !identifiant_valide(id) {
            continue;
        }
        let Ok(meta) = entree.metadata() else { continue };
        if age_de(&meta, maintenant) < DELAI_INTERROMPU {
            continue;
        }
        if !partiel {
            // Un manifeste ou une marque n'est un reste que sans contenu terminé, et sans dépôt encore en écriture.
            if std::fs::symlink_metadata(boite.join(format!("{id}.age"))).is_ok() {
                continue;
            }
            let en_cours = std::fs::symlink_metadata(boite.join(format!("{id}.age.partiel")))
                .is_ok_and(|m| age_de(&m, maintenant) < DELAI_INTERROMPU);
            if en_cours {
                continue;
            }
        }
        let chemin = boite.join(&nom);
        // Un contenu qu'une session tient encore (verrou partagé posé par `plisur_stockage`) n'est jamais balayé, si
        // vieux soit-il : un dépôt complet peut attendre sa remise jusqu'à la fin de la session, sans écriture
        // (relecture par IA du 23/12, H3). Le verrou exclusif est gardé pendant l'effacement.
        let _verrou = if partiel {
            let mut options = OpenOptions::new();
            options.read(true);
            std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
            let Ok(f) = options.open(&chemin) else { continue };
            if f.try_lock().is_err() {
                continue;
            }
            Some(f)
        } else {
            None
        };
        std::fs::remove_file(&chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
        balayes.push(nom);
    }
    if !balayes.is_empty() {
        synchroniser(boite)?;
    }
    balayes.sort();
    Ok(balayes)
}

/// La marque de transport d'un dépôt : absente, le port principal ; exactement « classique », la dérogation D9 ;
/// toute autre chose (lien, contenu inattendu) : le dépôt est laissé en place.
fn lire_marque(chemin: &Path) -> Result<bool, Erreur> {
    if !existe(chemin)? {
        return Ok(false);
    }
    let mut texte = String::new();
    ouvrir_lecture(chemin)?
        .take(64)
        .read_to_string(&mut texte)
        .map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    if texte == MARQUE_CLASSIQUE {
        Ok(true)
    } else {
        Err(Erreur::new("marque de transport illisible : laissé en place"))
    }
}

fn est_dossier(chemin: &Path) -> bool {
    std::fs::symlink_metadata(chemin).is_ok_and(|m| m.is_dir())
}

fn existe(chemin: &Path) -> Result<bool, Erreur> {
    match std::fs::symlink_metadata(chemin) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(Erreur::new(format!("{} n'est pas un fichier ordinaire", chemin.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Erreur::new(format!("{} : {e}", chemin.display()))),
    }
}

/// Ouvre un fichier ordinaire en lecture, sans suivre un lien symbolique.
fn ouvrir_lecture(chemin: &Path) -> Result<File, Erreur> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let f = options.open(chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    let meta = f.metadata().map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    if !meta.is_file() {
        return Err(Erreur::new(format!("{} n'est pas un fichier ordinaire", chemin.display())));
    }
    Ok(f)
}

/// Taille et empreinte d'un fichier ; si `copie` est donné, le contenu y est écrit au passage.
fn lire_et_hacher(source: &mut File, mut copie: Option<&mut File>) -> Result<(u64, String), Erreur> {
    let mut hachage = Sha256::new();
    let mut taille: u64 = 0;
    let mut tampon = vec![0u8; 64 * 1024];
    loop {
        let n = source.read(&mut tampon).map_err(|e| Erreur::new(format!("lecture : {e}")))?;
        if n == 0 {
            break;
        }
        let morceau = tampon.get(..n).ok_or_else(|| Erreur::new("lecture incohérente"))?;
        hachage.update(morceau);
        if let Some(f) = copie.as_deref_mut() {
            f.write_all(morceau).map_err(|e| Erreur::new(format!("écriture : {e}")))?;
        }
        taille = taille
            .checked_add(u64::try_from(n).map_err(|_| Erreur::new("taille"))?)
            .ok_or_else(|| Erreur::new("taille"))?;
    }
    Ok((taille, hex(hachage.finalize().as_slice())))
}

fn chemin_partiel(chemin: &Path) -> PathBuf {
    let mut s = chemin.as_os_str().to_owned();
    s.push(".partiel");
    PathBuf::from(s)
}

/// Écrit un nouveau fichier lisible par le destinataire (0644 dans une boîte que seuls lui et le facteur
/// traversent) : sous un nom en `.partiel`, synchronisé, puis renommé. `ecrire` remplit le fichier.
fn creer_puis_renommer<T>(chemin: &Path, ecrire: impl FnOnce(&mut File) -> Result<T, Erreur>) -> Result<T, Erreur> {
    let partiel = chemin_partiel(chemin);
    // Une copie partielle laissée par une tournée interrompue est la nôtre : on la refait.
    if existe(&partiel)? {
        std::fs::remove_file(&partiel).map_err(|e| Erreur::new(format!("{} : {e}", partiel.display())))?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o644).custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = options.open(&partiel).map_err(|e| Erreur::new(format!("{} : {e}", partiel.display())))?;
    let resultat = (|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // Indépendant du masque du processus.
            f.set_permissions(std::fs::Permissions::from_mode(0o644))
                .map_err(|e| Erreur::new(format!("droits : {e}")))?;
        }
        let valeur = ecrire(&mut f)?;
        f.sync_all().map_err(|e| Erreur::new(format!("synchronisation : {e}")))?;
        std::fs::rename(&partiel, chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
        Ok(valeur)
    })();
    if resultat.is_err() {
        let _ = std::fs::remove_file(&partiel);
    }
    resultat
}

pub(crate) fn synchroniser(dossier: &Path) -> Result<(), Erreur> {
    File::open(dossier).and_then(|d| d.sync_all()).map_err(|e| Erreur::new(format!("{} : {e}", dossier.display())))
}

/// Met `source` dans la boîte d'entrée sous `cible`, ou retrouve une remise déjà faite. Rend taille et empreinte.
fn livrer(source: &Path, cible: &Path) -> Result<(u64, String), Erreur> {
    // Le fichier est là : un reste d'une copie interrompue à côté ne servira plus.
    let reste = chemin_partiel(cible);
    if existe(cible)? && existe(&reste)? {
        std::fs::remove_file(&reste).map_err(|e| Erreur::new(format!("{} : {e}", reste.display())))?;
    }
    match (existe(source)?, existe(cible)?) {
        (true, false) => {
            let mut s = ouvrir_lecture(source)?;
            creer_puis_renommer(cible, |f| lire_et_hacher(&mut s, Some(f)))
        }
        (true, true) => {
            let deja = lire_et_hacher(&mut ouvrir_lecture(cible)?, None)?;
            let source = lire_et_hacher(&mut ouvrir_lecture(source)?, None)?;
            if deja == source {
                Ok(deja)
            } else {
                Err(Erreur::new("un autre fichier du même identifiant est déjà dans la boîte d'entrée"))
            }
        }
        (false, true) => lire_et_hacher(&mut ouvrir_lecture(cible)?, None),
        (false, false) => Err(Erreur::new("fichier introuvable")),
    }
}

/// Ce qui est lu d'un fichier pour juger son en-tête : la taille maximale d'un en-tête, plus un octet.
const DEBUT_LU: u64 = 64 * 1024 + 1;

/// Revérifie l'en-tête age d'un fichier déposé, comme `plisur-sftp` l'a fait à son arrivée : un `plisur-sftp` détourné ne
/// doit pas pouvoir faire remettre, avec un accusé, un fichier en clair ou chiffré sans post-quantique.
fn entete_refuse(chemin: &Path) -> Result<Option<&'static str>, Erreur> {
    let mut debut = Vec::new();
    ouvrir_lecture(chemin)?
        .take(DEBUT_LU)
        .read_to_end(&mut debut)
        .map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    Ok(match verifier_entete_pq(&debut) {
        EntetePq::Conforme(_) => None,
        EntetePq::Incomplet => Some("en-tête age incomplet"),
        EntetePq::Refuse(raison) => Some(raison),
    })
}

/// Finit le nettoyage d'une remise déjà inscrite et accusée, quand la coupure est tombée entre l'effacement du manifeste
/// et celui du contenu et que le destinataire a retiré ses fichiers depuis : il n'y a plus rien à livrer ni à comparer
/// chez lui. Rend `false` si ce n'est pas ce cas.
fn finir_nettoyage(boite: &Path, contenu: &str, marque: &str, inscrit: &Maillon) -> Result<bool, Erreur> {
    let contenu = boite.join(contenu);
    let (_, sha) = lire_et_hacher(&mut ouvrir_lecture(&contenu)?, None)?;
    if sha != inscrit.remise.sha256 {
        return Ok(false);
    }
    let marque = boite.join(marque);
    for p in [&marque, &contenu] {
        if existe(p)? {
            std::fs::remove_file(p).map_err(|e| Erreur::new(format!("{} : {e}", p.display())))?;
        }
    }
    synchroniser(boite)?;
    Ok(true)
}

fn remettre(
    vu: &Vu,
    boite: &Path,
    chemins: &Chemins,
    journal: &mut Journal,
    recu: &mut BTreeMap<String, u64>,
    cle: &Cle,
    maintenant: u64,
) -> Result<Issue, Erreur> {
    let config = Configuration::new(&chemins.config);
    let relations = config.relations(&vu.deposant).map_err(|_| Erreur::new("relations du déposant illisibles"))?;
    if !relations.contains(&vu.destinataire) {
        return Ok(Issue::Retenu("relation retirée"));
    }
    let quota = match config.profil(&vu.destinataire) {
        Ok(p) if p.reception => p.quota,
        Ok(_) => return Ok(Issue::Retenu("le destinataire ne reçoit plus de fichiers")),
        Err(_) => return Ok(Issue::Retenu("destinataire inconnu")),
    };
    let entree = chemins.comptes.join(&vu.destinataire).join("entree");
    let accuses = chemins.comptes.join(&vu.deposant).join("accuses");
    if !est_dossier(&entree) {
        return Ok(Issue::Retenu("boîte d'entrée du destinataire absente"));
    }
    if !est_dossier(&accuses) {
        return Ok(Issue::Retenu("boîte des accusés du déposant absente"));
    }
    let contenu = format!("{}.age", vu.id);
    let manifeste = format!("{}.manifeste.age", vu.id);
    let marque = format!("{}{SUFFIXE_TRANSPORT}", vu.id);
    let deja = journal.remise(&vu.id).cloned();
    let classique = match &deja {
        Some(m) => m.remise.classique,
        None => lire_marque(&boite.join(&marque))?,
    };
    if deja.is_none() && !existe(&boite.join(&manifeste))? {
        return Err(Erreur::new("dépôt sans manifeste : laissé en place"));
    }
    if let Some(inscrit) = &deja
        && existe(&accuses.join(format!("{}.accuse", vu.id)))?
        && !existe(&boite.join(&manifeste))?
        && !existe(&entree.join(&manifeste))?
        && finir_nettoyage(boite, &contenu, &marque, inscrit)?
    {
        return Ok(Issue::Remis);
    }
    for nom in [&manifeste, &contenu] {
        let source = boite.join(nom);
        if existe(&source)?
            && let Some(raison) = entete_refuse(&source)?
        {
            return Ok(Issue::Retenu(raison));
        }
    }

    // Plafond de la boîte d'entrée (EXG-16), pour un dépôt neuf seulement : une remise commencée se finit. Ce qui
    // attend reste dans la sortie du déposant et part dès que le destinataire a retiré ses fichiers.
    if deja.is_none() && !existe(&entree.join(&manifeste))? {
        let taille_de = |nom: &String| std::fs::symlink_metadata(boite.join(nom)).map_or(0, |m| m.len());
        let taille = taille_de(&contenu).saturating_add(taille_de(&manifeste));
        let occupe = recu.entry(vu.destinataire.clone()).or_insert_with(|| occupation(&entree).0);
        if occupe.saturating_add(taille) > quota {
            return Ok(Issue::Retenu("boîte d'entrée du destinataire pleine (plafond de son compte)"));
        }
        *occupe = occupe.saturating_add(taille);
    }

    // Manifeste d'abord : le destinataire ne voit jamais un contenu sans son manifeste.
    let (_, sha_manifeste) = livrer(&boite.join(&manifeste), &entree.join(&manifeste))?;
    let (taille, sha) = livrer(&boite.join(&contenu), &entree.join(&contenu))?;
    synchroniser(&entree)?;

    let remise = Remise {
        id: vu.id.clone(),
        deposant: vu.deposant.clone(),
        destinataire: vu.destinataire.clone(),
        taille,
        sha256: sha.clone(),
        sha256_manifeste: sha_manifeste.clone(),
        classique,
    };
    let maillon: Maillon = match deja {
        Some(m) if m.remise == remise => m,
        Some(_) => return Err(Erreur::new("déjà inscrite au journal avec d'autres valeurs : laissé en place")),
        None => journal.ajouter(remise, maintenant)?,
    };

    let fichier_accuse = accuses.join(format!("{}.accuse", vu.id));
    if !existe(&fichier_accuse)? {
        let accuse = Accuse {
            id: vu.id.clone(),
            deposant: vu.deposant.clone(),
            destinataire: vu.destinataire.clone(),
            taille,
            sha256: sha,
            sha256_manifeste: sha_manifeste,
            remis_le: maillon.horodatage,
            maillon: maillon.numero,
            empreinte_maillon: maillon.empreinte,
            classique,
        };
        let texte = accuse.signer(cle)?;
        creer_puis_renommer(&fichier_accuse, |f| {
            f.write_all(texte.as_bytes()).map_err(|e| Erreur::new(format!("accusé : {e}")))
        })?;
        synchroniser(&accuses)?;
    }

    for nom in [&manifeste, &marque, &contenu] {
        let p = boite.join(nom);
        if existe(&p)? {
            std::fs::remove_file(&p).map_err(|e| Erreur::new(format!("{} : {e}", p.display())))?;
        }
    }
    synchroniser(boite)?;
    Ok(Issue::Remis)
}
