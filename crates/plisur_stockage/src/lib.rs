//! Stockage sur disque de Plisur (lot 1.4).
//!
//! - **Mode A** (`/envoyer`) : le fichier reçu en clair est chiffré au fil de l'eau vers les clés `age1pq` du
//!   destinataire ; seul le chiffré touche le disque, sous un identifiant aléatoire. Le nom, la taille, l'empreinte
//!   du clair et les dates vont dans un manifeste chiffré séparé (doc 05).
//! - **Mode B** (`/plisur`) : le fichier arrive déjà chiffré par le client Plisur ; on vérifie seulement que c'est un
//!   fichier age dont la clé n'est enveloppée que pour des destinataires post-quantiques (EXG-14), puis on le
//!   stocke tel quel.
//!
//! Un dépôt s'écrit d'abord sous un nom en `.partiel` ; il ne prend son nom définitif (signal pour le facteur)
//! qu'après l'écriture du manifeste. Un dépôt abandonné est effacé.
//!
//! Arborescence d'un compte (doc 04 § 5) : `sortie/<destinataire>/`, `entree/`, `accuses/`. Configuration lue dans
//! `comptes/<compte>.txt` (profil du compte), `relations/<compte>.txt` (un destinataire par ligne) et
//! `destinataires/<compte>.txt` (une clé `age1pq1…` par ligne), relues à chaque usage.

mod config;
mod disque;
mod entete;
mod manifeste;
mod place;

pub use config::{Configuration, DESTINATAIRES_MAX, Profil, destinataires_depuis_texte};
pub use disque::{
    DepotDisque, DepotTermineDisque, LectureFichier, MARQUE_CLASSIQUE, SUFFIXE_TRANSPORT, StockageDisque, Transport,
};
pub use entete::{EntetePq, verifier_entete_pq};
pub use manifeste::MANIFESTE_VERSION;
pub use place::{FICHIERS_MAX, QUOTA_PAR_DEFAUT, occupation};
