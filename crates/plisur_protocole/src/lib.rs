//! Lecture et écriture **bornées** des paquets SFTP version 3
//! (draft-ietf-secsh-filexfer-02, la version parlée par OpenSSH, WinSCP et FileZilla).
//!
//! Ce module est purement structurel : il ne touche à aucun fichier. Toute entrée malformée donne une
//! erreur typée, jamais une panique (lints du dépôt), et chaque longueur est bornée avant allocation.

mod attributs;
mod chemin;
mod erreur;
mod octets;
mod paquet;
mod trame;

pub use attributs::Attributs;
pub use chemin::{CheminInvalide, valider_chemin, valider_composant};
pub use erreur::ErreurDecodage;
pub use paquet::{CodeStatut, EntreeNom, Reponse, Requete, drapeaux_ouverture};
pub use trame::{ErreurTrame, lire_paquet};

/// Version du protocole négociée par ce serveur.
pub const VERSION_SFTP: u32 = 3;

/// Taille maximale d'un paquet, longueur exclue (même valeur que `SFTP_MAX_MSG_LENGTH` d'OpenSSH).
pub const TAILLE_MAX_PAQUET: usize = 256 * 1024;

/// Taille maximale d'un chemin reçu, en octets.
pub const TAILLE_MAX_CHEMIN: usize = 4096;

/// Taille maximale d'un identifiant de fichier ouvert (« handle »), fixée par la spécification.
pub const TAILLE_MAX_HANDLE: usize = 256;

/// Taille maximale d'un bloc de données dans `SSH_FXP_WRITE` ou `SSH_FXP_DATA`.
pub const TAILLE_MAX_DONNEES: usize = TAILLE_MAX_PAQUET - 1024;

/// Nombre maximal d'extensions acceptées dans `SSH_FXP_INIT` / `SSH_FXP_VERSION` et dans des attributs.
pub const MAX_EXTENSIONS: usize = 32;

/// Taille maximale d'une chaîne courte (nom d'extension, message d'erreur, étiquette de langue).
pub const TAILLE_MAX_CHAINE_COURTE: usize = 1024;
