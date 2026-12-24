//! Noms de fichiers reçus d'ailleurs : un nom d'origine ne devient un fichier que s'il est un simple nom, le même
//! sous Windows, Linux et macOS. Pas de chemin, pas de caractère de contrôle, aucun caractère invisible ou qui change
//! le sens d'écriture ([`caractere_trompeur`]), aucun des caractères réservés de Windows, aucun nom de périphérique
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

/// Autre caractère qui ne se voit pas (trait d'union conditionnel, remplissages hangûl, sélecteurs mongols, braille
/// vide…) : le serveur l'admet dans un nom, mais deux noms qui se lisent pareil ne sont pas les mêmes. Les sélecteurs
/// U+FE00 à U+FE0F n'y sont pas : les émojis s'en servent.
pub fn caractere_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{2800}' | '\u{3164}' | '\u{ffa0}' | '\u{e0100}'..='\u{e01ef}'
    )
}

/// Ce qui ne doit jamais s'afficher tel quel : contrôle, sens d'écriture, invisible.
pub(crate) fn a_remplacer(c: char) -> bool {
    c.is_control() || caractere_trompeur(c) || caractere_invisible(c)
}

/// Vrai si `texte` mêle des lettres latines à des lettres cyrilliques, grecques ou arméniennes : « Bоb », avec un « о »
/// cyrillique, se lit « Bob » sans être le même nom.
pub fn ecritures_melees(texte: &str) -> bool {
    let latine = |c: char| c.is_ascii_alphabetic() || matches!(c, '\u{c0}'..='\u{24f}');
    let voisine = |c: char| matches!(c, '\u{370}'..='\u{58f}' | '\u{1c80}'..='\u{1c8f}' | '\u{1f00}'..='\u{1fff}');
    texte.chars().any(latine) && texte.chars().any(voisine)
}

/// Ajouté au nom d'un fichier que l'Explorateur ou le bureau interprète sans qu'on l'ouvre, ou dont il cache le type.
pub const SUFFIXE_A_VERIFIER: &str = ".a_verifier";

/// Le nom sous lequel écrire un fichier reçu quand le sien, admis par le serveur, tromperait : un caractère invisible
/// ou une suite d'espaces (qui pousse la vraie extension hors de la vue) devient « _ » ; un type que Windows ou un
/// bureau Linux interprète dès qu'il est dans un dossier (`desktop.ini`, `.library-ms`, `.scf`…) ou dont l'extension
/// reste cachée (`.lnk`, `.url`) reçoit [`SUFFIXE_A_VERIFIER`]. `None` si le nom convient tel quel.
pub fn nom_d_arrivee(nom: &str) -> Option<String> {
    const INTERPRETES: [&str; 16] = [
        "lnk",
        "url",
        "pif",
        "scf",
        "website",
        "library-ms",
        "searchconnector-ms",
        "search-ms",
        "settingcontent-ms",
        "appref-ms",
        "theme",
        "themepack",
        "deskthemepack",
        "desktop",
        "directory",
        "webloc",
    ];
    let mut propre = String::with_capacity(nom.len());
    let mut espaces = String::new();
    for c in nom.chars().chain(std::iter::once('\0')) {
        if c.is_whitespace() {
            espaces.push(c);
            continue;
        }
        // Deux espaces de suite sont une faute de frappe ; au-delà, une manœuvre.
        propre.push_str(if espaces.chars().nth(2).is_some() { "_" } else { &espaces });
        espaces.clear();
        if c != '\0' {
            propre.push(if caractere_invisible(c) { '_' } else { c });
        }
    }
    let bas = propre.to_lowercase();
    let extension = bas.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    if INTERPRETES.contains(&extension) || matches!(bas.as_str(), "desktop.ini" | "autorun.inf" | "folder.htt") {
        propre.push_str(SUFFIXE_A_VERIFIER);
    }
    (propre != nom).then_some(propre)
}

/// Un texte venu d'ailleurs (expéditeur, serveur, nom de fichier), prêt à être montré dans un terminal, un journal, une
/// fenêtre ou à une IA : chaque caractère de contrôle (échappements de terminal, retour chariot), invisible ou qui
/// change le sens d'écriture devient « \u{fffd} », et le texte est coupé à 300 caractères. Il ne peut ainsi ni effacer
/// ni imiter une ligne du compte rendu.
pub fn affichable(texte: &str) -> String {
    let mut t: String = texte.chars().take(300).map(|c| if a_remplacer(c) { '\u{fffd}' } else { c }).collect();
    if texte.chars().nth(300).is_some() {
        t.push('…');
    }
    t
}

/// Longueur d'un nom de fichier, au plus, en octets (Linux ; Windows et macOS comptent autrement et en admettent
/// autant).
pub const NOM_MAX: usize = 255;

/// Le début de `texte`, `max` octets au plus, sans couper un caractère.
pub fn raccourci(texte: &str, max: usize) -> &str {
    let mut fin = max.min(texte.len());
    while !texte.is_char_boundary(fin) {
        fin = fin.saturating_sub(1);
    }
    texte.get(..fin).unwrap_or_default()
}

/// Vrai pour un simple nom de fichier, sûr sur les trois systèmes (255 octets au plus).
pub fn nom_de_fichier_valide(nom: &str) -> bool {
    if nom.is_empty() || nom.len() > NOM_MAX || nom == "." || nom == ".." {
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

    /// Relecture du 23/12, B1 : le serveur admet ces noms ; ils s'écrivent sous un autre, qui ne trompe pas.
    #[test]
    fn noms_trompeurs_neutralises_a_l_arrivee() {
        for (nom, attendu) in [
            ("fac\u{ad}ture.pdf", "fac_ture.pdf"),
            ("\u{3164}.pdf", "_.pdf"),
            ("facture.pdf            .exe", "facture.pdf_.exe"),
            ("facture.pdf\u{2003}\u{2003}\u{2003}.exe", "facture.pdf_.exe"),
            ("desktop.ini", "desktop.ini.a_verifier"),
            ("Desktop.INI", "Desktop.INI.a_verifier"),
            ("factures.library-ms", "factures.library-ms.a_verifier"),
            ("facture.pdf.LNK", "facture.pdf.LNK.a_verifier"),
            ("banque.url", "banque.url.a_verifier"),
        ] {
            assert!(nom_de_fichier_valide(nom), "{nom:?} : admis par le serveur");
            let r = nom_d_arrivee(nom).unwrap_or_default();
            assert_eq!(r, attendu);
            assert!(nom_de_fichier_valide(&r) && nom_d_arrivee(&r).is_none(), "{r}");
        }
        for bon in ["bilan 2026.pdf", "deux  espaces.pdf", "cœur ❤\u{fe0f}.pdf", "config.ini", "lnk", "한글.hwp"] {
            assert_eq!(nom_d_arrivee(bon), None, "{bon}");
        }
        assert_eq!(affichable("a\u{ad}b"), "a\u{fffd}b");
    }

    #[test]
    fn raccourci_sans_couper_un_caractere() {
        assert_eq!(raccourci("bilan", 10), "bilan");
        assert_eq!(raccourci("bilan", 3), "bil");
        assert_eq!(raccourci("éé", 3), "é");
        assert_eq!(raccourci("é", 1), "");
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
