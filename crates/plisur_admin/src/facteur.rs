//! Le facteur, côté administration (lot 1.6, EXG-17, doc 10 § 4 contrôle 7 ; rotation de la clé : ticket #34).
//!
//! - [`preparer`] : la clé de signature des accusés (`/etc/plisur/facteur/cle_accuses`, au facteur, 0400) et sa
//!   partie publique (`cle_accuses.pub`, 0644), le dossier du journal (`/var/lib/plisur/journal`, au facteur, 0750).
//! - [`rotation`] : une nouvelle clé hybride (Ed25519 + ML-DSA-65). L'ancienne partie publique est gardée dans
//!   `anciennes/`, avec le dernier maillon du journal qu'elle a pu signer ; l'ancienne partie privée est effacée.
//! - [`verifier_journal`] : la chaîne du journal, puis chaque accusé rangé chez les déposants, rapproché de son
//!   maillon. Un journal réécrit d'un bout à l'autre garde une chaîne cohérente ; ce sont les accusés, signés et
//!   gardés hors du journal, qui le trahissent.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use plisur_facteur::accuse::{self, TAILLE_MAX};
use plisur_facteur::cle::{self, Publique};
use plisur_facteur::journal::{self, Lu};

use crate::compte::Racines;
use crate::systeme::{Systeme, dossier, dossier_et_parents, ecrire_nouveau, ecrire_remplacer};
use crate::{Erreur, FACTEUR};

/// Journal chaîné du facteur.
pub const JOURNAL: &str = "/var/lib/plisur/journal/journal.txt";

/// Clé de signature des accusés.
pub fn fichier_cle(r: &Racines) -> PathBuf {
    r.config.join("facteur").join("cle_accuses")
}

/// Clé publique des accusés.
pub fn fichier_cle_publique(r: &Racines) -> PathBuf {
    r.config.join("facteur").join("cle_accuses.pub")
}

/// Anciennes clés publiques, une par rotation, gardées pour vérifier les accusés qu'elles ont signés.
pub fn dossier_anciennes(r: &Racines) -> PathBuf {
    r.config.join("facteur").join("anciennes")
}

/// Ligne d'une ancienne clé : dernier maillon qu'elle a pu signer.
const RETIREE_APRES: &str = "retiree_apres_maillon: ";
/// Ligne d'une ancienne clé : heure du retrait (secondes depuis 1970, UTC ; indication seulement).
const RETIREE_LE: &str = "retiree_le: ";
/// Attente du verrou du journal pendant une rotation : le temps qu'une tournée en cours finisse.
const ATTENTE_VERROU: Duration = Duration::from_secs(120);

fn erreur_facteur(e: &plisur_facteur::Erreur) -> Erreur {
    Erreur::new(e.to_string())
}

fn identite_facteur(sys: &impl Systeme) -> Result<(u32, u32), Erreur> {
    let uid = sys
        .uid(FACTEUR)?
        .ok_or_else(|| Erreur::new(format!("utilisateur {FACTEUR} absent : le paquet Plisur est-il installé ?")))?;
    let gid = sys
        .gid(FACTEUR)?
        .ok_or_else(|| Erreur::new(format!("groupe {FACTEUR} absent : le paquet Plisur est-il installé ?")))?;
    Ok((uid, gid))
}

/// Prépare le facteur. Une clé existante est gardée (sa partie publique est réécrite à partir d'elle).
pub fn preparer(r: &Racines, journal: &Path, sys: &impl Systeme) -> Result<Vec<String>, Erreur> {
    let (uid, gid) = identite_facteur(sys)?;
    let mut fait = Vec::new();
    dossier_et_parents(&r.config, 0o755)?;
    dossier(&r.config.join("facteur"), 0o755)?;
    let f_cle = fichier_cle(r);
    let publique = if std::fs::symlink_metadata(&f_cle).is_ok() {
        fait.push(format!("clé des accusés déjà présente, gardée : {}", f_cle.display()));
        cle::lire(&f_cle).map_err(|e| erreur_facteur(&e))?.publique()
    } else {
        let p = cle::creer(&f_cle).map_err(|e| erreur_facteur(&e))?;
        sys.donner(&f_cle, uid, gid)?;
        fait.push(format!("clé des accusés créée, Ed25519 + ML-DSA-65 : {} (à {FACTEUR}, 0400)", f_cle.display()));
        p
    };
    let texte = format!("{}\n", publique.texte());
    ecrire_remplacer(&fichier_cle_publique(r), &texte, 0o644)?;
    fait.push(format!("clé publique : {} (identifiant {})", fichier_cle_publique(r).display(), publique.identifiant()));
    let d_journal = journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
    dossier_et_parents(d_journal, 0o750)?;
    sys.donner(d_journal, uid, gid)?;
    fait.push(format!("dossier du journal : {} (à {FACTEUR}, 0750)", d_journal.display()));
    Ok(fait)
}

