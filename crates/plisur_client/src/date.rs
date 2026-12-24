//! Dates du client, sans dépendance : le calendrier civil depuis les secondes de 1970 (algorithme de H. Hinnant), pour
//! les relevés (ISO 8601, UTC) et l'écran (qui y ajoute le décalage du poste).

/// (année, mois, jour, heure, minute, seconde) en UTC.
// Entiers non signés : chaque soustraction est positive par construction, et `jours` ne dépasse pas 2,2 × 10¹⁴, loin
// de tout débordement.
#[allow(clippy::arithmetic_side_effects)]
pub fn civile(secondes: u64) -> (u64, u64, u64, u64, u64, u64) {
    let jours = secondes / 86_400;
    let (h, m, s) = ((secondes % 86_400) / 3600, (secondes % 3600) / 60, secondes % 60);
    let z = jours + 719_468;
    let ere = z / 146_097;
    let jde = z % 146_097;
    let ade = (jde - jde / 1460 + jde / 36_524 - jde / 146_096) / 365;
    let jda = jde - (365 * ade + ade / 4 - ade / 100);
    let mp = (5 * jda + 2) / 153;
    let jour = jda - (153 * mp + 2) / 5 + 1;
    let mois = if mp < 10 { mp + 3 } else { mp - 9 };
    let annee = ade + ere * 400 + u64::from(mois <= 2);
    (annee, mois, jour, h, m, s)
}

/// ISO 8601 en UTC : « 2026-12-23T04:26:40Z ».
pub fn iso_utc(secondes: u64) -> String {
    let (a, mo, j, h, mi, s) = civile(secondes);
    format!("{a:04}-{mo:02}-{j:02}T{h:02}:{mi:02}:{s:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendrier_et_iso() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_798_000_000), "2026-12-23T04:26:40Z");
        assert_eq!(iso_utc(4_107_542_399), "2100-02-28T23:59:59Z");
        assert_eq!(civile(u64::MAX).3, 7, "sans débordement");
    }
}
