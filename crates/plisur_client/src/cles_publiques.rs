//! Les deux fichiers à remettre à l'administrateur (guide du destinataire, § 3) pour qu'il crée le compte : les clés de
//! réception (celle de l'identité et celle du kit, une par ligne) et la clé SSH. Que des clés publiques.

use std::path::{Path, PathBuf};

use crate::identite::Identite;
use crate::ouverture::nom_libre;
use crate::{Erreur, dossier, ssh};

/// Les fichiers écrits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enregistrees {
    /// Clés de réception (`plisur-admin compte creer … --destinataires`).
    pub reception: PathBuf,
    /// Clé SSH (`--cle-ssh`), créée sur le poste si elle ne l'était pas encore.
    pub ssh: PathBuf,
}

/// Écrit les deux fichiers dans `vers`, un dossier existant, sous un nom libre : rien n'est écrasé. En ASCII ou UTF-8,
/// jamais en UTF-16, que le serveur refuse.
pub fn enregistrer(dossier_client: &Path, vers: &Path) -> Result<Enregistrees, Erreur> {
    if !vers.is_dir() {
        return Err(Erreur::new(format!("{} : un dossier existant est attendu", vers.display())));
    }
    let identite = Identite::lire(dossier_client)?;
    let carte = identite.carte()?;
    let cle_ssh = ssh::cle_ssh_publique(&ssh::cle_ssh(dossier_client, identite.nom())?)?;
    let base = identite.nom_de_fichier();
    let ecrire = |suffixe: &str, texte: String| -> Result<PathBuf, Erreur> {
        let f = nom_libre(vers, &format!("{base}_{suffixe}.pub"))?;
        dossier::ecrire_prive(&f, texte.as_bytes(), true)?;
        Ok(f)
    };
    let reception = ecrire("age", format!("{}\n{}\n", carte.age, carte.recuperation))?;
    let ssh = ecrire("ssh", format!("{cle_ssh}\n")).inspect_err(|_| {
        // Jamais l'un sans l'autre.
        let _ = std::fs::remove_file(&reception);
    })?;
    Ok(Enregistrees { reception, ssh })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn deux_fichiers_de_cles_publiques_sans_rien_ecraser() {
        let t = tempfile::tempdir().unwrap();
        let (client, vers) = (t.path().join("client"), t.path().join("usb"));
        assert!(enregistrer(&client, t.path()).is_err(), "pas sans identité");
        let carte = Identite::creer(&client, "Cabinet Zoé/1").unwrap().carte().unwrap();
        assert!(enregistrer(&client, &vers).unwrap_err().to_string().contains("dossier existant"));
        std::fs::create_dir(&vers).unwrap();
        let un = enregistrer(&client, &vers).unwrap();
        assert_eq!(un.reception, vers.join("Cabinet_Zoé_1_age.pub"));
        let age = std::fs::read_to_string(&un.reception).unwrap();
        assert_eq!(age.lines().collect::<Vec<_>>(), [carte.age.as_str(), carte.recuperation.as_str()]);
        assert!(age.lines().all(|l| l.starts_with("age1pq1")) && age.ends_with('\n'));
        let ssh = std::fs::read_to_string(&un.ssh).unwrap();
        assert!(ssh.starts_with("ssh-ed25519 AAAA") && ssh.lines().count() == 1);
        // La même clé SSH, à côté : rien d'écrasé.
        let deux = enregistrer(&client, &vers).unwrap();
        assert!(deux.ssh != un.ssh && deux.reception != un.reception);
        assert_eq!(std::fs::read_to_string(&deux.ssh).unwrap(), ssh);
        assert_eq!(std::fs::read_dir(&vers).unwrap().count(), 4);
        assert!(!format!("{age}{ssh}").contains("SECRET") && !ssh.contains("PRIVATE"));
    }
}
