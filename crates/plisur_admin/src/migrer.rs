//! `plisur-admin migrer` (ticket #32) : met un serveur installé au format de cette version, sans rien effacer ni lire.
//!
//! - l'espace de chaque compte : 0710, au compte et au groupe du facteur (lot 1.6 ; avant : 0700, au compte seul) ;
//! - ses boîtes `sortie`, `entree`, `accuses` et ses boîtes de relation `sortie/<vers>` : 2770, setgid, au compte et
//!   au groupe du facteur ; créées si elles manquent ;
//! - les dépôts en attente dans `sortie/*` : rendus lisibles au facteur (son groupe, lecture de groupe) s'ils ne
//!   l'étaient pas, comme après une boîte privée de son bit setgid (constat C11). Leur contenu n'est jamais ouvert.
//!
//! - un compte dont l'utilisateur système manque (conteneur relancé depuis une image neuve : `/etc/passwd` est dans
//!   l'image, pas dans un volume) : recréé avec l'UID que garde son espace, s'il est celui d'un compte ordinaire ;
//! - dérogation D9 : le groupe `plisur-compat` et les comptes autorisés (`comptes_compat.txt`), pour la même raison.
//!
//! Idempotent : une seconde passe ne change rien. Un lien symbolique, ou un fichier là où un dossier est attendu, arrête
//! tout sans rien toucher de plus : c'est à examiner, pas à réparer.

use std::path::{Path, PathBuf};

use plisur_stockage::Configuration;

use crate::compte::{BOITES, Racines, SHELL_PLISUR, lister};
use crate::ssh::GROUPE_COMPAT;
use crate::systeme::{Systeme, dossier_nouveau, exiger_mode, regler_droits};
use crate::{Erreur, FACTEUR, GROUPE_COMPTES};

/// UID des comptes ordinaires que crée `useradd` sous Debian et Fedora (`UID_MIN` et `UID_MAX` de `/etc/login.defs`) :
/// un espace à un autre UID (root, un utilisateur système) ne dit pas quel compte recréer.
const UID_COMPTES: std::ops::RangeInclusive<u32> = 1000..=60000;

/// Ce que la migration a fait (une ligne par changement) et ce qu'elle laisse à l'administrateur.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Changements faits.
    pub faits: Vec<String>,
    /// Ce qu'elle n'a pas pu faire elle-même.
    pub a_faire: Vec<String>,
    /// Comptes examinés.
    pub comptes: usize,
}