/// Attend le verrou du journal (aucune tournée pendant qu'on le tient), `delai` au plus.
pub fn attendre_verrou(d_journal: &Path, delai: Duration) -> Result<journal::Verrou, Erreur> {
    let debut = Instant::now();
    loop {
        if let Some(v) = journal::verrouiller(d_journal).map_err(|e| erreur_facteur(&e))? {
            return Ok(v);
        }
        if debut.elapsed() >= delai {
            return Err(Erreur::new(format!(
                "une tournée du facteur tient le verrou de {} depuis plus de {} s : rien changé, réessayez",
                d_journal.display(),
                delai.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
/// Remplace la clé des accusés par une nouvelle clé hybride (ticket #34, doc 05).
///
/// Sous le verrou du journal (aucune tournée pendant ce temps) : l'ancienne partie publique va dans `anciennes/`
/// avec le numéro du dernier maillon ; la nouvelle clé est écrite à côté puis mise à la place, ce qui efface
/// l'ancienne partie privée ; enfin la nouvelle partie publique. Les accusés déjà rendus restent vérifiables ; un
/// accusé de l'ancienne clé pour un maillon plus récent sera tenu pour un faux. Un journal qui ne se vérifie pas
/// arrête tout avant le moindre changement.
pub fn rotation(r: &Racines, journal: &Path, sys: &impl Systeme, maintenant: u64) -> Result<Vec<String>, Erreur> {
    rotation_avec(r, journal, sys, maintenant, ATTENTE_VERROU)
}

fn rotation_avec(
    r: &Racines,
    journal: &Path,
    sys: &impl Systeme,
    maintenant: u64,
    attente: Duration,
) -> Result<Vec<String>, Erreur> {
    let (uid, gid) = identite_facteur(sys)?;
    let f_cle = fichier_cle(r);
    let ancienne = cle::lire(&f_cle)
        .map_err(|e| Erreur::new(format!("{e} : préparez d'abord le facteur (plisur-admin facteur preparer)")))?
        .publique();
    let d_journal = journal.parent().ok_or_else(|| Erreur::new("chemin du journal sans dossier"))?;
    let _verrou = attendre_verrou(d_journal, attente)?;
    let texte = match std::fs::read_to_string(journal) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", journal.display()))),
    };
    // Le dernier maillon inscrit, même retiré depuis par la conservation : l'ancre en garde le numéro.
    let dernier = journal::lire(journal::separer_ligne_coupee(&texte).0)
        .map_err(|e| {
            Erreur::new(format!(
                "journal altéré, {e} : rien changé ; examinez-le d'abord (plisur-admin journal verifier)"
            ))
        })?
        .tete()
        .0;
    let mut fait = Vec::new();

    let f_nouvelle = f_cle.with_file_name("cle_accuses.nouvelle");
    match std::fs::remove_file(&f_nouvelle) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Erreur::new(format!("{} : {e}", f_nouvelle.display()))),
    }
    let nouvelle = cle::creer(&f_nouvelle).map_err(|e| erreur_facteur(&e))?;
    sys.donner(&f_nouvelle, uid, gid)?;

    // L'ancienne clé publique juste avant l'échange : si la suite échoue, elle n'est pas déclarée retirée alors qu'elle
    // signe encore.
    let d_anciennes = dossier_anciennes(r);
    dossier(&d_anciennes, 0o755)?;
    let f_ancienne = d_anciennes.join(format!("retiree_{maintenant}.pub"));
    ecrire_nouveau(
        &f_ancienne,
        &format!("{}\n{RETIREE_APRES}{dernier}\n{RETIREE_LE}{maintenant}\n", ancienne.texte()),
        0o644,
    )?;
    fait.push(format!("ancienne clé publique gardée : {} (valable jusqu'au maillon {dernier})", f_ancienne.display()));
    std::fs::rename(&f_nouvelle, &f_cle).map_err(|e| {
        let _ = std::fs::remove_file(&f_ancienne);
        Erreur::new(format!("{} : {e} : rien changé", f_cle.display()))
    })?;
    fait.push(format!(
        "nouvelle clé Ed25519 + ML-DSA-65 : {} (à {FACTEUR}, 0400) ; l'ancienne partie privée est effacée",
        f_cle.display()
    ));

    ecrire_remplacer(&fichier_cle_publique(r), &format!("{}\n", nouvelle.texte()), 0o644)?;
    fait.push(format!("clé publique : {} (identifiant {})", fichier_cle_publique(r).display(), nouvelle.identifiant()));
    Ok(fait)
}

/// Une clé publique d'accusés connue de ce serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleConnue {
    /// La clé.
    pub publique: Publique,
    /// Ancienne clé : dernier maillon du journal au moment de son retrait. Sa partie privée a été effacée : un accusé
    /// qu'elle signerait pour un maillon plus récent est un faux. `None` pour la clé actuelle.
    pub retiree_apres: Option<u64>,
}

/// Les clés publiques connues (l'actuelle d'abord, puis les anciennes), et ce qui n'a pas pu être lu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cles {
    /// Clés lues.
    pub connues: Vec<CleConnue>,
    /// Fichiers de clé illisibles : chacun est une faute.
    pub illisibles: Vec<String>,
}

impl Cles {
    /// Une seule clé, l'actuelle.
    pub fn actuelle(publique: Publique) -> Cles {
        Cles { connues: vec![CleConnue { publique, retiree_apres: None }], illisibles: Vec::new() }
    }

    /// La clé actuelle, si elle a pu être lue.
    pub fn courante(&self) -> Option<&Publique> {
        self.connues.iter().find(|c| c.retiree_apres.is_none()).map(|c| &c.publique)
    }
}

/// Lit la clé publique des accusés.
pub fn lire_cle_publique(fichier: &Path) -> Result<Publique, Erreur> {
    let texte = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?;
    Publique::depuis_texte(&texte).map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))
}

