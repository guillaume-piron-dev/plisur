//! `plisur diagnostic` : l'état du client sur ce poste, à lire soi-même ou à donner au support. Rien de secret n'y
//! figure : ni clé, ni contenu, ni nom de fichier reçu ; seulement ce qui est présent, lisible et protégé. Le réseau
//! n'est essayé qu'à la demande (`--reseau`) : une connexion au serveur choisi, rien d'autre.

use std::path::Path;

use crate::Erreur;

/// Gravité d'une ligne du diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Niveau {
    /// Tout va bien.
    Ok,
    /// À savoir ou à faire, sans empêcher l'usage.
    Avert,
    /// Empêche l'usage : à corriger.
    Echec,
    /// Simple information.
    Info,
}

impl Niveau {
    fn texte(self) -> &'static str {
        match self {
            Niveau::Ok => "OK",
            Niveau::Avert => "AVERT",
            Niveau::Echec => "ÉCHEC",
            Niveau::Info => "INFO",
        }
    }
}

/// Une ligne du diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    /// Gravité.
    pub niveau: Niveau,
    /// Sujet (identité, serveur…).
    pub sujet: &'static str,
    /// Ce qui est constaté, et quoi faire.
    pub texte: String,
}

fn ligne(niveau: Niveau, sujet: &'static str, texte: impl Into<String>) -> Ligne {
    Ligne { niveau, sujet, texte: texte.into() }
}

fn protege(f: &Path) -> bool {
    std::fs::read(f).map(|o| o.starts_with(crate::dossier::ENTETE_DPAPI.as_bytes())).unwrap_or(false)
}

