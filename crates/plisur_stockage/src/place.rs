//! La place d'un compte (EXG-16) : ce qui attend dans ses boîtes de sortie ne dépasse pas son plafond, et un dépôt ne
//! prend jamais la place que Plisur garde pour finir ce qui est commencé (journal, remises).

use plisur_sftp::ErreurStockage;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Plafond d'un compte sans réglage : 50 Gio en attente d'envoi, et autant dans sa boîte d'entrée.
pub const QUOTA_PAR_DEFAUT: u64 = 50 * 1024 * 1024 * 1024;
/// Fichiers au plus dans les boîtes de sortie d'un compte (chaque dépôt en compte deux ou trois).
pub const FICHIERS_MAX: u64 = 60_000;
/// Place gardée libre sur la partition : 1 Gio, ou un vingtième d'une petite partition.
const RESERVE_MAX: u64 = 1024 * 1024 * 1024;
/// Octets écrits entre deux contrôles de la place pendant un dépôt.
const PAS: u64 = 16 * 1024 * 1024;
/// Ouvertures entre deux relevés complets des boîtes : le compte tenu de mémoire suffit entre-temps.
const RELEVE_TOUS_LES: u64 = 64;

/// Octets et fichiers ordinaires de `dossier` et de ses sous-dossiers directs, sans suivre de lien. Un dossier absent ou
/// illisible compte pour rien.
pub fn occupation(dossier: &Path) -> (u64, u64) {
    let (mut octets, mut fichiers) = (0u64, 0u64);
    let mut a_voir = vec![(dossier.to_path_buf(), true)];
    while let Some((d, descendre)) = a_voir.pop() {
        let Ok(entrees) = std::fs::read_dir(&d) else { continue };
        for e in entrees.flatten() {
            // `DirEntry::metadata` ne suit pas les liens.
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() && descendre {
                a_voir.push((e.path(), false));
            } else if m.is_file() {
                octets = octets.saturating_add(m.len());
                fichiers = fichiers.saturating_add(1);
            }
        }
    }
    (octets, fichiers)
}

/// Octets libres et taille de la partition de `chemin`, pour un utilisateur ordinaire.
#[cfg(unix)]
fn partition(chemin: &Path) -> Option<(u64, u64)> {
    let v = rustix::fs::statvfs(chemin).ok()?;
    Some((v.f_bavail.saturating_mul(v.f_frsize), v.f_blocks.saturating_mul(v.f_frsize)))
}

/// Hors Unix (essais seulement : le serveur ne tourne que sous Linux), la place n'est pas contrôlée.
#[cfg(not(unix))]
fn partition(_chemin: &Path) -> Option<(u64, u64)> {
    None
}

/// Ce qui doit rester libre sur une partition de `taille` octets.
fn reserve(taille: u64) -> u64 {
    (taille / 20).min(RESERVE_MAX)
}

/// Assez de place pour un dépôt de `taille` octets déjà écrits ? La remise le recopie chez son destinataire avant de
/// l'effacer d'ici : il en faut encore autant, en plus de la réserve.
fn assez(libre: u64, partition: u64, taille: u64) -> bool {
    libre >= reserve(partition).saturating_add(taille)
}

fn disque_plein() -> ErreurStockage {
    ErreurStockage::echec("plus assez de place sur le serveur : réessayez plus tard, ou prévenez son administrateur")
}

fn plafond_atteint() -> ErreurStockage {
    ErreurStockage::echec(
        "plafond de votre compte atteint : trop de fichiers attendent d'être remis ; réessayez plus tard, ou prévenez \
         l'administrateur du serveur",
    )
}

/// La place des boîtes de sortie d'un compte, partagée par les dépôts d'une session.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    sortie: PathBuf,
    quota: u64,
    occupe: Arc<AtomicU64>,
    ouvertures: Arc<AtomicU64>,
}