fn lire_ancienne(fichier: &Path) -> Result<CleConnue, Erreur> {
    let texte = std::fs::read_to_string(fichier).map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?;
    let mut lignes = texte.lines();
    let publique = Publique::depuis_texte(lignes.next().unwrap_or_default())
        .map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?;
    let retiree_apres =
        lignes.next().and_then(|l| l.strip_prefix(RETIREE_APRES)).and_then(|n| n.parse::<u64>().ok()).ok_or_else(
            || Erreur::new(format!("{} : ligne « {} » attendue", fichier.display(), RETIREE_APRES.trim_end())),
        )?;
    Ok(CleConnue { publique, retiree_apres: Some(retiree_apres) })
}

/// La clé publique actuelle et les anciennes (`anciennes/*.pub`). Une même clé notée deux fois (rotation interrompue puis
/// relancée) compte une fois, avec la limite la plus haute : sinon, ses derniers vrais accusés passeraient pour faux.
pub fn lire_cles(r: &Racines) -> Cles {
    let mut c = Cles::default();
    let f = fichier_cle_publique(r);
    if std::fs::symlink_metadata(&f).is_ok() {
        match lire_cle_publique(&f) {
            Ok(publique) => c.connues.push(CleConnue { publique, retiree_apres: None }),
            Err(e) => c.illisibles.push(e.to_string()),
        }
    }
    let d = dossier_anciennes(r);
    let mut fichiers: Vec<PathBuf> = match std::fs::read_dir(&d) {
        Ok(e) => e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pub")).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            c.illisibles.push(format!("{} : {e}", d.display()));
            Vec::new()
        }
    };
    fichiers.sort();
    for f in fichiers {
        match lire_ancienne(&f) {
            Ok(k) => match c.connues.iter_mut().find(|deja| deja.publique == k.publique) {
                Some(deja) => {
                    // La clé actuelle (`None`) n'a pas de limite, même notée retirée par une rotation interrompue.
                    deja.retiree_apres = deja.retiree_apres.map(|a| a.max(k.retiree_apres.unwrap_or(a)));
                }
                None => c.connues.push(k),
            },
            Err(e) => c.illisibles.push(e.to_string()),
        }
    }
    c
}