/// Fait le diagnostic du dossier du client ; avec `reseau`, essaie aussi une connexion au serveur choisi.
pub fn diagnostiquer(dossier: &Path, reseau: bool) -> Vec<Ligne> {
    let mut l = vec![ligne(
        Niveau::Info,
        "version",
        format!(
            "plisur {} ({} {}), dossier {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            dossier.display()
        ),
    )];
    let fichier = crate::identite::fichier(dossier);
    if std::fs::symlink_metadata(&fichier).is_err() {
        l.push(ligne(Niveau::Echec, "identité", "aucune identité sur ce poste : créez-la (plisur identite creer)"));
        return l;
    }
    let identite = match crate::identite::Identite::lire(dossier) {
        Ok(i) => i,
        Err(e) => {
            l.push(ligne(Niveau::Echec, "identité", format!("illisible : {e}")));
            return l;
        }
    };
    let protection = if protege(&fichier) {
        "protégée par Windows (DPAPI, cette session seulement)"
    } else if cfg!(windows) {
        "pas encore protégée par Windows : elle le sera à la prochaine lecture"
    } else {
        "fichier réservé à l'utilisateur (0600)"
    };
    l.push(ligne(Niveau::Ok, "identité", format!("« {} », lisible, {protection}", identite.nom())));
    let mut kit_verifie = None;
    match identite.carte() {
        Ok(c) => {
            kit_verifie = crate::kit::copie_verifiee_le(dossier, &crate::envoi::hex(&c.empreinte()));
            l.push(ligne(Niveau::Ok, "carte", format!("empreinte {}", c.chiffres())));
        }
        Err(e) => l.push(ligne(Niveau::Echec, "carte", e.to_string())),
    }
    if std::fs::symlink_metadata(dossier.join(crate::kit::FICHIER)).is_ok() {
        l.push(ligne(
            Niveau::Avert,
            "kit",
            "le kit de récupération est encore sur ce poste : mettez-en une copie à part (plisur kit enregistrer), \
             vérifiez-la, puis plisur kit effacer",
        ));
    }
    l.push(match kit_verifie {
        Some(le) => ligne(Niveau::Ok, "kit", format!("copie vérifiée le {}", crate::date::iso_utc(le))),
        None => ligne(
            Niveau::Avert,
            "kit",
            "aucune copie du kit vérifiée depuis ce poste (plisur kit verifier <fichier>). Sans kit, perdre ce poste, \
             c'est perdre vos fichiers ; un kit perdu ne se refait pas : il faut une identité neuve",
        ),
    });
    if std::fs::symlink_metadata(dossier.join(crate::ssh::FICHIER_CLE_SSH)).is_ok() {
        match crate::ssh::cle_ssh(dossier, identite.nom()) {
            Ok(_) => l.push(ligne(Niveau::Ok, "clé SSH", "présente et lisible")),
            Err(e) => l.push(ligne(Niveau::Echec, "clé SSH", e.to_string())),
        }
    } else {
        l.push(ligne(Niveau::Info, "clé SSH", "pas encore créée (plisur identite cle-ssh, pour l'administrateur)"));
    }
    let serveur = crate::ssh::Serveur::lire(dossier);
    match &serveur {
        Ok(s) => l.push(ligne(
            Niveau::Ok,
            "serveur",
            format!("{}:{}, compte {}, clé d'hôte épinglée {}", s.hote, s.port, s.compte, s.empreinte),
        )),
        Err(_) => l.push(ligne(Niveau::Avert, "serveur", "aucun serveur choisi (plisur serveur choisir)")),
    }
    match crate::accuses::cles(dossier) {
        Ok(c) if !c.is_empty() => l.push(ligne(Niveau::Ok, "accusés", format!("{} clé(s) du facteur", c.len()))),
        _ => l.push(ligne(
            Niveau::Avert,
            "accusés",
            "clé du facteur absente : vos accusés ne peuvent pas être vérifiés (plisur serveur cle-accuses)",
        )),
    }
    match crate::carnet::Carnet::ouvrir(dossier).and_then(|c| c.lister()) {
        Ok(contacts) => {
            let verifies = contacts.iter().filter(|c| matches!(c.etat, crate::carnet::Etat::Verifie { .. })).count();
            let reste = contacts.len().saturating_sub(verifies);
            l.push(ligne(Niveau::Info, "contacts", format!("{verifies} vérifié(s), {reste} à vérifier")));
        }
        Err(e) => l.push(ligne(Niveau::Echec, "contacts", e.to_string())),
    }
    match crate::envoi::Envoi::en_cours(dossier) {
        (e, 0) if e.is_empty() => l.push(ligne(Niveau::Info, "envois", "aucun envoi en cours")),
        (e, 0) => l.push(ligne(Niveau::Avert, "envois", format!("{} envoi(s) coupé(s), à reprendre", e.len()))),
        (e, n) => l.push(ligne(
            Niveau::Avert,
            "envois",
            format!("{} envoi(s) coupé(s), à reprendre ; {n} état(s) illisible(s) dans envois/, sauté(s)", e.len()),
        )),
    }
    match crate::historique::lire(dossier) {
        Ok(h) if h.illisibles > 0 => l.push(ligne(
            Niveau::Avert,
            "reçus",
            format!("{} dans l'historique, {} ligne(s) illisible(s) sautée(s)", h.recus.len(), h.illisibles),
        )),
        Ok(h) => l.push(ligne(Niveau::Info, "reçus", format!("{} dans l'historique", h.recus.len()))),
        Err(e) => l.push(ligne(Niveau::Echec, "reçus", e.to_string())),
    }
    // La place prise sur le poste, et celle des copies chiffrées gardées pour ne rien retélécharger.
    let copies = dossier.join(crate::ssh::DOSSIER_BOITE).join(crate::ssh::DOSSIER_OUVERTS);
    l.push(ligne(
        Niveau::Info,
        "place",
        format!(
            "{} dans le dossier du client, dont {} de copies des fichiers reçus (vidées une fois effacées du serveur)",
            en_clair(place(dossier, 0)),
            en_clair(place(&copies, 0))
        ),
    ));
    if reseau {
        l.push(match serveur {
            Err(_) => ligne(Niveau::Echec, "réseau", "rien à essayer : aucun serveur choisi"),
            Ok(s) => {
                let debut = std::time::Instant::now();
                match crate::ssh::cle_ssh(dossier, identite.nom())
                    .and_then(|cle| crate::ssh::Connexion::connecter(&s, &cle))
                {
                    Ok(c) => {
                        c.fermer();
                        reseau_mesure(debut.elapsed())
                    }
                    Err(e) => ligne(Niveau::Echec, "réseau", e.to_string()),
                }
            }
        });
    }
    l
}

/// Au-delà, l'établissement de la connexion (une dizaine d'allers-retours) dit une liaison lente : sur le Wi-Fi
/// faible du 23/12 (334 ms par aller-retour), il faut près de trois secondes ; sur un réseau ordinaire, moins d'une.
pub const CONNEXION_LENTE: std::time::Duration = std::time::Duration::from_secs(3);

