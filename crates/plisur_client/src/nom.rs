//! Noms de fichiers reçus d'ailleurs : un nom d'origine ne devient un fichier que s'il est un simple nom, le même
//! sous Windows, Linux et macOS. Pas de chemin, pas de caractère de contrôle, aucun caractère invisible ou qui change le
//! sens d'écriture ([`caractere_trompeur`]), aucun des caractères réservés de Windows, aucun nom de périphérique
//! (`CON`, `NUL`, `COM1`…), ni espace ni point à la fin.

/// Caractère invisible ou qui change le sens d'écriture (revue du 23/12) : un nom qui en contient s'afficherait
/// autrement qu'il n'est, « facture\u{202e}fdp.exe » se lisant « factureexe.pdf ». Même liste que
/// `plisur_protocole::chemin` (le serveur les refuse aussi au dépôt).
pub fn caractere_trompeur(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}'
    )
}

/// Un texte venu d'ailleurs (expéditeur, serveur, nom de fichier), prêt à être montré dans un terminal, un journal, une
/// fenêtre ou à une IA : chaque caractère de contrôle (échappements de terminal, retour chariot) ou qui change le sens
/// d'écriture devient « \u{fffd} », et le texte est coupé à 300 caractères. Il ne peut ainsi ni effacer ni imiter une
/// ligne du compte rendu.
pub fn affichable(texte: &str) -> String {
    let mut t: String =
        texte.chars().take(300).map(|c| if c.is_control() || caractere_trompeur(c) { '\u{fffd}' } else { c }).collect();
    if texte.chars().nth(300).is_some() {
        t.push('…');
    }
    t
}

/// Vrai pour un simple nom de fichier, sûr sur les trois systèmes (255 octets au plus).
pub fn nom_de_fichier_valide(nom: &str) -> bool {
    if nom.is_empty() || nom.len() > 255 || nom == "." || nom == ".." {
        return false;
    }
    if nom.chars().any(|c| {
        c.is_control() || caractere_trompeur(c) || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return false;
    }
    if nom.starts_with(' ') || nom.ends_with(' ') || nom.ends_with('.') {
        return false;
    }
    let base = nom.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    // Windows réserve aussi COM¹, COM², COM³, LPT¹, LPT², LPT³ (chiffres en exposant) et les consoles CONIN$, CONOUT$.
    let numero = |c: char| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³');
    let peripherique = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.chars().count() == 4
            && base.chars().last().is_some_and(numero));
    !peripherique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peripheriques_windows_en_exposant_et_consoles() {
        for mauvais in ["COM¹", "com².txt", "LPT³.pdf", "lpt¹", "CONIN$", "conout$.log", "COM0", "lpt0.txt"] {
            assert!(!nom_de_fichier_valide(mauvais), "{mauvais}");
        }
        for bon in ["COM¹0.txt", "CONIN.txt", "COM⁴.txt", "MCOM¹"] {
            assert!(nom_de_fichier_valide(bon), "{bon}");
        }
    }

    #[test]
    fn noms_surs_partout() {
        for bon in ["bilan 2026.pdf", "Écritures-Q4.xlsx", ".profile", "a", "CONTRAT.pdf", "com10.txt"] {
            assert!(nom_de_fichier_valide(bon), "{bon}");
        }
        for mauvais in [
            "",
            ".",
            "..",
            "../etc/passwd",
            "dossier/a.pdf",
            "a\\b",
            "c:x",
            "a\nb",
            "a\u{7}",
            "nul",
            "NUL.txt",
            "com1.pdf",
            "Lpt9",
            "con .txt",
            "fin.",
            "fin ",
            " debut",
            "a*b",
            "a?b",
            "a|b",
            "a\"b",
            "a<b",
            "a>b",
            "facture\u{202e}fdp.exe",
            "a\u{200d}b.pdf",
            "\u{feff}bilan.pdf",
        ] {
            assert!(!nom_de_fichier_valide(mauvais), "{mauvais:?}");
        }
        assert!(!nom_de_fichier_valide(&"é".repeat(128)), "256 octets");
    }
}
