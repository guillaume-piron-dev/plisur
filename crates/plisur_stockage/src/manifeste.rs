//! Manifeste d'un dépôt, chiffré séparément du contenu (doc 05).

use std::fmt::Write as _;

/// Première ligne de tout manifeste.
pub const MANIFESTE_VERSION: &str = "plisur-manifeste v1";

/// Renseignements écrits dans le manifeste.
pub(crate) struct Contenu<'a> {
    pub mode: char,
    pub nom: &'a str,
    pub taille: u64,
    pub sha256: &'a str,
    pub deposant: &'a str,
    pub destinataire: &'a str,
    pub depose_le: u64,
    pub modifie_le: Option<u32>,
    /// Arrivé par le port de la dérogation D9 (échange de clés classique possible).
    pub classique: bool,
}

impl Contenu<'_> {
    /// Texte du manifeste, une information par ligne. Le nom a été validé (pas de caractère de contrôle, donc pas
    /// de saut de ligne) avant d'arriver ici.
    pub fn texte(&self) -> String {
        let mut t = String::new();
        let _ = writeln!(t, "{MANIFESTE_VERSION}");
        let _ = writeln!(t, "mode: {}", self.mode);
        let _ = writeln!(t, "nom: {}", self.nom);
        let _ = writeln!(t, "taille: {}", self.taille);
        let _ = writeln!(t, "sha256: {}", self.sha256);
        let _ = writeln!(t, "deposant: {}", self.deposant);
        let _ = writeln!(t, "destinataire: {}", self.destinataire);
        let _ = writeln!(t, "depose_le: {}", self.depose_le);
        if let Some(m) = self.modifie_le {
            let _ = writeln!(t, "modifie_le: {m}");
        }
        if self.classique {
            let _ = writeln!(t, "transport: classique");
        }
        t
    }
}