/// Résultat de la vérification du journal et des accusés.
#[derive(Debug, Default)]
pub struct BilanJournal {
    /// Maillons gardés, lus (0 si la chaîne est rompue).
    pub maillons: u64,
    /// Maillons retirés par la conservation (ticket #38) : le numéro de l'ancre, 0 sans ancre.
    pub retires: u64,
    /// Empreinte du dernier maillon.
    pub tete: String,
    /// Accusés vérifiés et concordants.
    pub accuses: u64,
    /// Dont accusés d'avant le 22/12 (format v1, Ed25519 seule).
    pub accuses_v1: u64,
    /// Ce qui ne va pas ; vide si tout concorde.
    pub fautes: Vec<String>,
    /// Dernier maillon : (numéro, heure). Sert au contrôle de l'heure (`horloge`).
    pub dernier: Option<(u64, u64)>,
    /// Reculs de l'heure entre deux maillons consécutifs : (numéro du maillon, recul en secondes). Pas une faute : la
    /// chaîne garantit l'ordre, l'heure n'est qu'une indication.
    pub reculs: Vec<(u64, u64)>,
    /// Dernière ligne coupée en pleine écriture : pas une faute, la tournée suivante la retire.
    pub ligne_coupee: bool,
}

/// Rapproche un accusé de son maillon. La conservation retire chaque accusé avec son maillon (les accusés d'abord) :
/// un accusé qui cite un maillon retiré est une faute, sinon une ancre écrite par un faussaire effacerait le début du
/// journal sans que rien ne le trahisse.
fn rapprocher(a: &accuse::Accuse, compte: &str, lu: &Lu) -> Result<(), String> {
    if a.deposant != compte {
        return Err(format!("rangé chez {compte} mais émis pour {}", a.deposant));
    }
    if a.maillon <= lu.retires() {
        return Err(format!(
            "cite le maillon {}, retiré du journal (ancre {}) : la conservation retire l'accusé avec son maillon",
            a.maillon,
            lu.retires()
        ));
    }
    let m = lu.maillon(a.maillon).ok_or_else(|| format!("cite le maillon {} absent du journal", a.maillon))?;
    let r = &m.remise;
    let concorde = m.empreinte == a.empreinte_maillon
        && r.id == a.id
        && r.deposant == a.deposant
        && r.destinataire == a.destinataire
        && r.taille == a.taille
        && r.sha256 == a.sha256
        && r.sha256_manifeste == a.sha256_manifeste
        && m.horodatage == a.remis_le
        && r.classique == a.classique;
    if concorde { Ok(()) } else { Err(format!("ne concorde pas avec le maillon {} du journal", a.maillon)) }
}

/// Vérifie un accusé avec les clés connues ; rend son contenu, la clé et la version du format.
pub fn verifier_accuse(texte: &str, cles: &Cles) -> Result<accuse::Verifie, String> {
    let publiques: Vec<Publique> = cles.connues.iter().map(|c| c.publique.clone()).collect();
    let v = accuse::verifier(texte, &publiques).map_err(|e| e.to_string())?;
    if let Some(limite) = cles.connues.get(v.cle).and_then(|c| c.retiree_apres)
        && v.accuse.maillon > limite
    {
        return Err(format!(
            "signé par une clé retirée après le maillon {limite}, pour le maillon {} : faux",
            v.accuse.maillon
        ));
    }
    Ok(v)
}

/// [`verifier_journal`] sur les vrais chemins, sous le verrou du journal. Sans lui, une tournée qui inscrit un maillon
/// puis écrit son accusé pendant la lecture ferait croire à un accusé qui cite un maillon absent, et `verifier`
/// fermerait le service à tort (relecture par IA du 23/12, H2). Sans dossier du journal, rien à protéger.
pub fn verifier_journal_sous_verrou(r: &Racines, delai: Duration) -> Result<BilanJournal, Erreur> {
    let chemin = Path::new(JOURNAL);
    let _verrou = match chemin.parent().filter(|d| d.is_dir()) {
        Some(d) => Some(attendre_verrou(d, delai)?),
        None => None,
    };
    Ok(verifier_journal(chemin, &r.comptes, &lire_cles(r)))
}

