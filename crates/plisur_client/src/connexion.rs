//! Le fichier de connexion remis par l'administrateur (`plisur-admin compte connexion`) : adresse, port, compte,
//! empreinte du serveur et clé des accusés, en une fois.
//!
//! Il n'est **pas une preuve** : qui peut le changer en route peut y mettre son propre serveur. L'empreinte se compare
//! avec celle que l'administrateur donne par un autre chemin, avant d'enregistrer quoi que ce soit.

use std::path::Path;

use crate::ssh::Serveur;
use crate::texte::champs;
use crate::{Erreur, accuses, dossier};

/// Première ligne du fichier.
pub const ENTETE: &str = "plisur-connexion v1";

/// Ce que dit un fichier de connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FichierConnexion {
    /// Le serveur, et le compte de l'utilisateur sur lui.
    pub serveur: Serveur,
    /// La clé publique des accusés (`plisur-accuses-hybride:…`), si le serveur en rend.
    pub cle_accuses: Option<String>,
}

/// Un texte passé par un courriel ou un éditeur Windows : sans marque d'ordre, fins de ligne simples.
fn normal(texte: &str) -> String {
    let t = texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n");
    format!("{}\n", t.trim_end())
}

impl FichierConnexion {
    /// Lit `fichier`.
    pub fn lire(fichier: &Path) -> Result<FichierConnexion, Erreur> {
        FichierConnexion::depuis_texte(&dossier::lire(fichier)?)
    }

    /// Vrai si `fichier` commence comme un fichier de connexion (ce qu'on glisse sur la fenêtre peut être autre chose).
    pub fn en_est_un(fichier: &Path) -> bool {
        dossier::lire(fichier).is_ok_and(|t| normal(&t).lines().next() == Some(ENTETE))
    }

    /// Relit son texte ; chaque champ est vérifié comme s'il était tapé.
    pub fn depuis_texte(texte: &str) -> Result<FichierConnexion, Erreur> {
        let t = normal(texte);
        let cles = ["hote", "port", "compte", "empreinte"];
        let (v, o) = champs(&t, "fichier de connexion", ENTETE, &cles, &["cle-accuses"])?;
        let [hote, port, compte, empreinte] = v.as_slice() else {
            return Err(Erreur::new("fichier de connexion illisible"));
        };
        let cle_accuses = match o.first().copied().flatten() {
            Some(c) => {
                accuses::CleFacteur::depuis_fichier(c)?;
                Some(c.to_owned())
            }
            None => None,
        };
        Ok(FichierConnexion { serveur: Serveur::depuis_saisie(hote, port, compte, empreinte)?, cle_accuses })
    }

    /// Enregistre le serveur et la clé des accusés, si `empreinte`, reçue par un autre chemin, est bien celle du fichier.
    pub fn enregistrer(&self, dossier_client: &Path, empreinte: &str) -> Result<(), Erreur> {
        let s = &self.serveur;
        let entendue = Serveur::depuis_saisie(&s.hote, &s.port.to_string(), &s.compte, empreinte)?;
        if entendue.empreinte != s.empreinte {
            return Err(Erreur::new(
                "l'empreinte donnée n'est pas celle du fichier : rien n'est enregistré. Le fichier a pu être changé en \
                 route ; demandez à l'administrateur",
            ));
        }
        s.enregistrer(dossier_client)?;
        if let Some(c) = &self.cle_accuses {
            accuses::ajouter_cle(dossier_client, c)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn texte() -> String {
        format!("{ENTETE}\nhote: sftp.exemple.fr\nport: 2222\ncompte: cabinet\nempreinte: SHA256:{}\n", "A".repeat(43))
    }

    #[test]
    fn lu_meme_apres_un_editeur_windows() {
        let c = FichierConnexion::depuis_texte(&texte()).unwrap();
        assert_eq!(
            (c.serveur.hote.as_str(), c.serveur.port, c.serveur.compte.as_str()),
            ("sftp.exemple.fr", 2222, "cabinet")
        );
        let windows = format!("\u{feff}{}\r\n", texte().replace('\n', "\r\n"));
        assert_eq!(FichierConnexion::depuis_texte(&windows).unwrap(), c);
        for mauvais in [
            String::new(),
            texte().replace("2222", "0"),
            texte().replace("SHA256:A", "SHA256:"),
            texte().replace("cabinet", "Cabinet"),
            texte().replace("hote: ", "hôte: "),
            format!("{}autre: x\n", texte()),
            format!("{}cle-accuses: n'importe quoi\n", texte()),
        ] {
            assert!(FichierConnexion::depuis_texte(&mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn rien_n_est_enregistre_sans_la_bonne_empreinte() {
        let t = tempfile::tempdir().unwrap();
        let c = FichierConnexion::depuis_texte(&texte()).unwrap();
        for fausse in ["", "SHA256:", &format!("SHA256:{}", "B".repeat(43))] {
            assert!(c.enregistrer(t.path(), fausse).is_err());
            assert!(Serveur::lire(t.path()).is_err());
        }
        c.enregistrer(t.path(), &format!("SHA256:{}", "A".repeat(43))).unwrap();
        assert_eq!(Serveur::lire(t.path()).unwrap(), c.serveur);
        let f = t.path().join("connexion.txt");
        std::fs::write(&f, texte()).unwrap();
        assert!(FichierConnexion::en_est_un(&f) && !FichierConnexion::en_est_un(&t.path().join("serveur.txt")));
    }
}
