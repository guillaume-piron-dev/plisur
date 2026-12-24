//! Alerte à l'administrateur (ticket #33). Quand `plisur-admin verifier --alerter` voit un écart critique, il le dit par
//! ce qui existe déjà sur le serveur, sans rien ouvrir sur le réseau : le journal système (syslog local, gravité
//! « crit ») et la messagerie locale (`/usr/sbin/sendmail`, un courriel à root), si elle est installée. Une même
//! situation (les mêmes contrôles en échec) n'est signalée qu'une fois par jour ; l'état est gardé dans [`ETAT`].
//! Le courriel ne contient que les constats du bulletin : ni secret, ni nom de fichier.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::verifier::Constat;

/// Dernière alerte : contrôles en échec et heure.
pub const ETAT: &str = "/var/lib/plisur/alerte";
/// Une même situation est rappelée au plus une fois par jour.
pub const RAPPEL: u64 = 24 * 3600;
/// Messagerie locale (Postfix, Exim, OpenSMTPD, msmtp… fournissent ce chemin).
pub const SENDMAIL: &str = "/usr/sbin/sendmail";
const ENTETE: &str = "plisur-alerte v1";

/// Ce qui identifie une situation : les contrôles en échec critique, triés, sans le détail (qui peut contenir une
/// heure et changerait à chaque passage).
pub fn situation(critiques: &[&Constat]) -> String {
    let mut v: Vec<&str> = critiques.iter().map(|c| c.controle).collect();
    v.sort_unstable();
    v.dedup();
    if v.is_empty() { "aucune".to_owned() } else { v.join(",") }
}

/// Faut-il alerter ? Oui si la situation est critique et nouvelle, ou si la même dure depuis [`RAPPEL`].
pub fn doit_alerter(etat: Option<&str>, situation: &str, maintenant: u64) -> bool {
    if situation == "aucune" {
        return false;
    }
    let precedente = etat.and_then(|t| {
        let mut l = t.strip_suffix('\n')?.split(' ');
        let (a, b, s, h) = (l.next()?, l.next()?, l.next()?, l.next()?);
        (format!("{a} {b}") == ENTETE && l.next().is_none()).then_some((s.to_owned(), h.parse::<u64>().ok()?))
    });
    match precedente {
        Some((s, h)) if s == situation => maintenant.saturating_sub(h) >= RAPPEL,
        _ => true,
    }
}

/// Texte de l'état après ce passage.
pub fn etat(situation: &str, maintenant: u64) -> String {
    format!("{ENTETE} {situation} {maintenant}\n")
}

/// Courriel à root : objet encodé (RFC 2047), corps en UTF-8, les constats critiques et ce que la fermeture a fait.
pub fn courriel(critiques: &[&Constat], fermeture: &[String], hote: &str) -> String {
    let objet = format!("Plisur : {} écart(s) critique(s) sur {hote}", critiques.len());
    let mut corps = format!(
        "plisur-admin verifier a vu sur {hote} :\n\n{}\n",
        critiques.iter().map(|c| format!("  {c}")).collect::<Vec<_>>().join("\n")
    );
    if fermeture.is_empty() {
        corps.push_str("\nLe service n'a pas été fermé (--sans-fermer).\n");
    } else {
        corps.push_str("\nLe service a été fermé aux comptes Plisur :\n");
        for l in fermeture {
            corps.push_str(&format!("  {l}\n"));
        }
        corps.push_str("\nCorriger la cause, puis : plisur-admin rouvrir\n");
    }
    let propre: String = corps.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    format!(
        "To: root\nSubject: =?utf-8?B?{}?=\nMIME-Version: 1.0\nContent-Type: text/plain; charset=utf-8\n\
         Content-Transfer-Encoding: 8bit\n\n{propre}",
        STANDARD.encode(objet.as_bytes())
    )
}

/// Nom de la machine, pour l'objet du courriel.
pub fn hote() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|h| h.trim().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')).take(64).collect())
        .filter(|h: &String| !h.is_empty())
        .unwrap_or_else(|| "ce serveur".to_owned())
}

fn envoyer_courriel(message: &str) -> Result<(), String> {
    if !Path::new(SENDMAIL).is_file() {
        return Err(format!("aucune messagerie locale ({SENDMAIL} absent)"));
    }
    let mut enfant = Command::new(SENDMAIL)
        .args(["-t", "-oi"])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{SENDMAIL} : {e}"))?;
    if let Some(mut entree) = enfant.stdin.take() {
        entree.write_all(message.as_bytes()).map_err(|e| format!("{SENDMAIL} : {e}"))?;
    }
    let sortie = enfant.wait_with_output().map_err(|e| format!("{SENDMAIL} : {e}"))?;
    if sortie.status.success() {
        Ok(())
    } else {
        Err(format!("{SENDMAIL} a échoué : {}", String::from_utf8_lossy(&sortie.stderr).trim()))
    }
}