/// La ligne « réseau » d'une connexion établie en `duree`.
pub fn reseau_mesure(duree: std::time::Duration) -> Ligne {
    let ms = u64::try_from(duree.as_millis()).unwrap_or(u64::MAX);
    let s = format!(
        "{},{} s",
        ms.checked_div(1000).unwrap_or(0),
        ms.checked_rem(1000).unwrap_or(0).checked_div(100).unwrap_or(0)
    );
    if duree >= CONNEXION_LENTE {
        ligne(
            Niveau::Avert,
            "réseau",
            format!(
                "connexion établie, mais lente ({s}) : clé d'hôte reconnue, échange post-quantique ; les envois seront \
                 longs. Si vous le pouvez, branchez un câble réseau ou rapprochez-vous de la box Wi-Fi"
            ),
        )
    } else {
        ligne(Niveau::Ok, "réseau", format!("connexion établie en {s} : clé d'hôte reconnue, échange post-quantique"))
    }
}

/// Le diagnostic en texte, une ligne par point ; le second élément dit s'il y a un échec.
pub fn texte(lignes: &[Ligne]) -> (String, bool) {
    let t = lignes.iter().map(|l| format!("{:<6} {:<9} {}\n", l.niveau.texte(), l.sujet, l.texte)).collect();
    (t, lignes.iter().any(|l| l.niveau == Niveau::Echec))
}

/// Erreur rendue par la ligne de commande quand le diagnostic trouve un échec.
pub fn erreur_si_echec(echec: bool) -> Result<(), Erreur> {
    if echec { Err(Erreur::new("diagnostic : au moins un point en échec, voir ci-dessus")) } else { Ok(()) }
}

/// Octets d'un dossier et de ses sous-dossiers (sans suivre les liens, six niveaux au plus).
fn place(d: &Path, niveau: u8) -> u64 {
    let Ok(entrees) = std::fs::read_dir(d) else { return 0 };
    entrees
        .flatten()
        .filter_map(|e| e.metadata().ok().map(|m| (e.path(), m)))
        .map(|(p, m)| {
            if m.is_dir() && niveau < 6 {
                place(&p, niveau.saturating_add(1))
            } else if m.is_file() {
                m.len()
            } else {
                0
            }
        })
        .fold(0u64, u64::saturating_add)
}

/// Une taille lisible : octets, Kio, Mio ou Gio.
fn en_clair(n: u64) -> String {
    match n {
        0..1024 => format!("{n} octets"),
        1024..1_048_576 => format!("{} Kio", n / 1024),
        1_048_576..1_073_741_824 => format!("{} Mio", n / 1_048_576),
        _ => format!("{} Gio", n / 1_073_741_824),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn connexion_lente_dite_avec_le_conseil() {
        let vite = reseau_mesure(std::time::Duration::from_millis(420));
        assert_eq!(vite.niveau, Niveau::Ok);
        assert!(vite.texte.starts_with("connexion établie en 0,4 s"), "{}", vite.texte);
        let lente = reseau_mesure(std::time::Duration::from_millis(3700));
        assert_eq!(lente.niveau, Niveau::Avert);
        assert!(
            lente.texte.contains("lente (3,7 s)") && lente.texte.contains("branchez un câble réseau"),
            "{}",
            lente.texte
        );
    }

    #[test]
    fn sans_identite_puis_avec_rien_de_secret() {
        let d = tempfile::tempdir().unwrap();
        let (t, echec) = texte(&diagnostiquer(d.path(), false));
        assert!(echec && t.contains("aucune identité"), "{t}");
        crate::identite::Identite::creer(d.path(), "Zoé").unwrap();
        let lignes = diagnostiquer(d.path(), true);
        let (t, echec) = texte(&lignes);
        assert!(echec, "réseau demandé sans serveur : échec dit");
        assert!(
            t.contains("« Zoé », lisible")
                && t.contains("kit de récupération est encore")
                && t.contains("aucune copie du kit vérifiée")
                && t.contains("aucun serveur"),
            "{t}"
        );
        assert!(!t.contains("AGE-SECRET") && !t.contains("ed25519:"), "rien de secret : {t}");
        assert!(t.contains("dans le dossier du client, dont 0 octets de copies"), "{t}");
        let copie = d.path().join("copie.txt");
        std::fs::copy(d.path().join(crate::kit::FICHIER), &copie).unwrap();
        crate::kit::verifier_copie(d.path(), &copie, 1_798_000_000).unwrap();
        let (t, echec) = texte(&diagnostiquer(d.path(), false));
        assert!(!echec, "sans réseau demandé, aucun échec");
        assert!(t.contains("copie vérifiée le 2026-12-23T04:26:40Z") && !t.contains("aucune copie du kit"), "{t}");
    }
}
