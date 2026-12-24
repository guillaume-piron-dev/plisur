//! Configuration écrite par `plisur-admin`, relue à chaque usage (pas de cache : une révocation vaut tout de suite).

use crate::place::QUOTA_PAR_DEFAUT;
use plisur_sftp::ErreurStockage;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Taille maximale d'un fichier de configuration lu (une clé `age1pq1` fait environ 2 000 caractères).
const TAILLE_MAX_FICHIER: u64 = 1024 * 1024;

/// Accès à la configuration (`/etc/plisur` en production).
#[derive(Debug, Clone)]
pub struct Configuration {
    racine: PathBuf,
}

/// Profil d'un compte, écrit par `plisur-admin` dans `comptes/<compte>.txt` :
///
/// ```text
/// reception = oui
/// plisur = non
/// taille_max_depot = 10737418240
/// quota = 53687091200
/// ```
///
/// Les trois premières clés sont obligatoires ; `quota` vaut 50 Gio s'il manque. Une seule fois chacune ; toute autre ligne rend le profil illisible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profil {
    /// Le compte reçoit des fichiers : `/recus` existe. Faux pour un compte « déposant ».
    pub reception: bool,
    /// Le compte peut déposer des fichiers déjà chiffrés (`/plisur`, mode B).
    pub mode_plisur: bool,
    /// Taille maximale d'un dépôt, en octets (non nulle).
    pub taille_max_depot: u64,
    /// Plafond, en octets, de ce qui attend dans ses boîtes de sortie, et de ce qui attend dans sa boîte d'entrée
    /// (EXG-16) ; non nul.
    pub quota: u64,
}

fn indisponible() -> ErreurStockage {
    ErreurStockage::echec("configuration du serveur illisible")
}

/// Lignes utiles d'un fichier : sans espaces autour, ni lignes vides, ni commentaires `#`.
fn lignes(chemin: &Path) -> Result<Vec<String>, ErreurStockage> {
    let meta = std::fs::metadata(chemin).map_err(|_| indisponible())?;
    if !meta.is_file() || meta.len() > TAILLE_MAX_FICHIER {
        return Err(indisponible());
    }
    let texte = std::fs::read_to_string(chemin).map_err(|_| indisponible())?;
    Ok(lignes_texte(&texte))
}

fn lignes_texte(texte: &str) -> Vec<String> {
    texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_owned).collect()
}

impl Profil {
    /// Lit un profil tel qu'il sera écrit dans `comptes/<compte>.txt`, avec les règles de [`Configuration::profil`] :
    /// `plisur-admin` vérifie ainsi ce qu'il écrit avec le code même qui le relira.
    pub fn depuis_texte(texte: &str) -> Result<Profil, ErreurStockage> {
        lire_profil(&lignes_texte(texte))
    }
}

/// Lit des clés de destinataires telles qu'elles seront écrites dans `destinataires/<compte>.txt`, avec les règles de
/// [`Configuration::destinataires`].
pub fn destinataires_depuis_texte(texte: &str) -> Result<Vec<age::pq::Recipient>, ErreurStockage> {
    destinataires_depuis_lignes(&lignes_texte(texte))
}

/// Nombre le plus grand de clés de réception par compte. Chaque clé ajoute 1 556 octets à l'en-tête age de chaque
/// dépôt, et le client refuse un en-tête de plus de 64 Kio : 32 clés en prennent 50 Ko.
pub const DESTINATAIRES_MAX: usize = 32;

fn destinataires_depuis_lignes(lignes: &[String]) -> Result<Vec<age::pq::Recipient>, ErreurStockage> {
    if lignes.len() > DESTINATAIRES_MAX {
        return Err(ErreurStockage::echec("trop de clés pour ce destinataire (32 au plus) : dépôt refusé"));
    }
    let cles = lignes
        .iter()
        .map(|l| age::pq::Recipient::from_str(l))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ErreurStockage::echec("clé du destinataire invalide : dépôt refusé"))?;
    if cles.is_empty() {
        return Err(ErreurStockage::echec("le destinataire n'a pas de clé : dépôt refusé"));
    }
    Ok(cles)
}

fn nom_de_fichier(compte: &str) -> Result<String, ErreurStockage> {
    plisur_protocole::valider_composant(compte).map(|c| format!("{c}.txt")).map_err(|_| indisponible())
}

fn oui_non(valeur: &str) -> Result<bool, ErreurStockage> {
    match valeur {
        "oui" => Ok(true),
        "non" => Ok(false),
        _ => Err(indisponible()),
    }
}

/// Range `valeur` dans `case`, en refusant une clé donnée deux fois.
fn une_fois<T>(case: &mut Option<T>, valeur: T) -> Result<(), ErreurStockage> {
    match case.replace(valeur) {
        None => Ok(()),
        Some(_) => Err(indisponible()),
    }
}

