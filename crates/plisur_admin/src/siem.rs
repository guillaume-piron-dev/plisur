//! Sorties pour les outils de supervision (tickets #39 et #40) : le bulletin de `verifier` en JSON, le journal des
//! remises en lignes JSON pour un SIEM, et les mêmes bulletins vers le syslog local (`/dev/log`), où l'agent déjà
//! installé (Wazuh, Splunk, Elastic…) les lit.
//!
//! Rien de secret n'en sort : ni nom de fichier d'origine (le journal n'en contient pas), ni contenu, ni empreinte du
//! contenu, ni clé. Seulement l'heure, le numéro et l'empreinte du maillon, l'identifiant du dépôt, les comptes, la
//! taille et la marque de la dérogation D9.

use std::fmt::Write as _;

use crate::verifier::{Constat, Niveau};

/// Format du bulletin JSON (à changer si un champ change de sens).
pub const FORMAT_BULLETIN: &str = "plisur-verifier v1";
/// Format des lignes JSON du journal.
pub const FORMAT_JOURNAL: &str = "plisur-journal v1";

/// Une chaîne JSON (RFC 8259) : guillemets, barre oblique inverse et caractères de contrôle échappés.
pub fn chaine(s: &str) -> String {
    let mut j = String::with_capacity(s.len().saturating_add(2));
    j.push('"');
    for c in s.chars() {
        match c {
            '"' => j.push_str("\\\""),
            '\\' => j.push_str("\\\\"),
            '\n' => j.push_str("\\n"),
            '\r' => j.push_str("\\r"),
            '\t' => j.push_str("\\t"),
            c if u32::from(c) < 0x20 || c == '\u{7f}' || c == '\u{2028}' || c == '\u{2029}' => {
                let _ = write!(j, "\\u{:04x}", u32::from(c));
            }
            c => j.push(c),
        }
    }
    j.push('"');
    j
}

/// Le nom d'un niveau, tel que le lisent les superviseurs.
pub fn niveau(n: Niveau) -> &'static str {
    match n {
        Niveau::Info => "info",
        Niveau::Ok => "ok",
        Niveau::Avertissement => "avertissement",
        Niveau::Critique => "critique",
    }
}

/// Le bulletin de `verifier` en un document JSON : un objet par contrôle, le bilan, et ce que la fermeture a fait.
pub fn bulletin(constats: &[Constat], fermeture: &[String], heure: u64) -> String {
    let objets: Vec<String> = constats
        .iter()
        .map(|c| {
            format!(
                "{{\"niveau\":{},\"controle\":{},\"message\":{}}}",
                chaine(niveau(c.niveau)),
                chaine(c.controle),
                chaine(&c.detail)
            )
        })
        .collect();
    let compte = |n: Niveau| constats.iter().filter(|c| c.niveau == n).count();
    let fermeture: Vec<String> = fermeture.iter().map(|l| chaine(l)).collect();
    format!(
        "{{\"format\":{},\"heure\":{heure},\"constats\":[{}],\"bilan\":{{\"critiques\":{},\"avertissements\":{}}},\
         \"fermeture\":[{}]}}\n",
        chaine(FORMAT_BULLETIN),
        objets.join(","),
        compte(Niveau::Critique),
        compte(Niveau::Avertissement),
        fermeture.join(",")
    )
}

/// Une remise du journal en une ligne JSON, sans empreinte du contenu.
pub fn ligne_journal(m: &plisur_facteur::journal::Maillon) -> String {
    format!(
        "{{\"format\":{},\"numero\":{},\"heure\":{},\"evenement\":\"remise\",\"depot\":{},\"deposant\":{},\
         \"destinataire\":{},\"taille\":{},\"classique\":{},\"maillon\":{}}}\n",
        chaine(FORMAT_JOURNAL),
        m.numero,
        m.horodatage,
        chaine(&m.remise.id),
        chaine(&m.remise.deposant),
        chaine(&m.remise.destinataire),
        m.remise.taille,
        m.remise.classique,
        chaine(&m.empreinte)
    )
}

/// Gravité syslog (RFC 5424) d'un niveau : critique 2, avertissement 4, le reste 6 (information).
pub fn gravite_syslog(n: Niveau) -> u8 {
    match n {
        Niveau::Critique => 2,
        Niveau::Avertissement => 4,
        Niveau::Ok | Niveau::Info => 6,
    }
}

