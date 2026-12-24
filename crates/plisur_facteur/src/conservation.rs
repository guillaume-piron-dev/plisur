//! Durées de conservation sur le serveur (ticket #38, doc 07 § 3, EXG-32).
//!
//! Réglages dans `/etc/plisur/conservation.txt`, en jours (absent : les valeurs par défaut, [`Reglages::DEFAUT`]) :
//!
//! ```text
//! # 0 : jamais effacé
//! fichiers = 30
//! traces = 365
//! ```
//!
//! - **fichiers** : un chiffré remis qui attend encore dans une boîte d'entrée (`entree/<id>.age` et son manifeste),
//!   ou un dépôt terminé retenu dans une sortie (relation retirée, destinataire qui ne reçoit plus), est effacé quand
//!   il n'a pas changé depuis ce nombre de jours. Un destinataire qui retire ses fichiers les efface lui-même : ce
//!   délai ne touche que les oubliés.
//! - **traces** : les maillons du journal plus anciens, et l'accusé rangé chez le déposant pour chacun, sont retirés.
//!   Jamais un élément encore utile à la vérification : le retrait s'arrête au premier maillon trop récent ou dont le
//!   fichier attend encore chez le destinataire ; un accusé part avec son maillon, jamais avant ; le journal garde
//!   une ancre (voir [`crate::journal`]). La CNIL recommande de garder les traces de six mois à un an.
//!
//! Lancé par `plisur-facteur conservation` (minuterie quotidienne `plisur-conservation.timer`), sous l'UID du facteur
//! et sous le verrou du journal : jamais pendant une tournée. Seuls des fichiers ordinaires aux noms de Plisur
//! (`<identifiant>.age`, `.manifeste.age`, `.transport`, `.accuse`) sont effacés, jamais en suivant un lien.

use std::collections::BTreeSet;
use std::path::Path;

use plisur_stockage::SUFFIXE_TRANSPORT;

use crate::journal::{Journal, Maillon};
use crate::tournee::{Chemins, age_de, sous_dossiers, synchroniser};
use crate::{Erreur, identifiant_valide};

/// Fichier des réglages, dans le dossier de configuration.
pub const FICHIER: &str = "conservation.txt";
/// Durée la plus longue acceptée, en jours (cent ans).
pub const JOURS_MAX: u32 = 36_500;
/// Taille maximale du fichier des réglages.
const TAILLE_MAX: u64 = 64 * 1024;
/// Un jour, en secondes.
const JOUR: u64 = 86_400;

/// Durées de conservation, en jours ; 0 : jamais effacé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reglages {
    /// Chiffrés jamais retirés (boîtes d'entrée) et dépôts retenus (sorties).
    pub fichiers: u32,
    /// Maillons du journal et accusés rangés chez les déposants.
    pub traces: u32,
}

fn jours(texte: &str) -> Option<u32> {
    let canonique = !texte.is_empty()
        && texte.len() <= 5
        && texte.bytes().all(|b| b.is_ascii_digit())
        && (texte == "0" || !texte.starts_with('0'));
    canonique.then(|| texte.parse::<u32>().ok()).flatten().filter(|j| *j <= JOURS_MAX)
}

impl Reglages {
    /// Trente jours pour un fichier oublié ; un an pour le journal et les accusés (haut de la fourchette de la CNIL).
    pub const DEFAUT: Reglages = Reglages { fichiers: 30, traces: 365 };