impl Place {
    pub(crate) fn new(sortie: PathBuf, quota: u64) -> Self {
        Place { sortie, quota, occupe: Arc::default(), ouvertures: Arc::default() }
    }

    /// Relève les boîtes ; les autres sessions du compte et les remises faites depuis sont comptées.
    fn relever(&self) -> Result<(), ErreurStockage> {
        let (octets, fichiers) = occupation(&self.sortie);
        self.occupe.store(octets, Ordering::Relaxed);
        if octets >= self.quota || fichiers >= FICHIERS_MAX { Err(plafond_atteint()) } else { Ok(()) }
    }

    fn disque(&self, taille: u64) -> Result<(), ErreurStockage> {
        match partition(&self.sortie) {
            Some((libre, total)) if !assez(libre, total, taille) => Err(disque_plein()),
            _ => Ok(()),
        }
    }

    /// Avant un dépôt.
    pub(crate) fn ouvrir(&self) -> Result<Suivi, ErreurStockage> {
        let n = self.ouvertures.fetch_add(1, Ordering::Relaxed);
        if n.is_multiple_of(RELEVE_TOUS_LES) || self.occupe.load(Ordering::Relaxed) >= self.quota {
            self.relever()?;
        }
        self.disque(0)?;
        Ok(Suivi { place: self.clone(), ecrits: 0, prochain: PAS })
    }
}

/// Le compte d'un dépôt en cours.
pub(crate) struct Suivi {
    place: Place,
    ecrits: u64,
    prochain: u64,
}

impl Suivi {
    /// Avant d'écrire `n` octets de plus.
    pub(crate) fn avancer(&mut self, n: u64) -> Result<(), ErreurStockage> {
        self.ecrits = self.ecrits.saturating_add(n);
        let total = self.place.occupe.fetch_add(n, Ordering::Relaxed).saturating_add(n);
        if total > self.place.quota {
            // Le compte de mémoire ignore ce que le facteur a remis depuis : relevé avant de refuser.
            self.place.relever()?;
        }
        if self.ecrits >= self.prochain {
            self.prochain = self.ecrits.saturating_add(PAS);
            self.place.relever()?;
            self.place.disque(self.ecrits)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reserve_et_place_de_la_copie() {
        const GIO: u64 = 1024 * 1024 * 1024;
        assert_eq!(reserve(100 * GIO), GIO);
        assert_eq!(reserve(2 * GIO), GIO / 10, "une petite partition garde un vingtième");
        assert!(assez(3 * GIO, 100 * GIO, 2 * GIO));
        assert!(!assez(3 * GIO, 100 * GIO, 2 * GIO + 1), "la remise recopie le fichier avant d'effacer l'original");
        assert!(!assez(GIO - 1, 100 * GIO, 0));
    }

    #[test]
    fn occupation_des_boites_sans_suivre_les_liens() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("cabinet/trop/profond")).unwrap();
        std::fs::write(d.path().join("cabinet/a.age"), [0; 10]).unwrap();
        std::fs::write(d.path().join("b.age"), [0; 5]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", d.path().join("cabinet/lien")).unwrap();
        assert_eq!(occupation(d.path()), (15, 2));
        assert_eq!(occupation(&d.path().join("absent")), (0, 0));
    }

    #[test]
    fn plafond_refuse_puis_accepte_une_fois_remis() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("cabinet")).unwrap();
        let f = d.path().join("cabinet/a.age");
        let p = Place::new(d.path().to_path_buf(), 100);
        let mut s = p.ouvrir().unwrap();
        s.avancer(80).unwrap();
        std::fs::write(&f, [0; 80]).unwrap();
        s.avancer(20).unwrap();
        std::fs::write(&f, [0; 100]).unwrap();
        assert!(s.avancer(1).err().unwrap().message.contains("plafond"));
        assert!(p.ouvrir().is_err());
        std::fs::remove_file(&f).unwrap();
        assert!(p.ouvrir().is_ok(), "remis par le facteur : la place revient");
    }
}
