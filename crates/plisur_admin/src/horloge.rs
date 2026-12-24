//! L'heure du serveur (doc 19 § 3, ticket #35). Les accusés, le journal et les dépôts portent l'heure de ce serveur.
//! Une horloge fausse ne ferme jamais le service : ici, l'heure ne fait pas la sécurité (l'ordre des remises est garanti
//! par la chaîne du journal, pas par l'heure). Mais `verifier` le dit, avec l'écart mesuré et ce qu'il faut faire.

use crate::verifier::Niveau;

/// 1er décembre 2026, 0 h UTC : une heure correcte ne peut pas être antérieure à la sortie de ce programme. À avancer à
/// chaque version.
pub const PLANCHER: u64 = 1_796_083_200;

/// Recul toléré entre la dernière remise et maintenant (rattrapage progressif d'une horloge un peu en avance).
const MARGE_RECUL: u64 = 120;

/// Écart toléré avec l'heure de référence, en secondes, quand chrony le mesure.
const ECART_TOLERE: f64 = 1.0;

/// Ce que le système dit de la synchronisation de son horloge.
#[derive(Debug, Clone, PartialEq)]
pub enum Synchro {
    /// Synchronisée, avec l'écart mesuré par chrony s'il est connu (positif : en avance).
    Oui {
        /// `chrony` ou `timedatectl`.
        source: &'static str,
        /// Écart avec l'heure de référence, en secondes.
        ecart: Option<f64>,
    },
    /// Le système dit ne pas être synchronisé.
    Non {
        /// `chrony` ou `timedatectl`.
        source: &'static str,
    },
    /// Rien ici pour le savoir : ni systemd ni chrony (un conteneur, le plus souvent).
    Inconnue,
}

/// Lit la sortie de `chronyc -n tracking`. `None` si elle n'a pas la forme attendue.
pub fn lire_chrony(sortie: &str) -> Option<Synchro> {
    let champ = |nom: &str| {
        sortie.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == nom).map(|(_, v)| v.trim()))
    };
    let statut = champ("Leap status")?;
    if statut.eq_ignore_ascii_case("Not synchronised") {
        return Some(Synchro::Non { source: "chrony" });
    }
    let ecart = champ("System time").and_then(|v| {
        let mut mots = v.split_ascii_whitespace();
        let valeur: f64 = mots.next()?.parse().ok()?;
        let sens = mots.nth(1)?;
        Some(if sens == "slow" { -valeur } else { valeur })
    });
    Some(Synchro::Oui { source: "chrony", ecart })
}

/// Juge l'heure : `maintenant`, le dernier maillon du journal (numéro, heure), les reculs vus dans le journal (numéro du
/// maillon, recul en secondes) et la synchronisation. Jamais critique.
pub fn evaluer(
    maintenant: u64,
    dernier: Option<(u64, u64)>,
    reculs: &[(u64, u64)],
    synchro: &Synchro,
) -> Vec<(Niveau, String)> {
    let mut c = Vec::new();
    let mut plausible = true;
    if maintenant < PLANCHER {
        plausible = false;
        c.push((
            Niveau::Avertissement,
            format!(
                "heure du serveur : {}, antérieure à la sortie de ce programme ({}) : elle est fausse, et les accusés et \
                 le journal porteront cette date ; régler l'heure (timedatectl set-ntp true, ou chrony)",
                date_utc(maintenant),
                date_utc(PLANCHER)
            ),
        ));
    }
    if let Some((numero, heure)) = dernier
        && heure > maintenant.saturating_add(MARGE_RECUL)
    {
        plausible = false;
        c.push((
            Niveau::Avertissement,
            format!(
                "l'heure a reculé de {} depuis la dernière remise (maillon {numero}, {}) : l'une des deux heures est \
                 fausse ; vérifier la synchronisation",
                duree(heure.saturating_sub(maintenant)),
                date_utc(heure)
            ),
        ));
    }
    if let Some(&(numero, plus_grand)) = reculs.iter().max_by_key(|(_, r)| *r) {
        c.push((
            Niveau::Avertissement,
            format!(
                "le journal montre {} recul(s) de l'heure entre deux remises (le plus grand : {} au maillon {numero}) ; \
                 la chaîne reste intacte, mais ces heures-là sont douteuses",
                reculs.len(),
                duree(plus_grand)
            ),
        ));
    }
    if plausible {
        c.push((Niveau::Ok, format!("heure plausible : {}", date_utc(maintenant))));
    }
    c.push(match synchro {
        Synchro::Oui { source, ecart: Some(e) } if e.abs() > ECART_TOLERE => (
            Niveau::Avertissement,
            format!("heure synchronisée ({source}) mais en écart de {e:+.1} s avec l'heure de référence"),
        ),
        Synchro::Oui { source, ecart: Some(e) } => {
            (Niveau::Ok, format!("heure synchronisée ({source}, écart {e:+.3} s)"))
        }
        Synchro::Oui { source, ecart: None } => (Niveau::Ok, format!("heure synchronisée ({source})")),
        Synchro::Non { source } => (
            Niveau::Avertissement,
            format!(
                "heure non synchronisée ({source}) : les accusés et le journal portent l'heure de ce serveur ; activer \
                 la synchronisation (timedatectl set-ntp true, ou chrony)"
            ),
        ),
        Synchro::Inconnue => (
            Niveau::Info,
            "synchronisation de l'heure non vérifiable ici (ni systemd ni chrony) ; dans un conteneur, l'heure est \
             celle de l'hôte, à synchroniser sur l'hôte"
                .to_owned(),
        ),
    });
    c
}