    /// Lit le texte du fichier des réglages : lignes `clé = jours`, commentaires `#`, chaque clé une fois au plus ;
    /// une clé absente garde sa valeur par défaut. Au moindre doute, refusé : rien n'est effacé sur une erreur de
    /// frappe.
    pub fn depuis_texte(texte: &str) -> Result<Reglages, Erreur> {
        let (mut fichiers, mut traces) = (None, None);
        for (i, brute) in texte.lines().enumerate() {
            let ligne = brute.trim();
            if ligne.is_empty() || ligne.starts_with('#') {
                continue;
            }
            let n = i.saturating_add(1);
            let (cle, valeur) =
                ligne.split_once('=').ok_or_else(|| Erreur::new(format!("ligne {n} : « clé = jours » attendu")))?;
            let valeur = jours(valeur.trim())
                .ok_or_else(|| Erreur::new(format!("ligne {n} : un nombre de jours de 0 à {JOURS_MAX} attendu")))?;
            let case = match cle.trim() {
                "fichiers" => &mut fichiers,
                "traces" => &mut traces,
                autre => {
                    return Err(Erreur::new(format!("ligne {n} : réglage inconnu « {} »", autre.escape_debug())));
                }
            };
            if case.replace(valeur).is_some() {
                return Err(Erreur::new(format!("ligne {n} : réglage donné deux fois")));
            }
        }
        Ok(Reglages {
            fichiers: fichiers.unwrap_or(Reglages::DEFAUT.fichiers),
            traces: traces.unwrap_or(Reglages::DEFAUT.traces),
        })
    }
}

/// Les réglages de `<config>/conservation.txt`, et s'ils viennent du fichier (absent : les valeurs par défaut).
pub fn lire(config: &Path) -> Result<(Reglages, bool), Erreur> {
    let f = config.join(FICHIER);
    let meta = match std::fs::symlink_metadata(&f) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((Reglages::DEFAUT, false)),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", f.display()))),
    };
    if !meta.is_file() {
        return Err(Erreur::new(format!("{} n'est pas un fichier ordinaire", f.display())));
    }
    if meta.len() > TAILLE_MAX {
        return Err(Erreur::new(format!("{} : trop long", f.display())));
    }
    let texte = std::fs::read_to_string(&f).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))?;
    Reglages::depuis_texte(&texte).map(|r| (r, true)).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))
}

/// Ce qu'une passe a fait.
#[derive(Debug, Default)]
pub struct Bilan {
    /// Chiffrés jamais retirés, effacés des boîtes d'entrée : (compte, identifiant).
    pub entrees: Vec<(String, String)>,
    /// Dépôts retenus, effacés des sorties : (déposant, destinataire, identifiant).
    pub retenus: Vec<(String, String, String)>,
    /// Numéros du premier et du dernier maillon retirés du journal, s'il y en a.
    pub maillons: Option<(u64, u64)>,
    /// Accusés retirés avec leur maillon.
    pub accuses: u64,
    /// Premier maillon gardé parce que le fichier qu'il inscrit attend encore : (numéro, destinataire).
    pub garde: Option<(u64, String)>,
    /// Ancre du journal après la passe : (numéro, empreinte).
    pub ancre: Option<(u64, String)>,
    /// Ce qui n'a pas pu être fait.
    pub erreurs: Vec<String>,
    /// Ligne coupée retirée du journal à l'ouverture, s'il y en avait une.
    pub journal_repare: Option<String>,
}

/// Heure de la dernière passe, à côté du journal : seconde depuis 1970, une ligne.
const FICHIER_PASSE: &str = "conservation.passe";
/// Écart le plus long accepté entre deux passes (la minuterie est quotidienne).
const SAUT_MAX: u64 = 7 * JOUR;
/// Recul toléré de l'heure (rattrapage d'une horloge un peu en avance), comme `plisur-admin verifier`.
const MARGE_RECUL: u64 = 120;

