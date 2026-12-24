//! Validation des chemins reçus des clients, avant toute interprétation.
//!
//! Règles (doc 06, EXG-06) : UTF-8 valide, longueur bornée, aucun octet nul ni caractère de contrôle, aucun caractère
//! invisible ou qui change le sens d'écriture, aucune barre oblique inverse, aucun composant `..`. Les composants vides
//! et `.` sont ignorés, comme le fait POSIX.

use crate::TAILLE_MAX_CHEMIN;
use std::fmt;

/// Longueur maximale d'un composant de chemin, en octets (`NAME_MAX` sous Linux).
pub const TAILLE_MAX_COMPOSANT: usize = 255;

/// Pourquoi un chemin est refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheminInvalide {
    /// Plus de `TAILLE_MAX_CHEMIN` octets.
    TropLong,
    /// Octets qui ne forment pas de l'UTF-8 valide.
    NonUtf8,
    /// Octet nul, caractère de contrôle, caractère trompeur (voir `caractere_trompeur`) ou barre oblique inverse.
    CaractereInterdit,
    /// Composant `..`.
    RemonteeInterdite,
    /// Composant de plus de `TAILLE_MAX_COMPOSANT` octets.
    ComposantTropLong,
    /// Composant vide, `.` ou `..` là où un vrai nom est exigé.
    NomInvalide,
}

impl fmt::Display for CheminInvalide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            CheminInvalide::TropLong => "chemin trop long",
            CheminInvalide::NonUtf8 => "chemin non UTF-8",
            CheminInvalide::CaractereInterdit => "caractère interdit dans le chemin",
            CheminInvalide::RemonteeInterdite => "composant .. interdit",
            CheminInvalide::ComposantTropLong => "nom trop long",
            CheminInvalide::NomInvalide => "nom invalide",
        };
        f.write_str(s)
    }
}

impl std::error::Error for CheminInvalide {}

/// Caractère invisible ou qui change le sens d'écriture (revue du 23/12) : un nom qui en contient s'afficherait
/// autrement qu'il n'est, « facture\u{202e}fdp.exe » se lisant « factureexe.pdf » dans l'explorateur. Marques et
/// séparateurs bidirectionnels, espaces et liants de largeur nulle, séparateurs de ligne et de paragraphe, marque
/// d'ordre des octets, annotations interlinéaires, étiquettes. Même liste que `plisur_client::nom`.
pub fn caractere_trompeur(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}'
    )
}

fn caractere_interdit(c: char) -> bool {
    c.is_control() || c == '\\' || caractere_trompeur(c)
}

/// Valide un nom de fichier isolé (un seul composant) : non vide, ni `.` ni `..`, sans `/`, borné.
pub fn valider_composant(nom: &str) -> Result<&str, CheminInvalide> {
    if nom.is_empty() || nom == "." || nom == ".." || nom.contains('/') {
        return Err(CheminInvalide::NomInvalide);
    }
    if nom.len() > TAILLE_MAX_COMPOSANT {
        return Err(CheminInvalide::ComposantTropLong);
    }
    if nom.chars().any(caractere_interdit) {
        return Err(CheminInvalide::CaractereInterdit);
    }
    Ok(nom)
}

/// Valide un chemin reçu et le découpe en composants. Les composants vides et `.` disparaissent ;
/// `..` est refusé (jamais interprété). Un chemin vide ou `/` donne une liste vide (la racine).
pub fn valider_chemin(octets: &[u8]) -> Result<Vec<&str>, CheminInvalide> {
    if octets.len() > TAILLE_MAX_CHEMIN {
        return Err(CheminInvalide::TropLong);
    }
    let texte = std::str::from_utf8(octets).map_err(|_| CheminInvalide::NonUtf8)?;
    if texte.chars().any(caractere_interdit) {
        return Err(CheminInvalide::CaractereInterdit);
    }
    let mut composants = Vec::new();
    for c in texte.split('/') {
        match c {
            "" | "." => {}
            ".." => return Err(CheminInvalide::RemonteeInterdite),
            nom => composants.push(valider_composant(nom)?),
        }
    }
    Ok(composants)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests_trompeurs {
    use super::*;

    #[test]
    fn noms_trompeurs_refuses() {
        for mauvais in [
            "facture\u{202e}fdp.exe",
            "a\u{200b}b.pdf",
            "\u{feff}bilan.pdf",
            "rapport\u{2066}.pdf",
            "a\u{2028}b",
            "x\u{e0041}.txt",
        ] {
            assert_eq!(valider_composant(mauvais), Err(CheminInvalide::CaractereInterdit), "{mauvais:?}");
            assert_eq!(
                valider_chemin(format!("/envoyer/cabinet/{mauvais}").as_bytes()),
                Err(CheminInvalide::CaractereInterdit)
            );
        }
        for bon in ["bilan 2026.pdf", "Écritures-Q4.xlsx", "фактура.pdf", "請求書.pdf", "café ☕.txt"] {
            assert_eq!(valider_composant(bon).unwrap(), bon);
        }
    }
}
