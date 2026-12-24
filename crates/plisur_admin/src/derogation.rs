//! Dérogation D9 (doc 11, doc 04 § 4, ticket #44) : un accès sans post-quantique, compte par compte, pour un
//! partenaire qui ne peut vraiment pas mettre à jour son client (OpenSSH 9.5 livré avec Windows, logiciel métier sur
//! libssh2 : doc 17).
//!
//! OpenSSH ne règle pas l'échange de clés compte par compte (il a lieu avant que le compte soit connu) : une seconde
//! instance de `sshd`, sur un port séparé, réservée au groupe `plisur-compat`, accepte en plus `curve25519-sha256`. Elle
//! reprend la fermeture et les révocations de l'instance principale, et chaque dépôt qui y arrive est marqué
//! « transport classique » (journal, accusé, manifeste). Désactivée par défaut ; `verifier` signale qu'elle est active.

use std::path::{Path, PathBuf};

use crate::compte::{Racines, lister};
use crate::ssh::GROUPE_COMPAT;
use crate::systeme::{Systeme, ecrire_remplacer};
use crate::{Erreur, valider_nom};

/// Unité systemd de l'instance (livrée désactivée par les paquets).
pub const UNITE: &str = "plisur-sshd-compat.service";

/// `derogation.txt` : sa présence rend la dérogation active ; il donne le port.
pub fn fichier(r: &Racines) -> PathBuf {
    r.config.join("derogation.txt")
}

/// `comptes_compat.txt` : les comptes autorisés sur l'instance de la dérogation, un par ligne. Le groupe
/// `plisur-compat` est dans `/etc/group`, qu'un conteneur relancé depuis une image neuve n'a plus : `migrer` le recrée
/// et y remet ces comptes.
pub fn fichier_autorises(r: &Racines) -> PathBuf {
    r.config.join("comptes_compat.txt")
}

/// Les comptes autorisés, tels que les a consignés [`autoriser`] ; un nom invalide est refusé.
pub fn autorises(r: &Racines) -> Result<Vec<String>, Erreur> {
    let f = fichier_autorises(r);
    let texte = match std::fs::read_to_string(&f) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", f.display()))),
    };
    let mut noms = Vec::new();
    for l in texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        valider_nom(l).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))?;
        noms.push(l.to_owned());
    }
    Ok(noms)
}

/// Port de la dérogation si elle est active.
pub fn lire(r: &Racines) -> Result<Option<u16>, Erreur> {
    let f = fichier(r);
    let texte = match std::fs::read_to_string(&f) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", f.display()))),
    };
    lire_texte(&texte).map(Some).ok_or_else(|| Erreur::new(format!("{} : « port <numéro> » attendu", f.display())))
}

/// Le port écrit dans `derogation.txt` (`port <n>`, commentaires `#` permis).
pub fn lire_texte(texte: &str) -> Option<u16> {
    let mut lignes = texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    let port = lignes.next()?.strip_prefix("port ")?.parse::<u16>().ok().filter(|p| *p != 0)?;
    lignes.next().is_none().then_some(port)
}

/// Déclare la dérogation sur `port` : groupe `plisur-compat` créé s'il manque, `derogation.txt` écrit. La configuration
/// de l'instance est écrite ensuite par [`crate::verifier::installer_tout`].
pub fn declarer(r: &Racines, port: u16, sys: &mut dyn Systeme) -> Result<Vec<String>, Erreur> {
    let mut fait = Vec::new();
    if sys.gid(GROUPE_COMPAT)?.is_none() {
        sys.creer_groupe(GROUPE_COMPAT)?;
        fait.push(format!("groupe {GROUPE_COMPAT} créé (vide : plisur-admin compte compat <compte> oui)"));
    }
    ecrire_remplacer(
        &fichier(r),
        &format!(
            "# Dérogation D9 active (plisur-admin derogation activer) : accès sans post-quantique pour les comptes du\n\
             # groupe {GROUPE_COMPAT}. La retirer : plisur-admin derogation desactiver.\nport {port}\n"
        ),
        0o644,
    )?;
    fait.push(format!("dérogation déclarée : {}, port {port}", fichier(r).display()));
    Ok(fait)
}

/// Retire la déclaration : `derogation.txt` renommé en `derogation.levee_<date>.txt` (gardé). Les membres du groupe ne
/// changent pas : une nouvelle activation les retrouve.
pub fn lever(r: &Racines, date: &str) -> Result<Option<PathBuf>, Erreur> {
    let f = fichier(r);
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(None);
    }
    let archive = r.config.join(format!("derogation.levee_{date}.txt"));
    std::fs::rename(&f, &archive).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))?;
    Ok(Some(archive))
}