/// L'heure peut-elle commander un effacement ? Une horloge fausse au démarrage (hyperviseur, pile à plat) ferait effacer
/// d'un coup tout ce qui attend, le journal et les accusés. Rend la raison d'attendre, sinon rien :
///
/// - l'heure est antérieure à la dernière remise inscrite ou à la passe précédente ;
/// - plus de sept jours séparent les deux passes (saut d'horloge, ou serveur resté éteint) : la passe suivante, le
///   lendemain, effacera si l'heure a suivi son cours normal entre-temps.
///
/// L'heure de cette passe est notée dans tous les cas. L'appelant tient le verrou du journal.
pub fn heure_douteuse(chemins: &Chemins, maintenant: u64) -> Result<Option<String>, Erreur> {
    let dossier = chemins.journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
    let fichier = dossier.join(FICHIER_PASSE);
    let precedente = match std::fs::read_to_string(&fichier) {
        Ok(t) => t.trim_end().parse::<u64>().ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Erreur::new(format!("{} : {e}", fichier.display()))),
    };
    let derniere_remise = Journal::ouvrir(&chemins.journal)?.maillons().last().map(|m| m.horodatage);
    crate::journal::remplacer(&fichier, &format!("{maintenant}\n"))?;
    let limite = maintenant.saturating_add(MARGE_RECUL);
    Ok(if derniere_remise.is_some_and(|h| h > limite) {
        Some("l'heure du serveur est antérieure à la dernière remise du journal".to_owned())
    } else if precedente.is_some_and(|p| p > limite) {
        Some("l'heure du serveur a reculé depuis la passe précédente".to_owned())
    } else {
        let ecart = precedente.map(|p| maintenant.saturating_sub(p)).filter(|e| *e > SAUT_MAX);
        ecart.and_then(|e| e.checked_div(JOUR)).map(|jours| {
            format!(
                "{jours} jours depuis la passe précédente (heure fausse, ou serveur resté éteint) ; la passe de demain \
                 effacera si l'heure est restée juste"
            )
        })
    })
}

/// Applique les réglages à l'heure `maintenant`. L'appelant tient le verrou du journal. Un journal altéré arrête
/// tout avant le moindre effacement.
pub fn appliquer(chemins: &Chemins, r: Reglages, maintenant: u64) -> Result<Bilan, Erreur> {
    let mut journal = Journal::ouvrir(&chemins.journal)?;
    let mut bilan = Bilan { journal_repare: journal.reparation().map(str::to_owned), ..Bilan::default() };
    if r.fichiers > 0 {
        let limite = u64::from(r.fichiers).saturating_mul(JOUR);
        effacer_fichiers(&chemins.comptes, limite, maintenant, &mut bilan)?;
    }
    if r.traces > 0 {
        let avant = maintenant.saturating_sub(u64::from(r.traces).saturating_mul(JOUR));
        retirer_traces(&chemins.comptes, &mut journal, avant, &mut bilan)?;
    }
    bilan.ancre = journal.ancre().map(|a| (a.numero, a.empreinte.clone()));
    Ok(bilan)
}

/// Identifiants des dépôts d'une boîte qui n'ont pas changé depuis `limite` secondes : le contenu `<id>.age`, ou un
/// manifeste resté seul. Boîte absente : aucun.
fn vieux_depots(boite: &Path, limite: u64, maintenant: u64) -> Result<Vec<String>, Erreur> {
    let entrees = match std::fs::read_dir(boite) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", boite.display()))),
    };
    let mut ids = BTreeSet::new();
    for entree in entrees.flatten() {
        // `DirEntry::file_type` et `DirEntry::metadata` ne suivent pas les liens.
        let Ok(type_) = entree.file_type() else { continue };
        let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
        if !type_.is_file() {
            continue;
        }
        let Some(id) = nom.strip_suffix(".manifeste.age").or_else(|| nom.strip_suffix(".age")) else { continue };
        if !identifiant_valide(id) {
            continue;
        }
        if nom.ends_with(".manifeste.age") && std::fs::symlink_metadata(boite.join(format!("{id}.age"))).is_ok() {
            // Le contenu est là : c'est son âge qui compte.
            continue;
        }
        let Ok(meta) = entree.metadata() else { continue };
        if age_de(&meta, maintenant) >= limite {
            ids.insert(id.to_owned());
        }
    }
    Ok(ids.into_iter().collect())
}