#[cfg(unix)]
fn envoyer_syslog(texte: &str) -> Result<(), String> {
    let s = std::os::unix::net::UnixDatagram::unbound().map_err(|e| format!("syslog : {e}"))?;
    s.connect("/dev/log").map_err(|e| format!("syslog local (/dev/log) injoignable : {e}"))?;
    // daemon (3) × 8 + crit (2)
    s.send(format!("<26>plisur-admin: ALERTE {texte}").as_bytes()).map(|_| ()).map_err(|e| format!("syslog : {e}"))
}

#[cfg(not(unix))]
fn envoyer_syslog(_texte: &str) -> Result<(), String> {
    Err("syslog : pas sur ce système".to_owned())
}

/// Alerte si la situation le demande. Rend ce qui a été fait (`None` : rien à signaler, ou déjà signalé), ou une
/// erreur si aucun moyen n'a fonctionné. `etat` : fichier d'état ([`ETAT`] sur le serveur).
pub fn alerter(
    critiques: &[&Constat],
    fermeture: &[String],
    etat_fichier: &Path,
    maintenant: u64,
) -> Result<Option<String>, String> {
    let s = situation(critiques);
    let precedent = std::fs::read_to_string(etat_fichier).ok();
    let a_faire = doit_alerter(precedent.as_deref(), &s, maintenant);
    let ecrire = || {
        if let Some(d) = etat_fichier.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        std::fs::write(etat_fichier, etat(&s, maintenant)).map_err(|e| format!("{} : {e}", etat_fichier.display()))
    };
    if !a_faire {
        if s == "aucune" && precedent.as_deref().is_some_and(|p| !p.contains(" aucune ")) {
            ecrire()?;
        }
        return Ok(None);
    }
    let resume = format!("{} écart(s) critique(s) : {s}", critiques.len());
    let mut moyens = Vec::new();
    let mut echecs = Vec::new();
    match envoyer_syslog(&resume) {
        Ok(()) => moyens.push("journal système"),
        Err(e) => echecs.push(e),
    }
    match envoyer_courriel(&courriel(critiques, fermeture, &hote())) {
        Ok(()) => moyens.push("courriel à root"),
        Err(e) => echecs.push(e),
    }
    if moyens.is_empty() {
        return Err(format!("alerte impossible : {}", echecs.join(" ; ")));
    }
    ecrire()?;
    Ok(Some(format!("{resume} ; signalé par {}", moyens.join(" et "))))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::verifier::Niveau;

    fn c(controle: &'static str, detail: &str) -> Constat {
        Constat { niveau: Niveau::Critique, controle, detail: detail.to_owned() }
    }

    #[test]
    fn une_situation_signalee_une_fois_par_jour() {
        let (a, b) = (c("comptes", "dupont : mot de passe réactivé"), c("openssh", "passwordauthentication yes"));
        let s = situation(&[&b, &a, &a]);
        assert_eq!(s, "comptes,openssh");
        assert!(doit_alerter(None, &s, 1000));
        let e = etat(&s, 1000);
        assert!(!doit_alerter(Some(&e), &s, 1000 + RAPPEL - 1), "même situation : pas de nouvelle alerte");
        assert!(doit_alerter(Some(&e), &s, 1000 + RAPPEL), "rappel au bout d'un jour");
        assert!(doit_alerter(Some(&e), "comptes", 1001), "situation changée");
        assert!(!doit_alerter(Some(&e), "aucune", 1001));
        assert!(doit_alerter(Some("n'importe quoi\n"), &s, 1001), "état illisible : on alerte");
    }

    #[test]
    fn courriel_lisible_sans_caractere_de_controle() {
        let a = c("comptes", "dupont : mot de passe\u{1b}[31m réactivé");
        let m = courriel(&[&a], &["RefuseConnection dans le bloc Match".to_owned()], "serveur-1");
        assert!(m.starts_with("To: root\nSubject: =?utf-8?B?"));
        let objet = m.lines().nth(1).unwrap().trim_start_matches("Subject: =?utf-8?B?").trim_end_matches("?=");
        assert_eq!(
            String::from_utf8(STANDARD.decode(objet).unwrap()).unwrap(),
            "Plisur : 1 écart(s) critique(s) sur serveur-1"
        );
        assert!(m.contains("mot de passe[31m réactivé") && !m.contains('\u{1b}'));
        assert!(m.contains("plisur-admin rouvrir"));
    }

    #[test]
    fn rien_a_signaler_sans_ecart_critique() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("alerte");
        assert_eq!(alerter(&[], &[], &f, 5).unwrap(), None);
        assert!(!f.exists());
    }
}