/// Migre tous les comptes qui ont un profil.
pub fn migrer(r: &Racines, sys: &mut dyn Systeme) -> Result<Bilan, Erreur> {
    let facteur = sys
        .gid(FACTEUR)?
        .ok_or_else(|| Erreur::new(format!("groupe {FACTEUR} absent : le paquet Plisur est-il installé ?")))?;
    let config = Configuration::new(&r.config);
    let mut b = Bilan::default();
    for (nom, _) in lister(r)? {
        b.comptes = b.comptes.saturating_add(1);
        let espace = r.comptes.join(&nom);
        let uid = match sys.uid(&nom)? {
            Some(uid) => uid,
            None => match recreer(&nom, &espace, sys) {
                Ok(uid) => {
                    b.faits.push(format!("utilisateur {nom} recréé, avec l'UID {uid} de son espace"));
                    uid
                }
                Err(raison) => {
                    b.a_faire.push(format!(
                        "{nom} : profil présent mais utilisateur système absent, {raison} (recréer le compte)"
                    ));
                    continue;
                }
            },
        };
        let sys: &dyn Systeme = sys;
        au_format(&espace, 0o710, uid, facteur, sys, &mut b.faits)?;
        for boite in BOITES {
            au_format(&espace.join(boite), 0o2770, uid, facteur, sys, &mut b.faits)?;
        }
        let sortie = espace.join("sortie");
        // Boîtes des relations actuelles, puis toutes celles qui existent : une relation retirée peut laisser des
        // dépôts retenus, à garder lisibles.
        let mut boites: Vec<PathBuf> = match config.relations(&nom) {
            Ok(l) => l.into_iter().map(|v| sortie.join(v)).collect(),
            Err(_) => {
                b.a_faire.push(format!("{nom} : relations illisibles, boîtes de relation non vérifiées"));
                Vec::new()
            }
        };
        for entree in std::fs::read_dir(&sortie).map_err(|e| Erreur::new(format!("{} : {e}", sortie.display())))? {
            let p = entree.map_err(|e| Erreur::new(format!("{} : {e}", sortie.display())))?.path();
            if !boites.contains(&p) {
                boites.push(p);
            }
        }
        boites.sort();
        for boite in &boites {
            au_format(boite, 0o2770, uid, facteur, sys, &mut b.faits)?;
            depots_lisibles(boite, facteur, sys, &mut b.faits)?;
        }
    }
    // Dérogation D9 : le groupe et ses membres sont dans /etc/group, qu'un conteneur neuf n'a plus ; la liste des
    // comptes autorisés est gardée avec la configuration.
    let autorises = crate::derogation::autorises(r)?;
    if crate::derogation::lire(r)?.is_some() || !autorises.is_empty() {
        if sys.gid(GROUPE_COMPAT)?.is_none() {
            sys.creer_groupe(GROUPE_COMPAT)?;
            b.faits.push(format!("groupe {GROUPE_COMPAT} recréé"));
        }
        for nom in autorises {
            if sys.uid(&nom)?.is_some() && sys.appartenance(&nom, GROUPE_COMPAT, true)? {
                b.faits.push(format!("{nom} remis dans le groupe {GROUPE_COMPAT} (dérogation D9)"));
            }
        }
    }
    Ok(b)
}

/// Recrée l'utilisateur de `nom` avec l'UID que garde son espace ; la raison du refus sinon : pas d'espace, un lien ou
/// un fichier à sa place, ou un UID hors des comptes ordinaires.
fn recreer(nom: &str, espace: &Path, sys: &mut dyn Systeme) -> Result<u32, String> {
    match std::fs::symlink_metadata(espace) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(format!("{} n'est pas un dossier", espace.display())),
        Err(_) => return Err(format!("pas d'espace {}", espace.display())),
    }
    let (uid, _) = sys.proprietaire(espace).map_err(|e| e.to_string())?;
    if !UID_COMPTES.contains(&uid) {
        return Err(format!(
            "son espace est à l'UID {uid}, hors des comptes ordinaires ({} à {})",
            UID_COMPTES.start(),
            UID_COMPTES.end()
        ));
    }
    sys.recreer_utilisateur(nom, SHELL_PLISUR, GROUPE_COMPTES, uid).map_err(|e| e.to_string())?;
    Ok(uid)
}

/// Le dossier `chemin` existe, à `uid:gid`, en `mode` ; créé s'il manque.
fn au_format(
    chemin: &Path,
    mode: u32,
    uid: u32,
    gid: u32,
    sys: &dyn Systeme,
    faits: &mut Vec<String>,
) -> Result<(), Erreur> {
    use std::os::unix::fs::PermissionsExt as _;
    let meta = match std::fs::symlink_metadata(chemin) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            dossier_nouveau(chemin, mode)?;
            sys.donner(chemin, uid, gid)?;
            exiger_mode(chemin, mode)?;
            faits.push(format!("{} créé ({mode:04o})", chemin.display()));
            return Ok(());
        }
        Err(e) => return Err(Erreur::new(format!("{} : {e}", chemin.display()))),
        Ok(m) => m,
    };
    if !meta.is_dir() {
        return Err(Erreur::new(format!(
            "{} n'est pas un dossier (lien symbolique ou fichier) : migration arrêtée ; à examiner",
            chemin.display()
        )));
    }
    let (u, g) = sys.proprietaire(chemin)?;
    if (u, g) != (uid, gid) {
        sys.donner(chemin, uid, gid)?;
        faits.push(format!("{} : propriétaire {u}:{g} → {uid}:{gid}", chemin.display()));
    }
    let avant = std::fs::symlink_metadata(chemin)
        .map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?
        .permissions()
        .mode()
        & 0o7777;
    if avant != mode {
        exiger_mode(chemin, mode)?;
        faits.push(format!("{} : droits {avant:04o} → {mode:04o}", chemin.display()));
    }
    Ok(())
}

