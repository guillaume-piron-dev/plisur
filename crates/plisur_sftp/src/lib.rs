//! Cœur du sous-système SFTP de Plisur (lot 1.2, docs/04 § 6).
//!
//! Ce crate ne touche ni au réseau, ni au disque, ni au système : il reçoit des [`plisur_protocole::Requete`]
//! déjà décodées et rend des [`plisur_protocole::Reponse`], en s'appuyant sur un [`Stockage`] fourni par
//! l'appelant. Le stockage réel (chiffrement à la réception, lot 1.4) et l'enfermement du processus (lot 1.3)
//! vivent ailleurs ; ici, tout se teste en mémoire.
//!
//! Ce que voit le client :
//!
//! ```text
//! /envoyer/<destinataire>/   dépôt en écriture seule, chiffré à la réception (mode A)
//! /plisur/<destinataire>/    dépôt en écriture seule de fichiers déjà chiffrés (mode B)
//! /recus/                    lecture seule ; absent pour un compte « déposant »
//! /accuses/                  lecture seule
//! ```
//!
//! Tout le reste est refusé : pas de dossier à créer, pas de lien, pas de renommage en dehors du fichier
//! qu'on vient de déposer, pas d'écriture à un autre endroit que la fin du fichier en cours.

mod boucle;
mod date;
mod droits;
mod session;
mod stockage;
mod vue;

pub use boucle::{Arret, Fin, servir};
pub use droits::Droits;
pub use session::{Bilan, Issue, LECTURE_MAX, MAX_DEPOTS_SESSION, MAX_POIGNEES, Session};
pub use stockage::{Depot, DepotTermine, ErreurStockage, FichierLisible, Lecture, Manifeste, Stockage};
pub use vue::{Emplacement, Zone};