/// `"2026-12-22 09:15 UTC"`.
pub fn date_utc(secondes: u64) -> String {
    civile(secondes)
        .map(|(a, m, j, h, min)| format!("{a:04}-{m:02}-{j:02} {h:02}:{min:02} UTC"))
        .unwrap_or_else(|| format!("{secondes} s depuis 1970"))
}

/// Durée lisible : jours, heures et minutes, ou secondes.
fn duree(s: u64) -> String {
    let (j, h, min) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    match (j, h, min) {
        (0, 0, 0) => format!("{s} s"),
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m:02} min"),
        (j, h, _) => format!("{j} j {h} h"),
    }
}

/// (année, mois, jour, heure, minute) en UTC (algorithme de Howard Hinnant, arithmétique vérifiée).
fn civile(secondes: u64) -> Option<(u64, u64, u64, u64, u64)> {
    let dans_jour = secondes.checked_rem(86_400)?;
    let z = secondes.checked_div(86_400)?.checked_add(719_468)?;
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
    Some((annee, mois, jour, dans_jour.checked_div(3_600)?, dans_jour.checked_rem(3_600)?.checked_div(60)?))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    const NOEL: u64 = 1_798_156_800; // 25/12/2026, 0 h UTC
    const AN: u64 = 365 * 86_400;

    fn niveaux(c: &[(Niveau, String)]) -> Vec<Niveau> {
        c.iter().map(|(n, _)| *n).collect()
    }

    #[test]
    fn dates_et_durees() {
        assert_eq!(date_utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(date_utc(PLANCHER), "2026-12-01 00:00 UTC");
        assert_eq!(date_utc(NOEL + 9 * 3_600 + 15 * 60), "2026-12-25 09:15 UTC");
        assert_eq!(duree(42), "42 s");
        assert_eq!(duree(3 * 3_600 + 5 * 60), "3 h 05 min");
        assert_eq!(duree(AN), "365 j 0 h");
    }

    #[test]
    fn heure_juste_et_synchronisee() {
        let c = evaluer(NOEL, Some((3, NOEL - 60)), &[], &Synchro::Oui { source: "chrony", ecart: Some(0.002) });
        assert_eq!(niveaux(&c), [Niveau::Ok, Niveau::Ok]);
    }

    #[test]
    fn heure_d_avant_la_sortie_du_programme() {
        let c = evaluer(NOEL - AN, None, &[], &Synchro::Inconnue);
        assert_eq!(niveaux(&c), [Niveau::Avertissement, Niveau::Info]);
        assert!(c[0].1.contains("2025-12-25") && c[0].1.contains("antérieure"));
    }

    #[test]
    fn heure_qui_a_recule_depuis_la_derniere_remise() {
        // Remise faite sous une horloge en avance d'un an, puis horloge corrigée.
        let c = evaluer(NOEL, Some((7, NOEL + AN)), &[], &Synchro::Oui { source: "timedatectl", ecart: None });
        assert_eq!(niveaux(&c), [Niveau::Avertissement, Niveau::Ok]);
        assert!(c[0].1.contains("365 j") && c[0].1.contains("maillon 7"));
        // Un petit recul (rattrapage NTP) n'est pas signalé.
        let c = evaluer(NOEL, Some((7, NOEL + 30)), &[], &Synchro::Inconnue);
        assert_eq!(niveaux(&c), [Niveau::Ok, Niveau::Info]);
    }

    #[test]
    fn reculs_dans_le_journal_et_synchro_absente() {
        let c = evaluer(NOEL, Some((9, NOEL - 10)), &[(5, 600), (8, AN)], &Synchro::Non { source: "timedatectl" });
        assert_eq!(niveaux(&c), [Niveau::Avertissement, Niveau::Ok, Niveau::Avertissement]);
        assert!(c[0].1.contains("2 recul(s)") && c[0].1.contains("maillon 8"));
    }

    #[test]
    fn jamais_critique() {
        for maintenant in [0, PLANCHER - 1, NOEL, u64::MAX] {
            for synchro in [Synchro::Inconnue, Synchro::Non { source: "chrony" }] {
                let c = evaluer(maintenant, Some((1, u64::MAX)), &[(1, u64::MAX)], &synchro);
                assert!(c.iter().all(|(n, _)| *n != Niveau::Critique), "{c:?}");
            }
        }
    }

    #[test]
    fn sortie_de_chrony() {
        let ok = "Reference ID    : A9FEA97B (169.254.169.123)\nStratum         : 4\n\
                  System time     : 0.000012345 seconds slow of NTP time\nLeap status     : Normal\n";
        assert_eq!(lire_chrony(ok), Some(Synchro::Oui { source: "chrony", ecart: Some(-0.000_012_345) }));
        let avance = "System time     : 2.5 seconds fast of NTP time\nLeap status     : Normal\n";
        assert_eq!(lire_chrony(avance), Some(Synchro::Oui { source: "chrony", ecart: Some(2.5) }));
        let non = "Reference ID    : 00000000 ()\nSystem time     : 0.000000000 seconds fast of NTP time\n\
                   Leap status     : Not synchronised\n";
        assert_eq!(lire_chrony(non), Some(Synchro::Non { source: "chrony" }));
        assert_eq!(lire_chrony("506 Cannot talk to daemon"), None);
    }
}
