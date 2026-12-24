//! Accusés de réception, côté déposant : le facteur du serveur signe un accusé (Ed25519 + ML-DSA-65) pour chaque
//! dépôt remis, avec l'empreinte du chiffré, le destinataire, l'heure et le maillon du journal (doc 04 § 3). Le client
//! les télécharge de `/accuses`, les vérifie avec la clé publique du facteur que l'administrateur lui a donnée
//! (`plisur serveur cle-accuses`), et les rapproche de ses envois par l'empreinte de chaque chiffré déposé, gardée au
//! moment du dépôt (`depots.txt`).
//!
//! Un accusé arrivé par la dérogation D9 le dit (`transport: classique`) : le client le signale au déposant.
//!
//! Les accusés sont la preuve de l'expéditeur : rien ne les efface d'office (ticket #38). [`ranger`] les retire du
//! poste sur sa demande, envoi par envoi, avec leurs lignes de `depots.txt` ; leurs noms vont dans
//! `accuses_ranges.txt` pour que [`relever`] ne les retélécharge pas tant que le serveur les garde.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use plisur_facteur::accuse::{self, TAILLE_MAX};
use plisur_facteur::cle::Publique;

use crate::ssh::Connexion;
use crate::{Erreur, dossier};

/// Clés publiques du facteur, une par ligne (les anciennes restent : une rotation ne rend pas les accusés illisibles).
pub const FICHIER_CLES: &str = "cles_accuses.txt";
/// Dépôts faits sur le serveur : `<nom du dépôt> <SHA-256 du chiffré>` par ligne.
pub const FICHIER_DEPOTS: &str = "depots.txt";
/// Accusés téléchargés.
pub const DOSSIER: &str = "accuses";
/// Accusés rangés : un nom de fichier par ligne, ceux que le serveur montre encore.
pub const FICHIER_RANGES: &str = "accuses_ranges.txt";
/// Un jour, en secondes.
const JOUR: u64 = 86_400;

fn erreur(e: &plisur_facteur::Erreur) -> Erreur {
    Erreur::new(e.to_string())
}

/// Ajoute la clé publique du facteur lue dans `source` (telle que l'administrateur la donne : la ligne
/// `plisur-accuses-hybride:…`). Rend la clé et dit si elle était déjà connue.
pub fn ajouter_cle(dossier_client: &Path, source: &str) -> Result<(Publique, bool), Erreur> {
    let cle = Publique::depuis_texte(source).map_err(|e| erreur(&e))?;
    let mut cles = cles(dossier_client)?;
    if cles.contains(&cle) {
        return Ok((cle, true));
    }
    cles.push(cle.clone());
    let texte: String = cles.iter().map(|c| format!("{}\n", c.texte())).collect();
    dossier::preparer(dossier_client)?;
    dossier::ecrire_prive(&dossier_client.join(FICHIER_CLES), texte.as_bytes(), false)?;
    Ok((cle, false))
}

/// Les clés publiques du facteur connues de ce poste.
pub fn cles(dossier_client: &Path) -> Result<Vec<Publique>, Erreur> {
    let f = dossier_client.join(FICHIER_CLES);
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(Vec::new());
    }
    dossier::lire(&f)?.lines().map(|l| Publique::depuis_texte(l).map_err(|e| erreur(&e))).collect()
}

/// Garde l'empreinte d'un chiffré déposé (appelé après chaque dépôt réussi).
pub fn noter_depot(dossier_client: &Path, nom: &str, sha256: &str) -> Result<(), Erreur> {
    let f = dossier_client.join(FICHIER_DEPOTS);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut fichier = options.open(&f).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))?;
    fichier
        .write_all(format!("{nom} {sha256}\n").as_bytes())
        .and_then(|()| fichier.sync_all())
        .map_err(|e| Erreur::new(format!("{} : {e}", f.display())))
}

/// Ce que veut dire un envoi dont une partie a voyagé par la dérogation D9, et quoi faire.
pub const AVERTISSEMENT_CLASSIQUE: &str = "une partie a voyagé par la dérogation D9, sans échange de clés \
     post-quantique ; le fichier, lui, restait chiffré post-quantique de bout en bout : seuls les échanges autour \
     (comptes, tailles, heures) étaient exposés. Demandez à l'administrateur pourquoi la dérogation était utilisée";

