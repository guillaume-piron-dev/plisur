//! Client Plisur (phase 2, doc 04 § mode B) : tout ce qui se passe sur le poste de l'utilisateur.
//!
//! - [`identite`] : l'identité de l'utilisateur, née sur son poste et jamais ailleurs : une identité age
//!   post-quantique (`age1pq`, pour recevoir) et une clé de signature hybride Ed25519 + ML-DSA-65 (pour signer ses
//!   envois), doc 05 révisé le 22/12.
//! - [`carte`] : la carte de contact qu'on donne à ses correspondants (parties publiques seulement), son empreinte et
//!   le numéro de sécurité à comparer de vive voix, comme les « numéros de sécurité » de Signal.
//! - [`cles_publiques`] : les deux fichiers à remettre à l'administrateur pour qu'il crée le compte.
//! - [`kit`] : le kit de récupération, une seconde identité imprimée pour rouvrir ses fichiers sur un poste neuf.
//! - [`classement`] : le classement des fichiers reçus par une IA locale (`plisur-agent --classer`), désactivé
//!   par défaut, jamais un service en ligne.
//! - [`carnet`] : les contacts. Une clé de contact qui change bloque l'envoi jusqu'à une nouvelle vérification.
//! - [`envoi`] : envoyer en mode B, par morceaux chiffrés reprenables, avec un manifeste signé.
//! - [`ouverture`] : ouvrir ce qu'on a reçu, après avoir tout vérifié.
//! - [`ecart`] : mettre de côté un envoi refusé, sans rien détruire, pour qu'il ne revienne plus.
//! - [`accuses`] : les accusés de réception signés par le facteur du serveur, rapprochés des envois.
//! - [`audit`] : ce que le serveur annonce à tous (version, algorithmes), comparé à ce que Plisur règle (sonde
//!   externe, EXG-27).
//! - [`historique`] : les fichiers reçus et ouverts sur ce poste (écran Reçus).
//! - [`ssh`] : le serveur Plisur, joint par SSH post-quantique (`mlkem768x25519-sha256` seulement) avec sa clé
//!   d'hôte épinglée, puis SFTP : déposer en mode B, télécharger ce qui est reçu.
//! - [`diagnostic`] : l'état du client sur le poste, sans rien de secret (`plisur diagnostic`).
//! - [`mcp`] : le serveur MCP pour un agent IA (`plisur-mcp`) : chaque envoi confirmé par une personne, à un
//!   contact vérifié, depuis un seul dossier ; journal des actions de l'agent.
//! - [`dossier`] : où le client range ses fichiers, et comment il les écrit (d'un coup, réservés à l'utilisateur).
//!
//! Windows, Linux et macOS (doc 19 § 4) : rien ici ne dépend d'un système. La protection des clés par le système
//! (DPAPI sous Windows) vient avec le client Windows.

pub mod accuses;
pub mod audit;
mod borne;
pub mod carnet;
pub mod carte;
pub mod classement;
pub mod cles_publiques;
pub mod coffre;
pub mod connexion;
pub mod date;
pub mod debit;
mod deja_ouverts;
pub mod diagnostic;
pub mod dossier;
pub mod ecart;
pub mod envoi;
pub mod extraction;
pub mod historique;
pub mod identite;
pub mod kit;
pub mod mcp;
pub mod nom;
pub mod ouverture;
pub mod ssh;
mod texte;

/// Points d'entrée des cibles de fuzzing, seulement sous `cargo fuzz` et dans les essais : jamais dans le client livré.
#[cfg(any(fuzzing, test))]
#[doc(hidden)]
pub mod pour_le_fuzzing;

/// Erreur du client, dite en français avec ce qu'il faut faire ; elle ne contient jamais de clé secrète.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur(String);

impl Erreur {
    /// Erreur avec ce message.
    pub fn new(message: impl Into<String>) -> Self {
        Erreur(message.into())
    }
}

impl std::fmt::Display for Erreur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Erreur {}

impl From<plisur_signature::Erreur> for Erreur {
    fn from(e: plisur_signature::Erreur) -> Self {
        Erreur(e.to_string())
    }
}