/// Un message pour le syslog local (facilité `daemon`, 3) : `<priorité>plisur-admin: <niveau> <contrôle> <message>`,
/// sans fin de ligne ni caractère de contrôle.
pub fn message_syslog(c: &Constat) -> String {
    let priorite = 3u16.saturating_mul(8).saturating_add(u16::from(gravite_syslog(c.niveau)));
    let propre: String = c.detail.chars().map(|x| if x.is_control() { ' ' } else { x }).collect();
    format!("<{priorite}>plisur-admin: {} {} {propre}", niveau(c.niveau), c.controle)
}

/// Envoie les constats au syslog local (`/dev/log`) ; rend le nombre envoyé, ou pourquoi rien n'est parti.
#[cfg(target_os = "linux")]
pub fn envoyer_syslog(constats: &[Constat]) -> Result<usize, String> {
    let s = std::os::unix::net::UnixDatagram::unbound().map_err(|e| format!("syslog : {e}"))?;
    s.connect("/dev/log").map_err(|e| format!("syslog local (/dev/log) injoignable : {e}"))?;
    let mut n = 0usize;
    for c in constats {
        s.send(message_syslog(c).as_bytes()).map_err(|e| format!("syslog : {e}"))?;
        n = n.saturating_add(1);
    }
    Ok(n)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn constat(niveau: Niveau, controle: &'static str, detail: &str) -> Constat {
        Constat { niveau, controle, detail: detail.into() }
    }

    #[test]
    fn bulletin_json_lisible_et_bien_echappe() {
        let c = vec![
            constat(Niveau::Ok, "sshd", "mlkem768x25519-sha256 seul"),
            constat(Niveau::Avertissement, "horloge", "écart \"mesuré\" de 3 s\nà corriger\t\\ \u{1}"),
            constat(Niveau::Critique, "droits", "/srv/plisur en 0777"),
        ];
        let j = bulletin(&c, &["groupe plisur fermé".into()], 1_798_000_000);
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["format"], FORMAT_BULLETIN);
        assert_eq!(v["constats"].as_array().unwrap().len(), 3);
        assert_eq!(v["constats"][1]["message"], "écart \"mesuré\" de 3 s\nà corriger\t\\ \u{1}");
        assert_eq!(v["constats"][2]["niveau"], "critique");
        assert_eq!(v["bilan"]["critiques"], 1);
        assert_eq!(v["bilan"]["avertissements"], 1);
        assert_eq!(v["fermeture"][0], "groupe plisur fermé");
        assert!(j.ends_with("}\n") && j.lines().count() == 1, "un seul document, une ligne");
    }

    #[test]
    fn journal_pour_le_siem_sans_empreinte_du_contenu() {
        let r = plisur_facteur::journal::Remise {
            id: "a1b2".repeat(8),
            deposant: "dupont".into(),
            destinataire: "cabinet".into(),
            taille: 1234,
            sha256: "c".repeat(64),
            sha256_manifeste: "d".repeat(64),
            classique: true,
        };
        let d = tempfile::tempdir().unwrap();
        let mut j = plisur_facteur::journal::Journal::ouvrir(&d.path().join("journal")).unwrap();
        let m = j.ajouter(r, 1_798_000_000).unwrap();
        let l = ligne_journal(&m);
        let v: serde_json::Value = serde_json::from_str(&l).unwrap();
        assert_eq!((v["numero"].as_u64(), v["taille"].as_u64()), (Some(1), Some(1234)));
        assert_eq!((v["deposant"].as_str(), v["classique"].as_bool()), (Some("dupont"), Some(true)));
        assert!(!l.contains(&"c".repeat(64)) && !l.contains(&"d".repeat(64)), "aucune empreinte du contenu : {l}");
    }

    #[test]
    fn syslog_priorite_et_une_seule_ligne() {
        let m = message_syslog(&constat(Niveau::Critique, "droits", "ligne 1\nligne 2"));
        assert!(m.starts_with("<26>plisur-admin: critique droits "), "{m}");
        assert!(!m.contains('\n'));
        assert!(message_syslog(&constat(Niveau::Ok, "sshd", "x")).starts_with("<30>"));
    }
}