/// Ce que disent les accusés d'un envoi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Dépôts faits pour cet envoi (morceaux et manifeste).
    pub deposes: u64,
    /// Dépôts dont un accusé signé et vérifié dit la remise.
    pub remis: u64,
    /// Destinataire (compte) d'après les accusés.
    pub destinataire: String,
    /// Dernier maillon du journal cité.
    pub maillon: u64,
    /// Un dépôt au moins est arrivé par la dérogation D9.
    pub classique: bool,
}

/// Le relevé des accusés : par envoi, les accusés qui ne correspondent à rien de ce poste, et ceux refusés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Releve {
    /// Par identifiant d'envoi.
    pub envois: BTreeMap<String, Bilan>,
    /// Accusés valides qui ne correspondent à aucun dépôt de ce poste (dépôt mode A, autre poste).
    pub autres: Vec<String>,
    /// Accusés refusés (signature fausse, clé inconnue, forme), et pourquoi.
    pub refuses: Vec<(String, String)>,
    /// Accusés téléchargés cette fois.
    pub telecharges: u64,
}

/// Les noms des accusés rangés (fichier absent : aucun) ; une ligne qui n'est pas un nom de fichier est sautée.
fn ranges(dossier_client: &Path) -> Result<BTreeSet<String>, Erreur> {
    let f = dossier_client.join(FICHIER_RANGES);
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(BTreeSet::new());
    }
    Ok(dossier::lire_au_plus(&f, 1 << 22)?
        .lines()
        .filter(|l| crate::nom::nom_de_fichier_valide(l))
        .map(str::to_owned)
        .collect())
}

fn ecrire_ranges(dossier_client: &Path, noms: &BTreeSet<String>) -> Result<(), Erreur> {
    let texte: String = noms.iter().map(|n| format!("{n}\n")).collect();
    dossier::ecrire_prive(&dossier_client.join(FICHIER_RANGES), texte.as_bytes(), false)
}

/// Télécharge les accusés nouveaux de `/accuses` dans le dossier du client, puis fait le relevé de tous. Un accusé
/// rangé n'est pas retéléchargé ; la liste des rangés ne garde que ceux que le serveur montre encore.
pub fn relever(connexion: &mut Connexion, dossier_client: &Path) -> Result<Releve, Erreur> {
    let local = dossier_client.join(DOSSIER);
    dossier::preparer(dossier_client)?;
    dossier::preparer(&local)?;
    let ranges = ranges(dossier_client)?;
    let mut encore = BTreeSet::new();
    let mut telecharges = 0u64;
    for recu in connexion.liste("/accuses")? {
        let max = u64::try_from(TAILLE_MAX).unwrap_or(u64::MAX);
        if !crate::nom::nom_de_fichier_valide(&recu.nom) || recu.taille > max {
            return Err(Erreur::new(format!("nom ou taille refusés venant du serveur : {:?}", recu.nom)));
        }
        if ranges.contains(&recu.nom) {
            encore.insert(recu.nom);
            continue;
        }
        let cible = local.join(&recu.nom);
        if std::fs::symlink_metadata(&cible).is_ok() {
            continue;
        }
        let contenu = connexion.lire("/accuses", &recu.nom, recu.taille)?;
        dossier::ecrire_prive(&cible, &contenu, true)?;
        telecharges = telecharges.saturating_add(1);
    }
    if encore != ranges {
        ecrire_ranges(dossier_client, &encore)?;
    }
    let mut r = releve(dossier_client)?;
    r.telecharges = telecharges;
    Ok(r)
}

/// Ce que [`ranger`] a retiré du poste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rangement {
    /// Envois entièrement remis dont les accusés et les lignes de `depots.txt` ont été retirés.
    pub envois: Vec<String>,
    /// Accusés valides d'autres dépôts (mode A, autre poste) retirés.
    pub autres: u64,
    /// Accusés retirés en tout.
    pub accuses: u64,
    /// États d'envoi (`envois/<id>.txt`) des envois rangés, retirés : terminés et remis, ils ne servent plus (#51).
    pub etats: u64,
}