/// Vérifie le journal puis tous les accusés de `comptes/*/accuses/`. Sans clé publique, les accusés ne peuvent pas
/// être vérifiés : c'est une faute.
pub fn verifier_journal(journal: &Path, comptes: &Path, cles: &Cles) -> BilanJournal {
    let mut b = BilanJournal { tete: journal::ORIGINE.to_owned(), ..BilanJournal::default() };
    b.fautes.extend(cles.illisibles.iter().map(|e| format!("clé des accusés illisible : {e}")));
    let texte = match std::fs::read_to_string(journal) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            b.fautes.push(format!("{} : {e}", journal.display()));
            return b;
        }
    };
    let (entier, coupee) = journal::separer_ligne_coupee(&texte);
    b.ligne_coupee = !coupee.is_empty();
    let lu = match journal::lire(entier) {
        Ok(l) => l,
        Err(e) => {
            b.fautes.push(format!("journal altéré, {e}"));
            Lu::default()
        }
    };
    let maillons = &lu.maillons;
    b.maillons = u64::try_from(maillons.len()).unwrap_or(u64::MAX);
    b.retires = lu.retires();
    b.tete = lu.tete().1.to_owned();
    if let Some(m) = maillons.last() {
        b.dernier = Some((m.numero, m.horodatage));
    }
    b.reculs = maillons
        .iter()
        .zip(maillons.iter().skip(1))
        .filter(|(a, s)| s.horodatage < a.horodatage)
        .map(|(a, s)| (s.numero, a.horodatage.saturating_sub(s.horodatage)))
        .collect();
    let mut comptes_vus: Vec<(String, PathBuf)> = match std::fs::read_dir(comptes) {
        Ok(e) => {
            e.flatten().filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path().join("accuses")))).collect()
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            b.fautes.push(format!("{} : {e}", comptes.display()));
            Vec::new()
        }
    };
    comptes_vus.sort();
    let mut sans_cle = false;
    for (compte, dossier_accuses) in comptes_vus {
        let Ok(entrees) = std::fs::read_dir(&dossier_accuses) else { continue };
        let mut fichiers: Vec<PathBuf> =
            entrees.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "accuse")).collect();
        fichiers.sort();
        for f in fichiers {
            let nom = format!("{compte}/accuses/{}", f.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
            if cles.connues.is_empty() {
                sans_cle = true;
                continue;
            }
            let resultat = std::fs::symlink_metadata(&f)
                .map_err(|e| e.to_string())
                .and_then(|m| {
                    if !m.is_file() {
                        Err("pas un fichier ordinaire".to_owned())
                    } else if m.len() > u64::try_from(TAILLE_MAX).unwrap_or(u64::MAX) {
                        Err("trop long".to_owned())
                    } else {
                        std::fs::read_to_string(&f).map_err(|e| e.to_string())
                    }
                })
                .and_then(|t| verifier_accuse(&t, cles))
                .and_then(|v| rapprocher(&v.accuse, &compte, &lu).map(|()| v.version));
            match resultat {
                Ok(version) => {
                    b.accuses = b.accuses.saturating_add(1);
                    if version == 1 {
                        b.accuses_v1 = b.accuses_v1.saturating_add(1);
                    }
                }
                Err(e) => b.fautes.push(format!("accusé {nom} : {e}")),
            }
        }
    }
    if sans_cle {
        b.fautes.push("clé publique des accusés absente : accusés non vérifiés".to_owned());
    }
    b
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use plisur_facteur::accuse::Accuse;
    use plisur_facteur::cle::Cle;
    use plisur_facteur::journal::{Journal, Maillon, Remise};

    const T: u64 = 1_798_000_000;

    struct Faux;

    impl Systeme for Faux {
        fn uid(&self, _nom: &str) -> Result<Option<u32>, Erreur> {
            Ok(Some(990))
        }
        fn gid(&self, _groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok(Some(990))
        }
        fn creer_utilisateur(&mut self, _nom: &str, _shell: &str, _groupe: &str) -> Result<(), Erreur> {
            Ok(())
        }
        fn donner(&self, _chemin: &Path, _uid: u32, _gid: u32) -> Result<(), Erreur> {
            Ok(())
        }
    }

    fn cle_essai(n: u8) -> Cle {
        Cle::depuis_graines(&[n; 32], Some(&[n.wrapping_add(50); 32])).unwrap()
    }

    fn remise(n: u8) -> Remise {
        Remise {
            id: format!("{n:02x}").repeat(16),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 10,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            classique: false,
        }
    }

    /// Range chez dupont l'accusé du maillon `m`, signé par `cle`.
    fn ranger(comptes: &Path, cle: &Cle, m: &Maillon) {
        let a = Accuse {
            id: m.remise.id.clone(),
            deposant: "dupont".to_owned(),
            destinataire: "cabinet".to_owned(),
            taille: 10,
            sha256: "a".repeat(64),
            sha256_manifeste: "b".repeat(64),
            remis_le: m.horodatage,
            maillon: m.numero,
            empreinte_maillon: m.empreinte.clone(),
            classique: m.remise.classique,
        };
        std::fs::create_dir_all(comptes.join("dupont/accuses")).unwrap();
        std::fs::write(comptes.join(format!("dupont/accuses/{}.accuse", m.remise.id)), a.signer(cle).unwrap()).unwrap();
    }

    /// Un journal de trois remises et leurs accusés, rangés chez dupont.
    fn monter(d: &Path, cle: &Cle) -> (PathBuf, PathBuf) {
        let journal = d.join("journal.txt");
        let comptes = d.join("comptes");
        let mut j = Journal::ouvrir(&journal).unwrap();
        for n in 1..=3 {
            ranger(&comptes, cle, &j.ajouter(remise(n), T).unwrap());
        }
        (journal, comptes)
    }

    fn serveur(d: &Path) -> (Racines, PathBuf) {
        let r = Racines { config: d.join("etc"), comptes: d.join("comptes") };
        let journal = d.join("journal/journal.txt");
        preparer(&r, &journal, &Faux).unwrap();
        (r, journal)
    }

    #[test]
    fn journal_et_accuses_concordants() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        let b = verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique()));
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.maillons, b.accuses, b.accuses_v1), (3, 3, 0));
        // Sans clé publique : rien n'est tenu pour vérifié.
        assert_eq!(verifier_journal(&journal, &comptes, &Cles::default()).fautes.len(), 1);
    }

    #[test]
    fn reculs_de_l_heure_vus_sans_faute() {
        // Horloge en avance d'un an pour la deuxième remise, corrigée pour la troisième (ticket #35).
        let d = tempfile::tempdir().unwrap();
        let journal = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&journal).unwrap();
        for (n, heure) in [(1, T), (2, 1_829_536_000), (3, 1_798_000_600)] {
            j.ajouter(remise(n), heure).unwrap();
        }
        let b = verifier_journal(&journal, &d.path().join("comptes"), &Cles::default());
        assert_eq!(b.dernier, Some((3, 1_798_000_600)));
        assert_eq!(b.reculs, [(3, 31_535_400)]);
        assert!(b.fautes.iter().all(|f| !f.contains("journal")), "{:?}", b.fautes);
    }

    /// Relecture du 24/12 : une rotation interrompue puis relancée note deux fois la même clé, avec deux limites ; ses
    /// derniers vrais accusés passaient pour faux, et `verifier` fermait le service.
    #[test]
    fn cle_notee_deux_fois_par_une_rotation_interrompue() {
        let d = tempfile::tempdir().unwrap();
        let (r, journal) = serveur(d.path());
        let ancienne = cle::lire(&fichier_cle(&r)).unwrap();
        let mut j = Journal::ouvrir(&journal).unwrap();
        ranger(&r.comptes, &ancienne, &j.ajouter(remise(1), T).unwrap());
        // Rotation coupée après avoir noté l'ancienne clé : elle signe encore le maillon 2.
        let anciennes = dossier_anciennes(&r);
        std::fs::create_dir_all(&anciennes).unwrap();
        let note = format!("{}\n{RETIREE_APRES}1\n{RETIREE_LE}{T}\n", ancienne.publique().texte());
        std::fs::write(anciennes.join(format!("retiree_{T}.pub")), note).unwrap();
        ranger(&r.comptes, &ancienne, &j.ajouter(remise(2), T + 60).unwrap());
        assert!(verifier_journal(&journal, &r.comptes, &lire_cles(&r)).fautes.is_empty());
        rotation_avec(&r, &journal, &Faux, T + 120, Duration::from_secs(1)).unwrap();
        let cles = lire_cles(&r);
        assert_eq!(cles.connues.len(), 2);
        assert_eq!(cles.connues[1].retiree_apres, Some(2));
        let b = verifier_journal(&journal, &r.comptes, &cles);
        assert!(b.fautes.is_empty() && b.accuses == 2, "{:?}", b.fautes);
    }

    /// Une ligne coupée n'est pas une altération : signalée, sans fermer le service.
    #[test]
    fn ligne_coupee_signalee_sans_faute() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        let texte = std::fs::read_to_string(&journal).unwrap();
        std::fs::write(&journal, format!("{texte}4 remise")).unwrap();
        let b = verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique()));
        assert!(b.fautes.is_empty() && b.ligne_coupee, "{:?}", b.fautes);
        // Le dernier saut de ligne d'un maillon cité, retiré par quelqu'un : l'accusé le trahit.
        std::fs::write(&journal, texte.trim_end()).unwrap();
        assert!(!verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique())).fautes.is_empty());
    }

    #[test]
    fn ligne_retouchee_vue() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        let texte = std::fs::read_to_string(&journal).unwrap();
        std::fs::write(&journal, texte.replacen(" 10 ", " 11 ", 1)).unwrap();
        let b = verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique()));
        assert!(b.fautes.iter().any(|f| f.contains("journal altéré, ligne 1")), "{:?}", b.fautes);
    }

    #[test]
    fn debut_retire_par_la_conservation_avec_ses_accuses() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        let cles = Cles::actuelle(cle.publique());
        let tete = verifier_journal(&journal, &comptes, &cles).tete;
        // Retrait correct : l'accusé du maillon 1 d'abord, puis le maillon.
        std::fs::remove_file(comptes.join(format!("dupont/accuses/{}.accuse", remise(1).id))).unwrap();
        Journal::ouvrir(&journal).unwrap().retirer_jusqu_a(1).unwrap();
        let b = verifier_journal(&journal, &comptes, &cles);
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.maillons, b.retires, b.accuses), (2, 1, 2));
        assert_eq!(b.tete, tete, "la tête ne change pas");
        // Une ancre écrite par un faussaire pour effacer le début : les accusés restés le trahissent.
        let texte = std::fs::read_to_string(&journal).unwrap();
        let derniere = texte.lines().last().unwrap();
        let empreinte = derniere.rsplit(' ').next().unwrap();
        std::fs::write(&journal, format!("ancre 3 {empreinte}\n")).unwrap();
        let b = verifier_journal(&journal, &comptes, &cles);
        assert_eq!((b.maillons, b.retires), (0, 3));
        assert_eq!(b.fautes.len(), 2, "{:?}", b.fautes);
        assert!(b.fautes.iter().all(|f| f.contains("retiré du journal")), "{:?}", b.fautes);
    }

    #[test]
    fn journal_reecrit_en_entier_trahi_par_les_accuses() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        // Un faussaire refait une chaîne parfaite où la deuxième remise n'existe plus.
        std::fs::remove_file(&journal).unwrap();
        let mut j = Journal::ouvrir(&journal).unwrap();
        j.ajouter(remise(1), T).unwrap();
        j.ajouter(remise(3), T).unwrap();
        let b = verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique()));
        assert_eq!(b.maillons, 2, "la chaîne seule est cohérente");
        assert_eq!(b.fautes.len(), 2, "{:?}", b.fautes);
        assert!(b.fautes.iter().all(|f| f.starts_with("accusé dupont/accuses/")));
    }

    #[test]
    fn accuse_falsifie_ou_d_une_autre_cle() {
        let d = tempfile::tempdir().unwrap();
        let cle = cle_essai(3);
        let (journal, comptes) = monter(d.path(), &cle);
        let f = comptes.join(format!("dupont/accuses/{}.accuse", remise(2).id));
        let texte = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, texte.replace("taille: 10", "taille: 12")).unwrap();
        let b = verifier_journal(&journal, &comptes, &Cles::actuelle(cle.publique()));
        assert_eq!(b.fautes.len(), 1, "{:?}", b.fautes);
        let autre = Cles::actuelle(cle_essai(4).publique());
        assert_eq!(verifier_journal(&journal, &comptes, &autre).fautes.len(), 3);
    }

    #[test]
    fn rotation_garde_l_ancienne_cle_et_refuse_ses_faux() {
        let d = tempfile::tempdir().unwrap();
        let (r, journal) = serveur(d.path());
        let k1 = cle::lire(&fichier_cle(&r)).unwrap();
        assert!(k1.hybride());
        let mut j = Journal::ouvrir(&journal).unwrap();
        for n in 1..=2 {
            ranger(&r.comptes, &k1, &j.ajouter(remise(n), T).unwrap());
        }
        let fait = rotation(&r, &journal, &Faux, 1_798_100_000).unwrap();
        assert_eq!(fait.len(), 3, "{fait:?}");
        let k2 = cle::lire(&fichier_cle(&r)).unwrap();
        assert!(k2.hybride());
        assert_ne!(k2.publique(), k1.publique());
        assert_eq!(lire_cle_publique(&fichier_cle_publique(&r)).unwrap(), k2.publique());
        assert!(!fichier_cle(&r).with_file_name("cle_accuses.nouvelle").exists());
        let cles = lire_cles(&r);
        assert_eq!(cles.courante(), Some(&k2.publique()));
        assert_eq!(cles.connues.len(), 2);
        assert_eq!(cles.connues[1], CleConnue { publique: k1.publique(), retiree_apres: Some(2) });

        // Les accusés d'avant restent bons ; la nouvelle clé signe la suite.
        ranger(&r.comptes, &k2, &j.ajouter(remise(3), T).unwrap());
        let b = verifier_journal(&journal, &r.comptes, &cles);
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!(b.accuses, 3);

        // Quelqu'un qui aurait gardé l'ancienne clé signe pour un maillon plus récent : faux.
        ranger(&r.comptes, &k1, &j.ajouter(remise(4), T).unwrap());
        let b = verifier_journal(&journal, &r.comptes, &lire_cles(&r));
        assert_eq!(b.fautes.len(), 1, "{:?}", b.fautes);
        assert!(b.fautes[0].contains("clé retirée après le maillon 2"), "{:?}", b.fautes);
    }

    #[test]
    fn cle_d_avant_remplacee_et_ses_accuses_toujours_verifies() {
        let d = tempfile::tempdir().unwrap();
        let r = Racines { config: d.path().join("etc"), comptes: d.path().join("comptes") };
        let journal = d.path().join("journal/journal.txt");
        // Clé d'avant le 22/12 : une ligne, la graine Ed25519 ([5; 32] en base64url).
        std::fs::create_dir_all(r.config.join("facteur")).unwrap();
        std::fs::write(fichier_cle(&r), format!("{}BQU\n", "BQUF".repeat(10))).unwrap();
        preparer(&r, &journal, &Faux).unwrap();
        let k0 = cle::lire(&fichier_cle(&r)).unwrap();
        assert!(!k0.hybride());
        let mut j = Journal::ouvrir(&journal).unwrap();
        ranger(&r.comptes, &k0, &j.ajouter(remise(1), T).unwrap());
        let b = verifier_journal(&journal, &r.comptes, &lire_cles(&r));
        assert_eq!((b.accuses, b.accuses_v1, b.fautes.len()), (1, 1, 0), "{:?}", b.fautes);

        rotation(&r, &journal, &Faux, 1_798_100_000).unwrap();
        let k2 = cle::lire(&fichier_cle(&r)).unwrap();
        assert!(k2.hybride());
        ranger(&r.comptes, &k2, &j.ajouter(remise(2), T).unwrap());
        let b = verifier_journal(&journal, &r.comptes, &lire_cles(&r));
        assert_eq!((b.accuses, b.accuses_v1, b.fautes.len()), (2, 1, 0), "{:?}", b.fautes);

        ranger(&r.comptes, &k0, &j.ajouter(remise(3), T).unwrap());
        let b = verifier_journal(&journal, &r.comptes, &lire_cles(&r));
        assert_eq!(b.fautes.len(), 1, "{:?}", b.fautes);
    }

    #[test]
    fn rotation_refusee_sur_journal_altere_sans_rien_changer() {
        let d = tempfile::tempdir().unwrap();
        let (r, journal) = serveur(d.path());
        let k1 = cle::lire(&fichier_cle(&r)).unwrap().publique();
        std::fs::write(&journal, "n'importe quoi\n").unwrap();
        let e = rotation(&r, &journal, &Faux, 1_798_100_000).unwrap_err().to_string();
        assert!(e.contains("journal altéré"), "{e}");
        assert_eq!(cle::lire(&fichier_cle(&r)).unwrap().publique(), k1);
        assert!(!dossier_anciennes(&r).exists());
    }

    #[cfg(unix)]
    #[test]
    fn rotation_attend_la_fin_de_la_tournee() {
        let d = tempfile::tempdir().unwrap();
        let (r, journal) = serveur(d.path());
        let k1 = cle::lire(&fichier_cle(&r)).unwrap().publique();
        let tournee = journal::verrouiller(journal.parent().unwrap()).unwrap().unwrap();
        let e = rotation_avec(&r, &journal, &Faux, 1, Duration::from_millis(300)).unwrap_err().to_string();
        assert!(e.contains("verrou"), "{e}");
        assert_eq!(cle::lire(&fichier_cle(&r)).unwrap().publique(), k1, "rien changé");
        drop(tournee);
        rotation_avec(&r, &journal, &Faux, 1, Duration::from_millis(300)).unwrap();
        assert_ne!(cle::lire(&fichier_cle(&r)).unwrap().publique(), k1);
    }

    #[test]
    fn ancienne_cle_illisible_est_une_faute() {
        let d = tempfile::tempdir().unwrap();
        let (r, journal) = serveur(d.path());
        std::fs::create_dir_all(dossier_anciennes(&r)).unwrap();
        std::fs::write(dossier_anciennes(&r).join("retiree_1.pub"), "abimée\n").unwrap();
        let cles = lire_cles(&r);
        assert_eq!((cles.connues.len(), cles.illisibles.len()), (1, 1));
        let b = verifier_journal(&journal, &r.comptes, &cles);
        assert!(b.fautes.iter().any(|f| f.starts_with("clé des accusés illisible")), "{:?}", b.fautes);
    }
}
