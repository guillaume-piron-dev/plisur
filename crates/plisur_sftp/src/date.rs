//! Date au format de `ls -l`, sans dépendance : jours depuis 1970 → date civile (algorithme de Howard Hinnant,
//! « chrono-compatible low-level date algorithms »), en arithmétique vérifiée.

const MOIS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `"Dec 21  2026"` pour une date en secondes depuis 1970 (UTC). Les noms de mois restent en anglais : certains
/// clients analysent cette ligne comme une sortie de `ls`.
pub(crate) fn date_ls(secondes: u32) -> String {
    civile(secondes)
        .and_then(|(annee, mois, jour)| {
            let nom = MOIS.get(usize::try_from(mois.checked_sub(1)?).ok()?)?;
            Some(format!("{nom} {jour:>2}  {annee}"))
        })
        .unwrap_or_else(|| "Jan  1  1970".to_owned())
}

/// (année, mois 1–12, jour 1–31).
fn civile(secondes: u32) -> Option<(u64, u64, u64)> {
    let z = u64::from(secondes).checked_div(86_400)?.checked_add(719_468)?;
    let ere = z.checked_div(146_097)?;
    let jour_ere = z.checked_sub(ere.checked_mul(146_097)?)?;
    let annee_ere = jour_ere
        .checked_sub(jour_ere.checked_div(1_460)?)?
        .checked_add(jour_ere.checked_div(36_524)?)?
        .checked_sub(jour_ere.checked_div(146_096)?)?
        .checked_div(365)?;
    let debut_annee =
        annee_ere.checked_mul(365)?.checked_add(annee_ere.checked_div(4)?)?.checked_sub(annee_ere.checked_div(100)?)?;
    let jour_annee = jour_ere.checked_sub(debut_annee)?;
    let mois_mars = jour_annee.checked_mul(5)?.checked_add(2)?.checked_div(153)?;
    let jour = jour_annee.checked_sub(mois_mars.checked_mul(153)?.checked_add(2)?.checked_div(5)?)?.checked_add(1)?;
    let mois = if mois_mars < 10 { mois_mars.checked_add(3)? } else { mois_mars.checked_sub(9)? };
    let mut annee = annee_ere.checked_add(ere.checked_mul(400)?)?;
    if mois <= 2 {
        annee = annee.checked_add(1)?;
    }
    Some((annee, mois, jour))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_connues() {
        assert_eq!(civile(0), Some((1970, 1, 1)));
        assert_eq!(civile(951_782_400), Some((2000, 2, 29)));
        assert_eq!(civile(1_798_156_800), Some((2026, 12, 25)));
        assert_eq!(civile(u32::MAX), Some((2106, 2, 7)));
        assert_eq!(date_ls(1_798_156_800), "Dec 25  2026");
        assert_eq!(date_ls(0), "Jan  1  1970");
    }
}