/// Range (retire du poste) les accusés des envois entièrement remis dont le dernier accusé a plus de `jours` jours,
/// avec leurs lignes de `depots.txt`, et les accusés valides d'autres dépôts aussi anciens. Jamais un envoi pas
/// entièrement remis, ni un accusé refusé (signature fausse, clé inconnue) : ils restent, pour qu'on les examine.
/// Ordre sûr : les noms rangés d'abord, puis `depots.txt`, puis les accusés ; une coupure ne fait jamais revenir un
/// envoi « en attente ».
pub fn ranger(dossier_client: &Path, jours: u32, maintenant: u64) -> Result<Rangement, Erreur> {
    let cles = cles(dossier_client)?;
    if cles.is_empty() {
        return Err(Erreur::new("aucune clé du facteur : les accusés ne peuvent pas être vérifiés, rien rangé"));
    }
    let avant = maintenant.saturating_sub(u64::from(jours).saturating_mul(JOUR));
    let f_depots = dossier_client.join(FICHIER_DEPOTS);
    let lignes: Vec<String> = if std::fs::symlink_metadata(&f_depots).is_ok() {
        dossier::lire(&f_depots)?.lines().map(str::to_owned).collect()
    } else {
        Vec::new()
    };
    // Envoi de chaque empreinte déposée, et empreintes déposées de chaque envoi.
    let mut envoi_de: BTreeMap<String, String> = BTreeMap::new();
    let mut deposees: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for ligne in &lignes {
        let Some((nom, sha)) = ligne.split_once(' ') else { continue };
        let Some(envoi) = nom.split('.').next() else { continue };
        envoi_de.entry(sha.to_owned()).or_insert_with(|| envoi.to_owned());
        deposees.entry(envoi.to_owned()).or_default().insert(sha.to_owned());
    }
    // Accusés valides : par envoi, les empreintes remises, l'heure de la dernière remise et les fichiers.
    struct Vus {
        remises: BTreeSet<String>,
        dernier: u64,
        fichiers: Vec<PathBuf>,
    }
    let mut par_envoi: BTreeMap<String, Vus> = BTreeMap::new();
    let mut autres: Vec<PathBuf> = Vec::new();
    let local = dossier_client.join(DOSSIER);
    let mut fichiers: Vec<PathBuf> = match std::fs::read_dir(&local) {
        Ok(e) => e.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    };
    fichiers.sort();
    for chemin in fichiers {
        let Ok(v) = dossier::lire(&chemin).and_then(|t| accuse::verifier(&t, &cles).map_err(|e| erreur(&e))) else {
            continue;
        };
        let a = v.accuse;
        match envoi_de.get(&a.sha256) {
            Some(envoi) => {
                let vus = par_envoi.entry(envoi.clone()).or_insert_with(|| Vus {
                    remises: BTreeSet::new(),
                    dernier: 0,
                    fichiers: Vec::new(),
                });
                vus.remises.insert(a.sha256);
                vus.dernier = vus.dernier.max(a.remis_le);
                vus.fichiers.push(chemin);
            }
            None if a.remis_le <= avant => autres.push(chemin),
            None => {}
        }
    }
    let mut r = Rangement::default();
    let mut a_effacer: Vec<PathBuf> = Vec::new();
    for (envoi, vus) in par_envoi {
        let complet = deposees.get(&envoi).is_some_and(|d| !d.is_empty() && *d == vus.remises);
        // « Depuis plus de N jours » : la remise date d'au moins N jours (0 : toute remise, même de la seconde).
        if complet && vus.dernier <= avant {
            a_effacer.extend(vus.fichiers);
            r.envois.push(envoi);
        }
    }
    r.autres = u64::try_from(autres.len()).unwrap_or(u64::MAX);
    a_effacer.extend(autres);
    if a_effacer.is_empty() {
        return Ok(r);
    }
    // 1. Les noms rangés : ils ne seront pas retéléchargés.
    let mut noms = ranges(dossier_client)?;
    noms.extend(a_effacer.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()));
    ecrire_ranges(dossier_client, &noms)?;
    // 2. depots.txt sans les lignes des envois rangés.
    let gardees: String = lignes
        .iter()
        .filter(|l| {
            let envoi = l.split_once(' ').and_then(|(nom, _)| nom.split('.').next());
            !envoi.is_some_and(|e| r.envois.iter().any(|x| x == e))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    if !r.envois.is_empty() {
        dossier::ecrire_prive(&f_depots, gardees.as_bytes(), false)?;
    }
    // 2 bis. L'état de ces envois (`envois/<id>.txt`) : terminés et remis, il ne sert plus (#51).
    for envoi in &r.envois {
        if envoi.is_empty() || !envoi.bytes().all(|b| b.is_ascii_alphanumeric()) {
            continue;
        }
        let f = dossier_client.join(crate::envoi::DOSSIER).join(format!("{envoi}.txt"));
        match std::fs::remove_file(&f) {
            Ok(()) => r.etats = r.etats.saturating_add(1),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Erreur::new(format!("{} : {e}", f.display()))),
        }
    }
    // 3. Les accusés.
    for p in &a_effacer {
        std::fs::remove_file(p).map_err(|e| Erreur::new(format!("{} : {e}", p.display())))?;
        r.accuses = r.accuses.saturating_add(1);
    }
    Ok(r)
}