/// Autorise `nom` sur l'instance de la dérogation (`oui`), ou le lui retire. Vrai si quelque chose a changé.
pub fn autoriser(r: &Racines, nom: &str, oui: bool, sys: &mut dyn Systeme) -> Result<bool, Erreur> {
    valider_nom(nom)?;
    if !lister(r)?.iter().any(|(n, _)| n == nom) || sys.uid(nom)?.is_none() {
        return Err(Erreur::new(format!("compte inconnu : {nom}")));
    }
    if sys.gid(GROUPE_COMPAT)?.is_none() {
        return Err(Erreur::new(format!(
            "groupe {GROUPE_COMPAT} absent : déclarer d'abord la dérogation (plisur-admin derogation activer --port <n>)"
        )));
    }
    let change = sys.appartenance(nom, GROUPE_COMPAT, oui)?;
    let mut liste = autorises(r)?;
    let consigne = liste.iter().any(|n| n == nom);
    if consigne != oui {
        if oui {
            liste.push(nom.to_owned());
            liste.sort();
        } else {
            liste.retain(|n| n != nom);
        }
        let mut texte = format!(
            "# Comptes autorisés sur l'instance de la dérogation D9 (plisur-admin compte compat). Gardé pour migrer,\n\
             # qui les remet dans le groupe {GROUPE_COMPAT} d'un conteneur neuf.\n"
        );
        for n in &liste {
            texte.push_str(n);
            texte.push('\n');
        }
        ecrire_remplacer(&fichier_autorises(r), &texte, 0o644)?;
    }
    Ok(change || consigne != oui)
}

/// Le fichier de l'instance existe-t-il, sans suivre de lien ?
pub fn existe(chemin: &Path) -> bool {
    std::fs::symlink_metadata(chemin).is_ok_and(|m| m.is_file())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn port_lu_strictement() {
        assert_eq!(lire_texte("# commentaire\nport 2222\n"), Some(2222));
        for faux in ["", "port", "port 0", "port 70000", "port 22 23", "port 2222\nport 2223", "Port 2222"] {
            assert_eq!(lire_texte(faux), None, "{faux:?}");
        }
    }

    #[derive(Default)]
    struct Faux {
        groupes: BTreeMap<String, Vec<String>>,
    }

    impl Systeme for Faux {
        fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
            Ok((nom == "dupont").then_some(1001))
        }
        fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok(self.groupes.contains_key(groupe).then_some(997))
        }
        fn creer_utilisateur(&mut self, _: &str, _: &str, _: &str) -> Result<(), Erreur> {
            Ok(())
        }
        fn donner(&self, _: &Path, _: u32, _: u32) -> Result<(), Erreur> {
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
            if membre {
                m.push(nom.to_owned());
            } else {
                m.retain(|n| n != nom);
            }
            Ok(true)
        }
    }

    fn racines(d: &Path) -> Racines {
        let r = Racines { config: d.join("etc/plisur"), comptes: d.join("srv/plisur/comptes") };
        std::fs::create_dir_all(r.config.join("comptes")).unwrap();
        std::fs::write(r.config.join("comptes/dupont.txt"), "reception = non\nplisur = non\ntaille_max_depot = 1\n")
            .unwrap();
        r
    }

    #[test]
    fn declarer_autoriser_lever() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        assert!(autoriser(&r, "dupont", true, &mut sys).is_err(), "pas de groupe avant la déclaration");
        assert_eq!(lire(&r).unwrap(), None);
        let fait = declarer(&r, 2222, &mut sys).unwrap();
        assert_eq!(fait.len(), 2, "groupe créé, fichier écrit");
        assert_eq!(lire(&r).unwrap(), Some(2222));
        assert!(autoriser(&r, "dupont", true, &mut sys).unwrap());
        assert_eq!(sys.membres(GROUPE_COMPAT).unwrap(), ["dupont"]);
        assert_eq!(autorises(&r).unwrap(), ["dupont"], "consigné pour migrer");
        assert!(autoriser(&r, "dupont", false, &mut sys).unwrap());
        assert!(autorises(&r).unwrap().is_empty());
        assert!(autoriser(&r, "dupont", true, &mut sys).unwrap());
        assert!(autoriser(&r, "inconnu", true, &mut sys).is_err());
        assert_eq!(declarer(&r, 2223, &mut sys).unwrap().len(), 1, "groupe déjà là");
        let archive = lever(&r, "2026-12-22T10-00-00Z").unwrap().unwrap();
        assert!(archive.exists());
        assert_eq!(lire(&r).unwrap(), None);
        assert_eq!(lever(&r, "x").unwrap(), None);
        assert_eq!(sys.membres(GROUPE_COMPAT).unwrap(), ["dupont"], "membres gardés pour une prochaine activation");
    }
}