/// Les fichiers déposés dans `boite` : au groupe du facteur, lisibles par lui, rien pour les autres. Le propriétaire
/// (le déposant) ne change pas ; les liens et les dossiers ne sont pas suivis.
fn depots_lisibles(boite: &Path, facteur: u32, sys: &dyn Systeme, faits: &mut Vec<String>) -> Result<(), Erreur> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut n = 0usize;
    for entree in std::fs::read_dir(boite).map_err(|e| Erreur::new(format!("{} : {e}", boite.display())))? {
        let p = entree.map_err(|e| Erreur::new(format!("{} : {e}", boite.display())))?.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
        if !meta.is_file() {
            continue;
        }
        let (u, g) = sys.proprietaire(&p)?;
        // Un dépôt n'a qu'un nom : un lien dur (vers un fichier du système, laissé par une ancienne version) n'est pas
        // rendu lisible au facteur (contre-relecture du 24/12, C8).
        if std::os::unix::fs::MetadataExt::nlink(&meta) > 1 {
            faits.push(format!("{} laissé tel quel : lien dur, à examiner", p.display()));
            continue;
        }
        let mode = meta.permissions().mode() & 0o7777;
        // Bits du déposant gardés (sans setuid ni setgid), lecture pour le facteur, rien pour les autres.
        let voulu = (mode & 0o760) | 0o040;
        if g != facteur || mode != voulu {
            if g != facteur {
                sys.donner(&p, u, facteur)?;
            }
            regler_droits(&p, voulu)?;
            n = n.saturating_add(1);
        }
    }
    if n > 0 {
        faits.push(format!("{} : {n} dépôt(s) en attente rendus lisibles au facteur", boite.display()));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt as _;

    /// Système en mémoire : `dupont` (1001) et `cabinet` (1002) existent ; les propriétaires sont tenus à jour par
    /// `donner`, et valent 0:0 (root) pour tout ce que la migration n'a pas encore donné.
    struct Faux {
        proprietaires: RefCell<BTreeMap<PathBuf, (u32, u32)>>,
        recrees: BTreeMap<String, u32>,
        groupes: BTreeMap<String, Vec<String>>,
    }

    impl Faux {
        fn nouveau() -> Faux {
            Faux { proprietaires: RefCell::new(BTreeMap::new()), recrees: BTreeMap::new(), groupes: BTreeMap::new() }
        }
    }

    impl Systeme for Faux {
        fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
            Ok(match nom {
                "dupont" => Some(1001),
                "cabinet" => Some(1002),
                _ => self.recrees.get(nom).copied(),
            })
        }
        fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok(if groupe == FACTEUR { Some(998) } else { self.groupes.contains_key(groupe).then_some(995) })
        }
        fn creer_utilisateur(&mut self, _: &str, _: &str, _: &str) -> Result<(), Erreur> {
            Ok(())
        }
        fn recreer_utilisateur(&mut self, nom: &str, shell: &str, groupe: &str, uid: u32) -> Result<(), Erreur> {
            assert_eq!((shell, groupe), (SHELL_PLISUR, GROUPE_COMPTES));
            if [1001, 1002].contains(&uid) || self.recrees.values().any(|u| *u == uid) {
                return Err(Erreur::new(format!("UID {uid} déjà pris")));
            }
            self.recrees.insert(nom.to_owned(), uid);
            Ok(())
        }
        fn creer_groupe(&mut self, groupe: &str) -> Result<(), Erreur> {
            self.groupes.insert(groupe.to_owned(), Vec::new());
            Ok(())
        }
        fn membres(&self, groupe: &str) -> Result<Vec<String>, Erreur> {
            Ok(self.groupes.get(groupe).cloned().unwrap_or_default())
        }
        fn appartenance(&mut self, nom: &str, groupe: &str, membre: bool) -> Result<bool, Erreur> {
            let m = self.groupes.get_mut(groupe).unwrap();
            if m.iter().any(|n| n == nom) == membre {
                return Ok(false);
            }
            m.push(nom.to_owned());
            Ok(true)
        }
        fn donner(&self, chemin: &Path, uid: u32, gid: u32) -> Result<(), Erreur> {
            self.proprietaires.borrow_mut().insert(chemin.to_owned(), (uid, gid));
            Ok(())
        }
        fn proprietaire(&self, chemin: &Path) -> Result<(u32, u32), Erreur> {
            Ok(self.proprietaires.borrow().get(chemin).copied().unwrap_or((0, 0)))
        }
    }

    fn mode(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
    }

    fn profil(r: &Racines, compte: &str, reception: &str) {
        let texte = format!("reception = {reception}\nplisur = non\ntaille_max_depot = 1024\n");
        std::fs::write(r.config.join(format!("comptes/{compte}.txt")), texte).unwrap();
    }

    /// Un serveur au format d'avant le lot 1.6 : espaces en 0700, boîtes sans setgid, la boîte de la relation dupont →
    /// cabinet manquante.
    fn ancien_format(d: &Path) -> Racines {
        let r = Racines { config: d.join("etc/plisur"), comptes: d.join("srv/plisur/comptes") };
        for sous in ["comptes", "relations", "destinataires", "cles"] {
            std::fs::create_dir_all(r.config.join(sous)).unwrap();
        }
        profil(&r, "dupont", "non");
        profil(&r, "cabinet", "oui");
        std::fs::write(r.config.join("relations/dupont.txt"), "cabinet\n").unwrap();
        for compte in ["dupont", "cabinet"] {
            let e = r.comptes.join(compte);
            for b in BOITES {
                std::fs::create_dir_all(e.join(b)).unwrap();
                std::fs::set_permissions(e.join(b), std::fs::Permissions::from_mode(0o770)).unwrap();
            }
            std::fs::set_permissions(&e, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        r
    }

    #[test]
    fn ancien_format_mis_a_jour_puis_rien_a_faire() {
        let d = tempfile::tempdir().unwrap();
        let r = ancien_format(d.path());
        // Un dépôt retenu dans la boîte d'une relation retirée depuis : illisible pour le facteur.
        let retenue = r.comptes.join("dupont/sortie/martin");
        std::fs::create_dir(&retenue).unwrap();
        std::fs::write(retenue.join("a.age"), b"chiffre").unwrap();
        std::fs::set_permissions(retenue.join("a.age"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut sys = Faux::nouveau();

        let b = migrer(&r, &mut sys).unwrap();
        assert_eq!(b.comptes, 2);
        assert!(b.a_faire.is_empty(), "{:?}", b.a_faire);
        assert_eq!(mode(&r.comptes.join("dupont")), 0o710);
        for compte in ["dupont", "cabinet"] {
            for boite in BOITES {
                assert_eq!(mode(&r.comptes.join(compte).join(boite)), 0o2770, "{compte}/{boite}");
            }
        }
        let relation = r.comptes.join("dupont/sortie/cabinet");
        assert_eq!(mode(&relation), 0o2770, "boîte de relation créée");
        assert_eq!(sys.proprietaire(&relation).unwrap(), (1001, 998));
        assert_eq!(mode(&retenue), 0o2770);
        assert_eq!(mode(&retenue.join("a.age")), 0o640);
        assert_eq!(sys.proprietaire(&retenue.join("a.age")).unwrap(), (0, 998), "déposant gardé, groupe du facteur");
        assert_eq!(std::fs::read(retenue.join("a.age")).unwrap(), b"chiffre", "contenu intact");
        assert!(b.faits.iter().any(|f| f.contains("1 dépôt(s) en attente")), "{:?}", b.faits);

        // Idempotent.
        let encore = migrer(&r, &mut sys).unwrap();
        assert!(encore.faits.is_empty(), "{:?}", encore.faits);
    }

    /// Contre-relecture du 24/12, C8 : un lien dur vers un fichier « du système » posé dans une boîte n'est jamais rendu
    /// lisible au facteur ; il est signalé.
    #[test]
    fn lien_dur_dans_une_boite_laisse_tel_quel() {
        let d = tempfile::tempdir().unwrap();
        let r = ancien_format(d.path());
        let systeme = d.path().join("shadow");
        std::fs::write(&systeme, b"secret").unwrap();
        std::fs::set_permissions(&systeme, std::fs::Permissions::from_mode(0o600)).unwrap();
        let boite = r.comptes.join("dupont/sortie/martin");
        std::fs::create_dir(&boite).unwrap();
        std::fs::hard_link(&systeme, boite.join("b.age")).unwrap();
        let mut sys = Faux::nouveau();
        let b = migrer(&r, &mut sys).unwrap();
        assert_eq!(mode(&systeme), 0o600, "lien dur laissé tel quel");
        assert!(b.faits.iter().any(|f| f.contains("lien dur")), "{:?}", b.faits);
    }

    #[test]
    fn conteneur_neuf_comptes_recrees_avec_l_uid_de_leur_espace() {
        let d = tempfile::tempdir().unwrap();
        let r = ancien_format(d.path());
        // durand : profil et espace gardés par les volumes, utilisateur absent de l'image neuve.
        profil(&r, "durand", "non");
        let espace = r.comptes.join("durand");
        for boite in BOITES {
            std::fs::create_dir_all(espace.join(boite)).unwrap();
        }
        let mut sys = Faux::nouveau();
        sys.donner(&espace, 1003, 998).unwrap();
        // martin : son espace est à root, rien ne dit quel était son UID.
        profil(&r, "martin", "non");
        std::fs::create_dir_all(r.comptes.join("martin")).unwrap();
        // Dérogation déclarée, dupont autorisé : le groupe manque aussi.
        std::fs::write(crate::derogation::fichier(&r), "port 2222\n").unwrap();
        std::fs::write(crate::derogation::fichier_autorises(&r), "dupont\n").unwrap();

        let b = migrer(&r, &mut sys).unwrap();
        assert_eq!(sys.recrees.get("durand"), Some(&1003), "{:?}", b.faits);
        assert!(!sys.recrees.contains_key("martin"));
        assert_eq!(b.a_faire.len(), 1, "{:?}", b.a_faire);
        assert!(b.a_faire[0].starts_with("martin") && b.a_faire[0].contains("UID 0"), "{:?}", b.a_faire);
        assert_eq!(mode(&espace), 0o710);
        assert_eq!(sys.proprietaire(&espace.join("entree")).unwrap(), (1003, 998));
        assert_eq!(sys.membres(GROUPE_COMPAT).unwrap(), ["dupont"]);
        let encore = migrer(&r, &mut sys).unwrap();
        assert!(encore.faits.is_empty(), "{:?}", encore.faits);
    }

    #[test]
    fn lien_symbolique_arrete_tout() {
        let d = tempfile::tempdir().unwrap();
        let r = ancien_format(d.path());
        let cible = d.path().join("ailleurs");
        std::fs::create_dir(&cible).unwrap();
        let entree = r.comptes.join("cabinet/entree");
        std::fs::remove_dir(&entree).unwrap();
        std::os::unix::fs::symlink(&cible, &entree).unwrap();
        let e = migrer(&r, &mut Faux::nouveau()).unwrap_err().to_string();
        assert!(e.contains("n'est pas un dossier"), "{e}");
        assert_eq!(mode(&cible) & 0o7000, 0, "la cible du lien n'a reçu aucun bit");
    }

    #[test]
    fn utilisateur_absent_laisse_a_l_administrateur() {
        let d = tempfile::tempdir().unwrap();
        let r = ancien_format(d.path());
        profil(&r, "durand", "non");
        let b = migrer(&r, &mut Faux::nouveau()).unwrap();
        assert_eq!(b.comptes, 3);
        assert_eq!(b.a_faire.len(), 1);
        assert!(b.a_faire[0].starts_with("durand"));
    }
}