/// Le relevé des accusés déjà sur le poste.
pub fn releve(dossier_client: &Path) -> Result<Releve, Erreur> {
    let cles = cles(dossier_client)?;
    if cles.is_empty() {
        return Err(Erreur::new(
            "aucune clé du facteur : demandez-la à l'administrateur (plisur-admin facteur preparer l'affiche, \
             fichier /etc/plisur/facteur/cle_accuses.pub), puis plisur serveur cle-accuses <fichier>",
        ));
    }
    // Les dépôts de ce poste, par empreinte du chiffré.
    let mut par_empreinte: BTreeMap<String, String> = BTreeMap::new();
    let mut r = Releve::default();
    let f = dossier_client.join(FICHIER_DEPOTS);
    if std::fs::symlink_metadata(&f).is_ok() {
        for ligne in dossier::lire(&f)?.lines() {
            let Some((nom, sha)) = ligne.split_once(' ') else { continue };
            let Some(envoi) = nom.split('.').next() else { continue };
            if par_empreinte.insert(sha.to_owned(), envoi.to_owned()).is_none() {
                let b = r.envois.entry(envoi.to_owned()).or_default();
                b.deposes = b.deposes.saturating_add(1);
            }
        }
    }
    let local = dossier_client.join(DOSSIER);
    let mut fichiers: Vec<PathBuf> = match std::fs::read_dir(&local) {
        Ok(e) => e.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
        Err(_) => Vec::new(),
    };
    fichiers.sort();
    let mut vus = Vec::new();
    for chemin in fichiers {
        let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let v = dossier::lire(&chemin).and_then(|t| accuse::verifier(&t, &cles).map_err(|e| erreur(&e)));
        match v {
            Ok(v) => {
                let a = v.accuse;
                if vus.contains(&a.sha256) {
                    continue;
                }
                vus.push(a.sha256.clone());
                match par_empreinte.get(&a.sha256).and_then(|envoi| r.envois.get_mut(envoi)) {
                    Some(b) => {
                        b.remis = b.remis.saturating_add(1);
                        b.destinataire = a.destinataire;
                        b.maillon = b.maillon.max(a.maillon);
                        b.classique |= a.classique;
                    }
                    None => r.autres.push(a.id),
                }
            }
            Err(e) => r.refuses.push((nom, e.to_string())),
        }
    }
    Ok(r)
}

/// Relevé d'un export des accusés (CSV, séparateur `;` comme l'attend un tableur réglé en français).
pub const EXPORT_RELEVE: &str = "releve.csv";
/// Les accusés signés d'un export, tels que le serveur les a donnés.
pub const EXPORT_ACCUSES: &str = "accuses";
const EXPORT_LISEZ_MOI: &str = "lisez_moi.txt";
const ENTETE_RELEVE: &str = "envoi;fichier;depot;sha256_chiffre;destinataire;remis_le_utc;maillon;transport;accuse";

/// Ce qu'un export des accusés a écrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// Le dossier écrit.
    pub dossier: PathBuf,
    /// Accusés exportés.
    pub accuses: u64,
    /// Envois concernés.
    pub envois: u64,
}

