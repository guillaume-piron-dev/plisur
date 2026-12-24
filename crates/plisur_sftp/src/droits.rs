//! Droits du compte connecté, tels que `plisur-admin` les a écrits.

use std::collections::BTreeSet;

/// Ce que le compte connecté a le droit de faire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Droits {
    /// Nom du compte (affiché comme propriétaire dans les listes).
    pub compte: String,
    /// Destinataires vers lesquels ce compte peut déposer (`relations/<compte>.txt`).
    pub destinataires: BTreeSet<String>,
    /// Le compte reçoit des fichiers : `/recus` existe. Faux pour un compte « déposant ».
    pub reception: bool,
    /// Le compte peut déposer des fichiers déjà chiffrés (`/plisur`, mode B).
    pub mode_plisur: bool,
    /// Taille maximale d'un dépôt, en octets.
    pub taille_max_depot: u64,
}
