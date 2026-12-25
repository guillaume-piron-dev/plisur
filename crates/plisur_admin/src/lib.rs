//! Administration locale de Plisur (lot 1.7, doc 04 D4) : rien n'écoute sur le réseau, tout se fait en root sur le
//! serveur, en ligne de commande.
//!
//! - [`compte`] : création d'un compte (utilisateur système à mot de passe `*`, shell `plisur-sftp`, clé SSH Ed25519
//!   seule, profil, clés `age1pq` s'il reçoit) ; relations « qui peut écrire à qui ».
//! - [`ssh`] : la configuration complète d'OpenSSH (doc 04 § 4, constats C1 à C7 du doc 11).
//! - [`diagnostic`] : rapport pour le support ou un assistant d'IA, sans clé, sans nom de fichier ni de compte.
//! - [`facteur`] : préparation du facteur (clé des accusés, dossier du journal), vérification du journal chaîné et
//!   des accusés (lot 1.6).
//! - [`copie_journal`] : copie distante du journal par le syslog local, et rapprochement avec elle (EXG-17).
//! - [`verifier`] : l'autocontrôle du doc 10 § 4 et la fermeture par `RefuseConnection` en cas d'échec critique.
//! - [`systeme`] : ce qui touche au système (utilisateurs, propriétaires, écriture des fichiers), derrière un trait
//!   pour que les tests n'aient besoin ni de root ni de `useradd`.
//!
//! Tout est vérifié avant d'écrire quoi que ce soit, avec le code même qui relira la configuration
//! (`plisur_stockage`), et rien d'existant n'est écrasé.
//!
//! Linux seulement (doc 19) : sur un autre système, ce crate est vide et son programme s'arrête en le disant.
#![cfg(target_os = "linux")]

pub mod alerte;
pub mod annuaire;
pub mod autorite;
pub mod compte;
pub mod connexion;
pub mod copie_journal;
pub mod derogation;
pub mod diagnostic;
pub mod environnement;
pub mod facteur;
pub mod horloge;
pub mod migrer;
pub mod sauvegarde;
pub mod siem;
pub mod ssh;
pub mod systeme;
pub mod temoin;
pub mod verifier;

use std::fmt;

/// Erreur d'administration, en français, destinée à l'administrateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(String);

impl Erreur {
    /// Erreur avec ce message.
    pub fn new(message: impl Into<String>) -> Self {
        Erreur(message.into())
    }
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

/// Groupe système de tous les comptes Plisur (créé à l'installation du paquet).
pub const GROUPE_COMPTES: &str = "plisur-comptes";

/// Utilisateur et groupe système du facteur (créés à l'installation du paquet). Le groupe ouvre les boîtes des
/// comptes au facteur, et à lui seul.
pub const FACTEUR: &str = "plisur-facteur";

/// Noms qu'un compte Plisur ne peut pas prendre : comptes système courants de Debian et noms trompeurs.
const RESERVES: &[&str] = &[
    "root",
    "daemon",
    "bin",
    "sys",
    "sync",
    "games",
    "man",
    "lp",
    "mail",
    "news",
    "uucp",
    "proxy",
    "www-data",
    "backup",
    "list",
    "irc",
    "gnats",
    "nobody",
    "sshd",
    "messagebus",
    "systemd-network",
    "systemd-resolve",
    "systemd-timesync",
    "admin",
    "administrateur",
    "support",
    "untelec",
];

/// Nom de compte : 2 à 32 caractères, minuscule en tête, puis minuscules, chiffres, `_` ou `-` (ce que `useradd`
/// accepte par défaut sur Debian, en plus strict) ; ni nom système, ni nom commençant par `plisur`.
pub fn valider_nom(nom: &str) -> Result<(), Erreur> {
    let mut car = nom.chars();
    let forme = (2..=32).contains(&nom.len())
        && car.next().is_some_and(|c| c.is_ascii_lowercase())
        && car.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if !forme {
        return Err(Erreur::new(format!(
            "nom de compte refusé : « {} » (2 à 32 caractères : une minuscule, puis minuscules, chiffres, _ ou -)",
            nom.escape_debug()
        )));
    }
    if nom.starts_with("plisur") || RESERVES.contains(&nom) {
        return Err(Erreur::new(format!("nom de compte réservé : {nom}")));
    }
    Ok(())
}

/// Nom de groupe système (pour `--groupe-admin`) : mêmes caractères qu'un nom de compte, `_` permis en tête.
pub fn valider_groupe(nom: &str) -> Result<(), Erreur> {
    let mut car = nom.chars();
    let forme = (1..=32).contains(&nom.len())
        && car.next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && car.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if forme { Ok(()) } else { Err(Erreur::new(format!("nom de groupe refusé : « {} »", nom.escape_debug()))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms() {
        for bon in ["dupont", "cabinet", "atelier-dupont", "c2", "compta_2027"] {
            assert!(valider_nom(bon).is_ok(), "{bon}");
        }
        for mauvais in
            ["", "a", "Dupont", "2dupont", "-x", "dupont!", "du pont", "dupont\n", "root", "plisur-facteur", "été"]
        {
            assert!(valider_nom(mauvais).is_err(), "{mauvais:?}");
        }
        assert!(valider_nom(&"a".repeat(33)).is_err());
        assert!(valider_groupe("sudo").is_ok());
        assert!(valider_groupe("_admin").is_ok());
        assert!(valider_groupe("sudo plisur").is_err());
    }
}