/// Un champ du relevé : entre guillemets s'il contient `;`, `"` ou une fin de ligne ; précédé d'une apostrophe s'il
/// commence comme une formule (`=`, `+`, `-`, `@`), pour qu'un tableur l'affiche sans l'exécuter.
fn champ_csv(texte: &str) -> String {
    let t = if texte.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{texte}") } else { texte.to_owned() };
    if t.contains([';', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t }
}

/// Exporte les accusés vérifiés des envois de ce poste dans un nouveau dossier sous `vers`
/// (`accuses_plisur_<date>`) : les accusés signés tels quels, les clés publiques du facteur, `releve.csv` (une ligne
/// par accusé : envoi, fichier, dépôt, empreinte du chiffré, destinataire, heure de remise, maillon du journal,
/// transport) et `lisez_moi.txt`, qui dit comment le vérifier (`plisur accuses verifier <dossier>`). `noms` : le nom du
/// fichier de chaque envoi. Rien n'est retiré du poste ; un accusé refusé ou d'un autre poste n'est pas exporté.
pub fn exporter(
    dossier_client: &Path,
    vers: &Path,
    noms: &BTreeMap<String, String>,
    maintenant: u64,
) -> Result<Export, Erreur> {
    let cles = cles(dossier_client)?;
    if cles.is_empty() {
        return Err(Erreur::new("aucune clé du facteur : les accusés ne peuvent pas être vérifiés, rien exporté"));
    }
    if !std::fs::metadata(vers).is_ok_and(|m| m.is_dir()) {
        return Err(Erreur::new(format!("{} : un dossier existant est attendu", vers.display())));
    }
    let mut depots: BTreeMap<String, String> = BTreeMap::new();
    let f = dossier_client.join(FICHIER_DEPOTS);
    if std::fs::symlink_metadata(&f).is_ok() {
        for ligne in dossier::lire_au_plus(&f, 1 << 24)?.lines() {
            if let Some((nom, sha)) = ligne.split_once(' ') {
                depots.entry(sha.to_owned()).or_insert_with(|| nom.to_owned());
            }
        }
    }
    let mut fichiers: Vec<PathBuf> = match std::fs::read_dir(dossier_client.join(DOSSIER)) {
        Ok(e) => e.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
        Err(_) => Vec::new(),
    };
    fichiers.sort();
    let (mut releve, mut copies, mut envois, mut vus) =
        (format!("{ENTETE_RELEVE}\n"), Vec::new(), BTreeSet::new(), BTreeSet::new());
    for chemin in fichiers {
        let Ok(texte) = dossier::lire_au_plus(&chemin, u64::try_from(TAILLE_MAX).unwrap_or(u64::MAX)) else { continue };
        let Ok(v) = accuse::verifier(&texte, &cles) else { continue };
        let a = v.accuse;
        let Some(depot) = depots.get(&a.sha256) else { continue };
        if !vus.insert(a.sha256.clone()) {
            continue;
        }
        let envoi = depot.split('.').next().unwrap_or_default().to_owned();
        let fichier = noms.get(&envoi).map(String::as_str).unwrap_or_default();
        let transport = if a.classique { "classique (D9)" } else { "post-quantique" };
        // Rangé sous un nom de l'export, sans rien de ce que le serveur a choisi.
        let nom = format!("accuse_{:04}.txt", copies.len().saturating_add(1));
        let (remis_le, maillon, accuse_nom) =
            (crate::date::iso_utc(a.remis_le), a.maillon.to_string(), format!("{EXPORT_ACCUSES}/{nom}"));
        let colonnes: [&str; 9] =
            [envoi.as_str(), fichier, depot, &a.sha256, &a.destinataire, &remis_le, &maillon, transport, &accuse_nom];
        let ligne: Vec<String> = colonnes.iter().map(|c| champ_csv(c)).collect();
        releve.push_str(&ligne.join(";"));
        releve.push('\n');
        envois.insert(envoi);
        copies.push((nom, texte));
    }
    if copies.is_empty() {
        return Err(Erreur::new("aucun accusé vérifié de ce poste à exporter : relevez d'abord les accusés"));
    }
    let (a, mo, j, h, mi, _) = crate::date::civile(maintenant);
    let sortie = crate::ouverture::nom_libre(vers, &format!("accuses_plisur_{a:04}{mo:02}{j:02}_{h:02}{mi:02}"))?;
    let ecrit = |e: std::io::Error, p: &Path| Erreur::new(format!("{} : {e}", p.display()));
    std::fs::create_dir(&sortie).map_err(|e| ecrit(e, &sortie))?;
    let dedans = sortie.join(EXPORT_ACCUSES);
    std::fs::create_dir(&dedans).map_err(|e| ecrit(e, &dedans))?;
    for (nom, texte) in &copies {
        dossier::ecrire_prive(&dedans.join(nom), texte.as_bytes(), true)?;
    }
    let cles_texte: String = cles.iter().map(|c| format!("{}\n", c.texte())).collect();
    dossier::ecrire_prive(&sortie.join(FICHIER_CLES), cles_texte.as_bytes(), true)?;
    dossier::ecrire_prive(&sortie.join(EXPORT_RELEVE), releve.as_bytes(), true)?;
    let lisez_moi = format!(
        "Accusés de réception Plisur, exportés le {} (UTC)\n\n\
         {} : un accusé signé par le facteur du serveur pour chaque dépôt remis (Ed25519 et ML-DSA-65).\n\
         {FICHIER_CLES} : la clé publique du facteur ; comparez son identifiant avec celui que l'administrateur du \
         serveur lit (plisur-admin facteur preparer).\n\
         {EXPORT_RELEVE} : une ligne par accusé (envoi, fichier, dépôt, empreinte SHA-256 du chiffré, destinataire, \
         heure de remise en UTC, maillon du journal du serveur, transport).\n\n\
         Vérifier, sans rien d'autre que le client Plisur (logiciel libre) : plisur accuses verifier <ce dossier>\n\
         Chaque accusé est vérifié avec la clé, et chaque ligne du relevé comparée à son accusé.\n",
        crate::date::iso_utc(maintenant),
        EXPORT_ACCUSES
    );
    dossier::ecrire_prive(&sortie.join(EXPORT_LISEZ_MOI), lisez_moi.as_bytes(), true)?;
    Ok(Export {
        dossier: sortie,
        accuses: u64::try_from(copies.len()).unwrap_or(u64::MAX),
        envois: u64::try_from(envois.len()).unwrap_or(u64::MAX),
    })
}

/// Vérifie un export des accusés (`dossier`, écrit par [`exporter`]) : chaque accusé avec les clés du facteur de
/// l'export, chaque ligne du relevé contre son accusé (empreinte, destinataire, heure, maillon, transport). Rend le
/// compte rendu ; refuse au premier écart.
pub fn verifier_export(dossier_export: &Path) -> Result<String, Erreur> {
    let cles: Vec<Publique> = dossier::lire(&dossier_export.join(FICHIER_CLES))?
        .lines()
        .map(|l| Publique::depuis_texte(l).map_err(|e| erreur(&e)))
        .collect::<Result<_, _>>()?;
    if cles.is_empty() {
        return Err(Erreur::new("export sans clé du facteur"));
    }
    let releve = dossier::lire_au_plus(&dossier_export.join(EXPORT_RELEVE), 1 << 24)?;
    let mut lignes = releve.lines();
    if lignes.next() != Some(ENTETE_RELEVE) {
        return Err(Erreur::new(format!("{EXPORT_RELEVE} : en-tête inattendu")));
    }
    let (mut n, mut envois) = (0u64, BTreeSet::new());
    for (i, ligne) in lignes.enumerate() {
        let numero = i.saturating_add(2);
        let faute = |quoi: &str| Erreur::new(format!("{EXPORT_RELEVE}, ligne {numero} : {quoi}"));
        // Les champs vérifiés ne contiennent ni `;` ni guillemet : le fichier (entre guillemets s'il le faut) est le
        // seul champ libre, avant eux ; on lit donc les champs depuis la fin.
        let champs: Vec<&str> = ligne.rsplitn(8, ';').collect();
        let [accuse_nom, transport, maillon, remis_le, destinataire, sha256, _depot, _envoi_et_fichier] =
            champs.as_slice()
        else {
            return Err(faute("ligne incomplète"));
        };
        let nom = accuse_nom.strip_prefix(&format!("{EXPORT_ACCUSES}/")).ok_or_else(|| faute("accusé introuvable"))?;
        if !crate::nom::nom_de_fichier_valide(nom) {
            return Err(faute("nom d'accusé refusé"));
        }
        let texte = dossier::lire_au_plus(
            &dossier_export.join(EXPORT_ACCUSES).join(nom),
            u64::try_from(TAILLE_MAX).unwrap_or(u64::MAX),
        )?;
        let a = accuse::verifier(&texte, &cles).map_err(|e| faute(&format!("accusé {nom} refusé : {e}")))?.accuse;
        let attendu = (
            a.sha256.as_str(),
            a.destinataire.as_str(),
            crate::date::iso_utc(a.remis_le),
            a.maillon.to_string(),
            if a.classique { "classique (D9)" } else { "post-quantique" },
        );
        if (*sha256, *destinataire, (*remis_le).to_owned(), (*maillon).to_owned(), *transport) != attendu {
            return Err(faute(&format!("ne correspond pas à l'accusé {nom}")));
        }
        envois.insert(ligne.split(';').next().unwrap_or_default().to_owned());
        n = n.saturating_add(1);
    }
    if n == 0 {
        return Err(Erreur::new("export vide"));
    }
    Ok(format!(
        "Export vérifié : {n} accusé(s) signé(s) par le facteur (clé {}), {} envoi(s) ; chaque ligne du relevé correspond \
         à son accusé.",
        cles.iter().map(Publique::identifiant).collect::<Vec<_>>().join(", "),
        envois.len()
    ))
}