fn lire_profil(lignes: &[String]) -> Result<Profil, ErreurStockage> {
    let (mut reception, mut mode_plisur, mut taille_max_depot, mut quota) = (None, None, None, None);
    for ligne in lignes {
        let (cle, valeur) = ligne.split_once('=').ok_or_else(indisponible)?;
        let valeur = valeur.trim();
        match cle.trim() {
            "reception" => une_fois(&mut reception, oui_non(valeur)?)?,
            "plisur" => une_fois(&mut mode_plisur, oui_non(valeur)?)?,
            "taille_max_depot" => {
                let taille = valeur.parse::<u64>().map_err(|_| indisponible())?;
                une_fois(&mut taille_max_depot, taille)?;
            }
            "quota" => une_fois(&mut quota, valeur.parse::<u64>().map_err(|_| indisponible())?)?,
            _ => return Err(indisponible()),
        }
    }
    match (reception, mode_plisur, taille_max_depot) {
        (Some(reception), Some(mode_plisur), Some(taille_max_depot)) if taille_max_depot > 0 => {
            let quota = match quota {
                Some(0) => return Err(indisponible()),
                Some(q) => q,
                None => QUOTA_PAR_DEFAUT.max(taille_max_depot),
            };
            Ok(Profil { reception, mode_plisur, taille_max_depot, quota })
        }
        _ => Err(indisponible()),
    }
}

impl Configuration {
    /// Configuration rangée sous `racine`.
    pub fn new(racine: impl Into<PathBuf>) -> Self {
        Configuration { racine: racine.into() }
    }

    /// Profil de `compte`. Fichier absent ou illisible : erreur (ce n'est pas un compte Plisur).
    pub fn profil(&self, compte: &str) -> Result<Profil, ErreurStockage> {
        let chemin = self.racine.join("comptes").join(nom_de_fichier(compte)?);
        lire_profil(&lignes(&chemin)?)
    }

    /// Destinataires vers lesquels `compte` peut déposer. Fichier absent : aucun.
    pub fn relations(&self, compte: &str) -> Result<BTreeSet<String>, ErreurStockage> {
        let chemin = self.racine.join("relations").join(nom_de_fichier(compte)?);
        if !chemin.exists() {
            return Ok(BTreeSet::new());
        }
        Ok(lignes(&chemin)?.into_iter().collect())
    }

    /// Clés post-quantiques de `compte`. Refuse un fichier vide ou une seule ligne qui ne serait pas une clé
    /// `age1pq1…` : mieux vaut refuser le dépôt que chiffrer pour une clé mal recopiée.
    pub fn destinataires(&self, compte: &str) -> Result<Vec<age::pq::Recipient>, ErreurStockage> {
        let chemin = self.racine.join("destinataires").join(nom_de_fichier(compte)?);
        destinataires_depuis_lignes(&lignes(&chemin)?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn profil(texte: &str) -> Result<Profil, ErreurStockage> {
        let lignes: Vec<String> = texte.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        lire_profil(&lignes)
    }

    #[test]
    fn trente_deux_cles_au_plus() {
        let cles: Vec<String> =
            (0..=DESTINATAIRES_MAX).map(|_| age::pq::Identity::generate().to_public().to_string()).collect();
        let texte = |n: usize| cles[..n].join("\n");
        assert_eq!(destinataires_depuis_texte(&texte(DESTINATAIRES_MAX)).unwrap().len(), DESTINATAIRES_MAX);
        assert!(destinataires_depuis_texte(&texte(DESTINATAIRES_MAX.saturating_add(1))).is_err());
    }

    #[test]
    fn profil_complet() {
        let p = profil("reception = oui\nplisur=non\n taille_max_depot = 1048576 ").unwrap();
        let attendu =
            Profil { reception: true, mode_plisur: false, taille_max_depot: 1 << 20, quota: QUOTA_PAR_DEFAUT };
        assert_eq!(p, attendu, "un profil d'avant le plafond reste valable");
        let base = "reception = oui\nplisur = non\ntaille_max_depot = 100\n";
        assert_eq!(profil(&format!("{base}quota = 100\n")).unwrap().quota, 100);
        assert!(profil(&format!("{base}quota = 0\n")).is_err());
        assert!(profil(&format!("{base}quota = 200\nquota = 200\n")).is_err());
    }

    #[test]
    fn profil_refuse_au_moindre_doute() {
        for texte in [
            "",
            "reception = oui\nplisur = non",
            "reception = oui\nplisur = non\ntaille_max_depot = 0",
            "reception = oui\nplisur = non\ntaille_max_depot = -1",
            "reception = Oui\nplisur = non\ntaille_max_depot = 10",
            "reception = oui\nreception = non\nplisur = non\ntaille_max_depot = 10",
            "reception = oui\nplisur = non\ntaille_max_depot = 10\nshell = /bin/sh",
            "reception oui\nplisur = non\ntaille_max_depot = 10",
            "reception = oui\nplisur = non\ntaille_max_depot = 99999999999999999999999",
        ] {
            assert!(profil(texte).is_err(), "{texte:?}");
        }
    }
}
