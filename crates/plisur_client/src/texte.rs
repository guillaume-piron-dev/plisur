//! Lecture stricte des petits formats texte du client : une première ligne d'en-tête, puis une ligne `clé: valeur`
//! par champ, dans l'ordre, et rien d'autre. Chaque format relu est réécrit et comparé à l'original par son module :
//! une seule écriture possible par contenu.

use crate::Erreur;

/// Les valeurs de `cles`, dans l'ordre, après l'en-tête `entete` ; `optionnelles` peuvent suivre, chacune au plus une
/// fois et dans l'ordre. Le texte finit par une fin de ligne.
pub(crate) fn champs<'a>(
    texte: &'a str,
    quoi: &str,
    entete: &str,
    cles: &[&str],
    optionnelles: &[&str],
) -> Result<(Vec<&'a str>, Vec<Option<&'a str>>), Erreur> {
    let corps =
        texte.strip_suffix('\n').ok_or_else(|| Erreur::new(format!("{quoi} : fin de ligne finale attendue")))?;
    let mut lignes = corps.split('\n');
    if lignes.next() != Some(entete) {
        return Err(Erreur::new(format!("{quoi} : « {entete} » attendu en première ligne")));
    }
    let mut valeurs = Vec::with_capacity(cles.len());
    for cle in cles {
        let ligne = lignes.next().ok_or_else(|| Erreur::new(format!("{quoi} : ligne « {cle} » manquante")))?;
        valeurs.push(valeur(ligne, cle).ok_or_else(|| Erreur::new(format!("{quoi} : ligne « {cle} » attendue")))?);
    }
    let mut options = vec![None; optionnelles.len()];
    let mut suivante = 0usize;
    for ligne in lignes {
        let trouvee = optionnelles
            .iter()
            .enumerate()
            .skip(suivante)
            .find_map(|(i, cle)| valeur(ligne, cle).map(|v| (i, v)))
            .ok_or_else(|| Erreur::new(format!("{quoi} : ligne inattendue")))?;
        if let Some(place) = options.get_mut(trouvee.0) {
            *place = Some(trouvee.1);
        }
        suivante = trouvee.0.saturating_add(1);
    }
    Ok((valeurs, options))
}

/// Un nombre écrit comme `format!("{}")` l'écrit : chiffres seulement, sans zéro en tête ni signe (`parse` accepte
/// « +5 » et « 007 », qui donneraient deux écritures pour un même contenu).
pub(crate) fn nombre(s: &str) -> Option<u64> {
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0')))
        .then(|| s.parse().ok())
        .flatten()
}

fn valeur<'a>(ligne: &'a str, cle: &str) -> Option<&'a str> {
    ligne.strip_prefix(cle)?.strip_prefix(": ")
}

/// Un nom affiché : non vide, sans espace autour, 64 caractères au plus, aucun caractère de contrôle.
pub(crate) fn nom_valide(nom: &str) -> bool {
    !nom.is_empty()
        && nom.trim() == nom
        && nom.chars().count() <= 64
        && !nom.chars().any(|c| c.is_control() || crate::nom::caractere_trompeur(c))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lecture_stricte() {
        let (v, o) = champs("en v1\na: 1\nb: 2\nc: 3\n", "essai", "en v1", &["a", "b"], &["c", "d"]).unwrap();
        assert_eq!((v, o), (vec!["1", "2"], vec![Some("3"), None]));
        for faux in [
            "en v1\na: 1\nb: 2",
            "en v2\na: 1\nb: 2\n",
            "en v1\nb: 2\na: 1\n",
            "en v1\na: 1\nb: 2\nx: 3\n",
            "en v1\na: 1\nb: 2\nd: 4\nc: 3\n",
            "en v1\na: 1\nb: 2\nc: 3\nc: 3\n",
            "en v1\na:1\nb: 2\n",
            "en v1\r\na: 1\r\nb: 2\r\n",
        ] {
            assert!(champs(faux, "essai", "en v1", &["a", "b"], &["c", "d"]).is_err(), "{faux:?}");
        }
    }

    #[test]
    fn noms() {
        assert!(nom_valide("Cabinet Martin & associés"));
        assert!(nom_valide("Zoé"));
        for faux in ["", " Zoé", "Zoé ", "a\nb", "a\tb", &"x".repeat(65)] {
            assert!(!nom_valide(faux), "{faux:?}");
        }
    }
}