/// Efface un dépôt : le contenu d'abord (c'est lui qui déclenche une remise), puis le manifeste et la marque de
/// transport. Une coupure laisse au pire un manifeste seul, effacé à la passe suivante.
fn effacer_depot(boite: &Path, id: &str) -> Result<(), Erreur> {
    for nom in [format!("{id}.age"), format!("{id}.manifeste.age"), format!("{id}{SUFFIXE_TRANSPORT}")] {
        let p = boite.join(&nom);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => return Err(Erreur::new(format!("{} est un dossier : laissé", p.display()))),
            // Un lien de ce nom est effacé lui-même, jamais suivi.
            Ok(_) => std::fs::remove_file(&p).map_err(|e| Erreur::new(format!("{} : {e}", p.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Erreur::new(format!("{} : {e}", p.display()))),
        }
    }
    Ok(())
}

/// Efface les vieux dépôts d'une boîte ; rend les identifiants effacés.
fn nettoyer(boite: &Path, limite: u64, maintenant: u64, erreurs: &mut Vec<String>) -> Vec<String> {
    let ids = match vieux_depots(boite, limite, maintenant) {
        Ok(v) => v,
        Err(e) => {
            erreurs.push(e.to_string());
            return Vec::new();
        }
    };
    let mut effaces = Vec::new();
    for id in ids {
        match effacer_depot(boite, &id) {
            Ok(()) => effaces.push(id),
            Err(e) => erreurs.push(e.to_string()),
        }
    }
    if !effaces.is_empty()
        && let Err(e) = synchroniser(boite)
    {
        erreurs.push(e.to_string());
    }
    effaces
}

fn effacer_fichiers(comptes: &Path, limite: u64, maintenant: u64, bilan: &mut Bilan) -> Result<(), Erreur> {
    for compte in sous_dossiers(comptes)? {
        let entree = comptes.join(&compte).join("entree");
        for id in nettoyer(&entree, limite, maintenant, &mut bilan.erreurs) {
            bilan.entrees.push((compte.clone(), id));
        }
        let sortie = comptes.join(&compte).join("sortie");
        let destinataires = match sous_dossiers(&sortie) {
            Ok(v) => v,
            Err(e) => {
                bilan.erreurs.push(e.to_string());
                continue;
            }
        };
        for destinataire in destinataires {
            for id in nettoyer(&sortie.join(&destinataire), limite, maintenant, &mut bilan.erreurs) {
                bilan.retenus.push((compte.clone(), destinataire.clone(), id));
            }
        }
    }
    Ok(())
}

/// Le fichier que ce maillon inscrit attend-il encore dans la boîte d'entrée du destinataire ?
fn attend_encore(comptes: &Path, m: &Maillon) -> bool {
    let entree = comptes.join(&m.remise.destinataire).join("entree");
    [format!("{}.age", m.remise.id), format!("{}.manifeste.age", m.remise.id)]
        .iter()
        .any(|n| std::fs::symlink_metadata(entree.join(n)).is_ok())
}

/// Retire du journal les maillons d'avant `avant` (heure), dans l'ordre et sans saut, avec leurs accusés.
fn retirer_traces(comptes: &Path, journal: &mut Journal, avant: u64, bilan: &mut Bilan) -> Result<(), Erreur> {
    let mut a_retirer: Vec<Maillon> = Vec::new();
    for m in journal.maillons() {
        if m.horodatage >= avant {
            break;
        }
        if attend_encore(comptes, m) {
            bilan.garde = Some((m.numero, m.remise.destinataire.clone()));
            break;
        }
        a_retirer.push(m.clone());
    }
    let Some(dernier) = a_retirer.last().map(|m| m.numero) else { return Ok(()) };
    // Les accusés d'abord : une coupure ici laisse des maillons sans accusé, que la passe suivante retire. Un accusé
    // qui ne peut pas être effacé arrête tout avant le journal.
    let mut dossiers = BTreeSet::new();
    for m in &a_retirer {
        let dossier = comptes.join(&m.remise.deposant).join("accuses");
        let f = dossier.join(format!("{}.accuse", m.remise.id));
        match std::fs::symlink_metadata(&f) {
            Ok(meta) if meta.is_dir() => {
                return Err(Erreur::new(format!("{} est un dossier : rien retiré du journal", f.display())));
            }
            Ok(_) => {
                std::fs::remove_file(&f)
                    .map_err(|e| Erreur::new(format!("{} : {e} ; rien retiré du journal", f.display())))?;
                bilan.accuses = bilan.accuses.saturating_add(1);
                dossiers.insert(dossier);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Erreur::new(format!("{} : {e} ; rien retiré du journal", f.display()))),
        }
    }
    for d in &dossiers {
        synchroniser(d)?;
    }
    let retires = journal.retirer_jusqu_a(dernier)?;
    bilan.maillons = retires.first().zip(retires.last()).map(|(a, b)| (a.numero, b.numero));
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod tests {
    use super::*;
    use crate::journal::{self, Remise};
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    const MAINTENANT: u64 = 1_800_000_000;

    struct Banc {
        _d: tempfile::TempDir,
        chemins: Chemins,
    }

    impl Banc {
        fn nouveau() -> Banc {
            let d = tempfile::tempdir().unwrap();
            let comptes = d.path().join("comptes");
            for b in ["dupont/sortie/cabinet", "dupont/entree", "dupont/accuses", "cabinet/entree", "cabinet/accuses"] {
                std::fs::create_dir_all(comptes.join(b)).unwrap();
            }
            std::fs::create_dir_all(d.path().join("journal")).unwrap();
            let chemins =
                Chemins { config: d.path().join("etc"), comptes, journal: d.path().join("journal/journal.txt") };
            Banc { _d: d, chemins }
        }

        /// Écrit un fichier daté d'il y a `jours` jours.
        fn fichier(&self, relatif: &str, jours: u64) -> PathBuf {
            let p = self.chemins.comptes.join(relatif);
            std::fs::write(&p, b"chiffre").unwrap();
            let t = UNIX_EPOCH + Duration::from_secs(MAINTENANT - jours * JOUR);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
            p
        }

        fn existe(&self, relatif: &str) -> bool {
            self.chemins.comptes.join(relatif).exists()
        }
    }

    fn id(n: u8) -> String {
        format!("{n:02x}").repeat(16)
    }

    fn remise(n: u8) -> Remise {
        Remise {
            id: id(n),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 7,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            classique: false,
        }
    }

    /// Relecture du 24/12 : une horloge fausse au démarrage effaçait tout. Un saut attend une passe de plus.
    #[test]
    fn heure_fausse_rien_efface() {
        let b = Banc::nouveau();
        let douteuse = |t: u64| heure_douteuse(&b.chemins, t).unwrap();
        assert_eq!(douteuse(MAINTENANT), None, "première passe");
        assert_eq!(douteuse(MAINTENANT + JOUR), None);
        // Quarante jours d'avance au démarrage, puis l'heure corrigée, puis le cours normal.
        assert!(douteuse(MAINTENANT + 41 * JOUR).unwrap().contains("40 jours"));
        assert!(douteuse(MAINTENANT + 2 * JOUR).unwrap().contains("reculé"));
        assert_eq!(douteuse(MAINTENANT + 3 * JOUR), None);
        // Serveur vraiment éteint quarante jours : la passe du lendemain efface.
        assert!(douteuse(MAINTENANT + 43 * JOUR).is_some());
        assert_eq!(douteuse(MAINTENANT + 44 * JOUR), None);
        // Une heure antérieure à la dernière remise.
        let mut j = Journal::ouvrir(&b.chemins.journal).unwrap();
        j.ajouter(remise(1), MAINTENANT + 50 * JOUR).unwrap();
        assert!(douteuse(MAINTENANT + 45 * JOUR).unwrap().contains("dernière remise"));
    }

    #[test]
    fn fichiers_oublies_effaces_les_recents_gardes() {
        let b = Banc::nouveau();
        let vieux = id(1);
        let recent = id(2);
        let retenu = id(3);
        b.fichier(&format!("cabinet/entree/{vieux}.age"), 40);
        b.fichier(&format!("cabinet/entree/{vieux}.manifeste.age"), 40);
        b.fichier(&format!("cabinet/entree/{recent}.age"), 10);
        b.fichier(&format!("cabinet/entree/{recent}.manifeste.age"), 10);
        b.fichier(&format!("dupont/sortie/cabinet/{retenu}.age"), 31);
        b.fichier(&format!("dupont/sortie/cabinet/{retenu}.manifeste.age"), 31);
        b.fichier(&format!("dupont/sortie/cabinet/{retenu}{SUFFIXE_TRANSPORT}"), 31);
        // Un nom qui n'est pas celui d'un dépôt n'est jamais touché, même vieux.
        b.fichier("cabinet/entree/notes.age", 400);
        let bilan = appliquer(&b.chemins, Reglages { fichiers: 30, traces: 0 }, MAINTENANT).unwrap();
        assert_eq!(bilan.entrees, [("cabinet".to_owned(), vieux.clone())]);
        assert_eq!(bilan.retenus, [("dupont".to_owned(), "cabinet".to_owned(), retenu.clone())]);
        assert!(bilan.erreurs.is_empty(), "{:?}", bilan.erreurs);
        assert!(!b.existe(&format!("cabinet/entree/{vieux}.age")));
        assert!(!b.existe(&format!("cabinet/entree/{vieux}.manifeste.age")));
        assert!(b.existe(&format!("cabinet/entree/{recent}.age")));
        assert!(b.existe(&format!("cabinet/entree/{recent}.manifeste.age")));
        assert!(std::fs::read_dir(b.chemins.comptes.join("dupont/sortie/cabinet")).unwrap().next().is_none());
        assert!(b.existe("cabinet/entree/notes.age"));
        // Un manifeste resté seul (passe coupée) part à la passe suivante.
        b.fichier(&format!("cabinet/entree/{}.manifeste.age", id(4)), 35);
        let bilan = appliquer(&b.chemins, Reglages { fichiers: 30, traces: 0 }, MAINTENANT).unwrap();
        assert_eq!(bilan.entrees, [("cabinet".to_owned(), id(4))]);
    }

    #[cfg(unix)]
    #[test]
    fn un_lien_est_efface_jamais_suivi() {
        let b = Banc::nouveau();
        let cible = b.fichier("dupont/entree/precieux.txt", 0);
        let lien = b.chemins.comptes.join(format!("cabinet/entree/{}.age", id(5)));
        std::os::unix::fs::symlink(&cible, &lien).unwrap();
        // Un lien est vu comme ce qu'il est (pas un fichier ordinaire) : ni effacé par l'âge, ni suivi.
        let bilan = appliquer(&b.chemins, Reglages { fichiers: 1, traces: 0 }, MAINTENANT).unwrap();
        assert!(bilan.entrees.is_empty());
        assert!(cible.exists());
    }

    #[test]
    fn journal_retire_jusqu_au_premier_maillon_encore_utile() {
        let b = Banc::nouveau();
        let mut j = Journal::ouvrir(&b.chemins.journal).unwrap();
        for (n, jours) in [(1u8, 400u64), (2, 400), (3, 380), (4, 10)] {
            j.ajouter(remise(n), MAINTENANT - jours * JOUR).unwrap();
            b.fichier(&format!("dupont/accuses/{}.accuse", id(n)), jours);
        }
        // Le fichier du maillon 2 n'a jamais été retiré par cabinet.
        b.fichier(&format!("cabinet/entree/{}.age", id(2)), 1);
        let r = Reglages { fichiers: 0, traces: 365 };
        let bilan = appliquer(&b.chemins, r, MAINTENANT).unwrap();
        assert_eq!(bilan.maillons, Some((1, 1)));
        assert_eq!(bilan.garde, Some((2, "cabinet".to_owned())));
        assert_eq!(bilan.accuses, 1);
        assert!(!b.existe(&format!("dupont/accuses/{}.accuse", id(1))));
        assert!(b.existe(&format!("dupont/accuses/{}.accuse", id(2))), "un accusé part avec son maillon, jamais avant");
        let texte = std::fs::read_to_string(&b.chemins.journal).unwrap();
        assert!(texte.starts_with("ancre 1 "), "{texte}");
        assert_eq!(bilan.ancre.as_ref().map(|a| a.0), Some(1));

        // cabinet retire son fichier : la passe suivante va jusqu'au maillon 3 ; le 4 est trop récent.
        std::fs::remove_file(b.chemins.comptes.join(format!("cabinet/entree/{}.age", id(2)))).unwrap();
        let bilan = appliquer(&b.chemins, r, MAINTENANT).unwrap();
        assert_eq!((bilan.maillons, bilan.accuses, bilan.garde.clone()), (Some((2, 3)), 2, None));
        assert!(b.existe(&format!("dupont/accuses/{}.accuse", id(4))));
        let lu = journal::lire(&std::fs::read_to_string(&b.chemins.journal).unwrap()).unwrap();
        assert_eq!((lu.retires(), lu.maillons.len()), (3, 1));

        // Rien de plus à retirer ; la chaîne continue au numéro 5.
        let bilan = appliquer(&b.chemins, r, MAINTENANT).unwrap();
        assert_eq!((bilan.maillons, bilan.accuses), (None, 0));
        let mut j = Journal::ouvrir(&b.chemins.journal).unwrap();
        assert_eq!(j.ajouter(remise(5), MAINTENANT).unwrap().numero, 5);
    }

    #[test]
    fn zero_ne_touche_rien_et_journal_altere_arrete_tout() {
        let b = Banc::nouveau();
        let mut j = Journal::ouvrir(&b.chemins.journal).unwrap();
        j.ajouter(remise(1), MAINTENANT - 900 * JOUR).unwrap();
        b.fichier(&format!("cabinet/entree/{}.age", id(9)), 900);
        let bilan = appliquer(&b.chemins, Reglages { fichiers: 0, traces: 0 }, MAINTENANT).unwrap();
        assert!(bilan.entrees.is_empty() && bilan.maillons.is_none());
        assert!(b.existe(&format!("cabinet/entree/{}.age", id(9))));
        // Journal retouché : rien n'est effacé, ni fichier ni maillon.
        let texte = std::fs::read_to_string(&b.chemins.journal).unwrap();
        std::fs::write(&b.chemins.journal, texte.replacen(" 7 ", " 8 ", 1)).unwrap();
        assert!(appliquer(&b.chemins, Reglages::DEFAUT, MAINTENANT).is_err());
        assert!(b.existe(&format!("cabinet/entree/{}.age", id(9))));
    }

    #[test]
    fn reglages_lus_au_moindre_doute_refuses() {
        assert_eq!(Reglages::depuis_texte("").unwrap(), Reglages::DEFAUT);
        assert_eq!(
            Reglages::depuis_texte("# commentaire\n fichiers = 7 \n").unwrap(),
            Reglages { fichiers: 7, traces: 365 }
        );
        assert_eq!(Reglages::depuis_texte("traces=0\nfichiers=0").unwrap(), Reglages { fichiers: 0, traces: 0 });
        assert_eq!(Reglages::depuis_texte("traces = 36500").unwrap().traces, JOURS_MAX);
        for mauvais in [
            "fichiers = -1",
            "fichiers = 07",
            "fichiers = 36501",
            "fichiers = 1e3",
            "fichiers =",
            "fichiers 3",
            "inconnu = 3",
            "fichiers = 3\nfichiers = 4",
            "Fichiers = 3",
            "fichiers = 99999999999",
        ] {
            assert!(Reglages::depuis_texte(mauvais).is_err(), "{mauvais:?}");
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(lire(d.path()).unwrap(), (Reglages::DEFAUT, false));
        std::fs::write(d.path().join(FICHIER), "fichiers = 14\n").unwrap();
        assert_eq!(lire(d.path()).unwrap(), (Reglages { fichiers: 14, traces: 365 }, true));
        std::fs::write(d.path().join(FICHIER), "fichiers = quatorze\n").unwrap();
        assert!(lire(d.path()).is_err());
        #[cfg(unix)]
        {
            std::fs::remove_file(d.path().join(FICHIER)).unwrap();
            std::os::unix::fs::symlink("/etc/hostname", d.path().join(FICHIER)).unwrap();
            assert!(lire(d.path()).is_err(), "un lien n'est jamais suivi");
        }
    }
}
