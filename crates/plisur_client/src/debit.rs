//! Débit d'un envoi ou d'une réception, et l'avis « connexion lente » (#53).
//!
//! Le 23/12/2026, un téléphone en Wi-Fi a déposé 20 Mo en 0,9 s par câble, en 19 s près de la box (8,4 Mbit/s) et en
//! 2 min 33 s à travers trois murs (1,05 Mbit/s) (constat C19, doc 11). Sous [`SEUIL_OCTETS_PAR_S`] (2 Mbit/s), une
//! facture passe encore, mais un plan ou une archive de quelques centaines de mégaoctets prend des dizaines de minutes :
//! l'utilisateur doit le savoir tout de suite, et savoir quoi faire. L'avis ne bloque rien : un envoi coupé reprend là
//! où il s'est arrêté.
//!
//! Seul le temps passé à déposer ou à télécharger compte : le chiffrement sur le poste n'entre pas dans la mesure.

use std::time::Duration;

/// Sous ce débit (2 Mbit/s), la liaison est dite lente.
pub const SEUIL_OCTETS_PAR_S: u64 = 250_000;
/// Rien n'est jugé avant ce temps de mesure : les premiers paquets ne disent rien du débit.
pub const MESURE_MIN: Duration = Duration::from_secs(2);

/// Ce qui passe sur la liaison : un envoi ou une réception (le conseil n'est pas tout à fait le même).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sens {
    /// Un envoi, par morceaux reprenables.
    Envoi,
    /// Une réception depuis le serveur.
    Reception,
}

/// Octets passés et temps qu'ils ont pris, cumulés au fil des morceaux.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Debit {
    octets: u64,
    duree: Duration,
}

impl Debit {
    /// Ajoute `octets` passés en `duree`.
    pub fn ajouter(&mut self, octets: u64, duree: Duration) {
        self.octets = self.octets.saturating_add(octets);
        self.duree = self.duree.saturating_add(duree);
    }

    /// Octets passés depuis le début de la mesure.
    pub fn octets(&self) -> u64 {
        self.octets
    }

    /// Débit moyen, en octets par seconde ; `None` tant que rien n'a été mesuré.
    pub fn octets_par_s(&self) -> Option<u64> {
        let ms = u64::try_from(self.duree.as_millis()).unwrap_or(u64::MAX);
        self.octets.saturating_mul(1000).checked_div(ms)
    }

    /// La liaison est lente : assez mesuré, et sous le seuil.
    pub fn lent(&self) -> bool {
        self.duree >= MESURE_MIN && self.octets_par_s().is_some_and(|d| d < SEUIL_OCTETS_PAR_S)
    }

    /// L'avis à montrer quand la liaison est lente, avec le débit mesuré et le temps qu'il reste pour `reste` octets ;
    /// `None` si la liaison suffit (ou si rien n'est encore mesuré).
    pub fn avis(&self, reste: u64, sens: Sens) -> Option<String> {
        if !self.lent() {
            return None;
        }
        let d = self.octets_par_s()?;
        let encore = if reste > 0 {
            format!(" ; encore {} environ", duree_en_clair(reste.checked_div(d.max(1)).unwrap_or(u64::MAX)))
        } else {
            String::new()
        };
        let apres = match sens {
            Sens::Envoi => "Une coupure n'est pas grave : l'envoi reprend là où il s'est arrêté.",
            Sens::Reception => "Une coupure n'est pas grave : les fichiers déjà reçus sont gardés.",
        };
        Some(format!(
            "Connexion lente : {} mesurés{encore}. Si vous le pouvez, branchez un câble réseau ou rapprochez-vous de la \
             box Wi-Fi. {apres}",
            debit_en_clair(d)
        ))
    }
}

/// Un débit pour un humain : « 131 Ko/s (1,0 Mbit/s) », « 1,1 Mo/s (8,4 Mbit/s) ».
pub fn debit_en_clair(octets_par_s: u64) -> String {
    let dixiemes_de_mbit = octets_par_s.saturating_mul(8).checked_div(100_000).unwrap_or(0);
    let mbit =
        format!("{},{}", dixiemes_de_mbit.checked_div(10).unwrap_or(0), dixiemes_de_mbit.checked_rem(10).unwrap_or(0));
    if octets_par_s >= 1_000_000 {
        let dixiemes_de_mo = octets_par_s.checked_div(100_000).unwrap_or(0);
        format!(
            "{},{} Mo/s ({mbit} Mbit/s)",
            dixiemes_de_mo.checked_div(10).unwrap_or(0),
            dixiemes_de_mo.checked_rem(10).unwrap_or(0)
        )
    } else {
        format!("{} Ko/s ({mbit} Mbit/s)", octets_par_s.checked_div(1000).unwrap_or(0))
    }
}

/// Une durée pour un humain, arrondie : « moins d'une minute », « 3 min », « 1 h 20 min ».
pub fn duree_en_clair(secondes: u64) -> String {
    if secondes < 60 {
        return "moins d'une minute".to_owned();
    }
    let minutes = secondes.saturating_add(30).checked_div(60).unwrap_or(0);
    if minutes < 60 {
        return format!("{minutes} min");
    }
    let h = minutes.checked_div(60).unwrap_or(0);
    match minutes.checked_rem(60).unwrap_or(0) {
        0 => format!("{h} h"),
        m => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn mesures_du_23_12() {
        // À travers trois murs : 20 Mo en 153 s.
        let mut lent = Debit::default();
        lent.ajouter(20_000_000, Duration::from_secs(153));
        assert_eq!(lent.octets_par_s(), Some(130_718));
        let a = lent.avis(200_000_000, Sens::Envoi).unwrap();
        assert!(a.starts_with("Connexion lente : 130 Ko/s (1,0 Mbit/s) mesurés ; encore 26 min environ."), "{a}");
        assert!(a.contains("branchez un câble réseau"), "{a}");
        // Près de la box : 20 Mo en 19 s, rien à dire.
        let mut box_wifi = Debit::default();
        box_wifi.ajouter(20_000_000, Duration::from_secs(19));
        assert!(!box_wifi.lent());
        assert_eq!(box_wifi.avis(200_000_000, Sens::Envoi), None);
        assert_eq!(debit_en_clair(box_wifi.octets_par_s().unwrap()), "1,0 Mo/s (8,4 Mbit/s)");
    }

    #[test]
    fn rien_n_est_juge_trop_tot() {
        let mut d = Debit::default();
        assert_eq!(d.octets_par_s(), None);
        assert!(!d.lent());
        d.ajouter(10_000, Duration::from_millis(900));
        assert!(!d.lent(), "moins de deux secondes de mesure");
        d.ajouter(10_000, Duration::from_millis(1200));
        assert!(d.lent());
        assert!(d.avis(0, Sens::Reception).unwrap().ends_with("les fichiers déjà reçus sont gardés."));
    }

    #[test]
    fn durees_en_clair() {
        assert_eq!(duree_en_clair(59), "moins d'une minute");
        assert_eq!(duree_en_clair(150), "3 min");
        assert_eq!(duree_en_clair(3600), "1 h");
        assert_eq!(duree_en_clair(4800), "1 h 20 min");
        assert_eq!(duree_en_clair(u64::MAX), format!("{} h", u64::MAX / 3600), "pas de dépassement");
    }
}
