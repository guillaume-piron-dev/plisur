//! `plisur-admin diagnostic` : un rapport à coller dans une demande de support ou dans un assistant d'IA, sans rien
//! divulguer (doc 16 § 3).
//!
//! Il contient : versions (Plisur, OpenSSH, système), licence (AGPL),
//! bulletin de `verifier`, nombre de comptes, de relations et de dépôts en attente, tête du journal, et les
//! refus récents d'OpenSSH comptés par catégorie (sans adresse ni nom). Il ne contient jamais : une clé, un nom de
//! fichier, un contenu, une adresse IP, un nom de compte (remplacé par `compte-1`, `compte-2`… dans tout le texte).

use std::path::Path;
use std::process::Command;

use plisur_stockage::{Configuration, Profil};

use crate::compte::{self, Racines};
use crate::facteur;
use crate::verifier::{self, Constat};

/// Licence de Plisur : logiciel libre, sans version commerciale (décision du 22/12/2026).
pub const LICENCE: &str = "AGPL-3.0-or-later (logiciel libre)";

/// Ce que le rapport rassemble.
#[derive(Debug)]
pub struct Entrees {
    /// Version de Plisur.
    pub version: String,
    /// Système (nom de la distribution, noyau).
    pub systeme: String,
    /// Version d'OpenSSH.
    pub openssh: String,
    /// Licence de Plisur (AGPL).
    pub licence: String,
    /// Comptes et profils (leurs noms ne servent qu'à les masquer).
    pub comptes: Vec<(String, Profil)>,
    /// Nombre de relations « qui peut écrire à qui ».
    pub relations: usize,
    /// Dépôts terminés qui attendent le facteur.
    pub en_attente: usize,
    /// Journal : maillons et empreinte de tête.
    pub journal: (u64, String),
    /// Bulletin de `verifier`.
    pub constats: Vec<Constat>,
    /// Refus récents d'OpenSSH par catégorie, ou pourquoi ils manquent.
    pub refus: Result<Vec<(&'static str, usize)>, String>,
    /// Service fermé par `verifier`.
    pub ferme: bool,
}

fn est_car_de_nom(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
}

/// Remplace chaque nom de compte, pris comme mot entier, par `compte-N` (ordre alphabétique des noms). Remplacer un
/// mot de trop ne divulgue rien ; en oublier un, si : tout le texte du rapport passe par ici.
pub fn anonymiser(texte: &str, noms: &[String]) -> String {
    let mut tries: Vec<(usize, &String)> = noms.iter().enumerate().collect();
    tries.sort_by_key(|t| std::cmp::Reverse(t.1.len()));
    let mut s = texte.to_owned();
    for (i, nom) in tries {
        if nom.is_empty() {
            continue;
        }
        let remplacement = format!("compte-{}", i.saturating_add(1));
        let mut sortie = String::with_capacity(s.len());
        let mut reste = s.as_str();
        while let Some(pos) = reste.find(nom.as_str()) {
            let (avant, apres) = reste.split_at(pos);
            let fin = apres.get(nom.len()..).unwrap_or_default();
            let borne_g = !avant.chars().next_back().is_some_and(est_car_de_nom);
            let borne_d = !fin.chars().next().is_some_and(est_car_de_nom);
            sortie.push_str(avant);
            if borne_g && borne_d {
                sortie.push_str(&remplacement);
            } else {
                sortie.push_str(nom);
            }
            reste = fin;
        }
        sortie.push_str(reste);
        s = sortie;
    }
    s
}

/// Refus d'OpenSSH comptés par catégorie, d'après les lignes de son journal (aucune adresse n'est gardée).
pub fn compter_refus(journal: &str) -> Vec<(&'static str, usize)> {
    let categories: [(&'static str, &[&str]); 4] = [
        ("service fermé ou compte révoqué (RefuseConnection)", &["RefuseConnection"]),
        (
            "authentification refusée",
            &["Failed publickey", "Invalid user", "authenticating user", "invalid user", "Failed password"],
        ),
        ("trop d'essais", &["maximum authentication attempts", "Too many authentication failures"]),
        (
            "algorithme refusé (client sans échange post-quantique ?)",
            &["no matching key exchange method", "no matching cipher", "no matching host key"],
        ),
    ];
    categories
        .iter()
        .map(|(nom, motifs)| (*nom, journal.lines().filter(|l| motifs.iter().any(|m| l.contains(m))).count()))
        .collect()
}

/// Le rapport, anonymisé en entier.
pub fn rapport(e: &Entrees) -> String {
    use std::fmt::Write as _;
    let mut t = String::new();
    let _ = writeln!(t, "Diagnostic Plisur (sans clé, sans nom de fichier, sans nom de compte, sans adresse)");
    let _ = writeln!(t, "Plisur        {}", e.version);
    let _ = writeln!(t, "Système       {}", e.systeme);
    let _ = writeln!(t, "OpenSSH       {}", e.openssh);
    let _ = writeln!(t, "Licence       {}", e.licence);
    let recoivent = e.comptes.iter().filter(|(_, p)| p.reception).count();
    let plisur = e.comptes.iter().filter(|(_, p)| p.mode_plisur).count();
    let _ = writeln!(
        t,
        "Comptes       {} (dont {recoivent} qui reçoivent, {plisur} en mode plisur), {} relation(s)",
        e.comptes.len(),
        e.relations
    );
    let _ = writeln!(
        t,
        "Facteur       {} dépôt(s) en attente ; journal : {} maillon(s), tête {}",
        e.en_attente, e.journal.0, e.journal.1
    );
    let _ = writeln!(t, "Service       {}", if e.ferme { "FERMÉ par verifier (voir le bulletin)" } else { "ouvert" });
    let _ = writeln!(t, "Refus d'OpenSSH (24 h)");
    match &e.refus {
        Ok(v) => {
            for (categorie, n) in v {
                let _ = writeln!(t, "  {n:>5}  {categorie}");
            }
        }
        Err(raison) => {
            let _ = writeln!(t, "  indisponibles : {raison}");
        }
    }
    let _ = writeln!(t, "Bulletin de verifier");
    for c in &e.constats {
        let _ = writeln!(t, "  {c}");
    }
    let noms: Vec<String> = e.comptes.iter().map(|(n, _)| n.clone()).collect();
    anonymiser(&t, &noms)
}

fn premiere_ligne(programme: &str, args: &[&str]) -> String {
    Command::new(programme)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
        .ok()
        .map(|s| {
            let mut texte = String::from_utf8_lossy(&s.stdout).into_owned();
            texte.push_str(&String::from_utf8_lossy(&s.stderr));
            texte.lines().next().unwrap_or_default().trim().to_owned()
        })
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "inconnu".to_owned())
}

fn systeme() -> String {
    let nom = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_owned()))
        .unwrap_or_else(|| "inconnu".to_owned());
    let noyau = std::fs::read_to_string("/proc/sys/kernel/osrelease").map(|s| s.trim().to_owned()).unwrap_or_default();
    format!("{nom}, noyau {noyau}")
}

fn en_attente(comptes: &Path) -> usize {
    let mut n = 0usize;
    let Ok(espaces) = std::fs::read_dir(comptes) else { return 0 };
    for espace in espaces.flatten() {
        let Ok(boites) = std::fs::read_dir(espace.path().join("sortie")) else { continue };
        for boite in boites.flatten() {
            let Ok(fichiers) = std::fs::read_dir(boite.path()) else { continue };
            n = n.saturating_add(
                fichiers
                    .flatten()
                    .filter(|f| {
                        let nom = f.file_name();
                        let nom = nom.to_string_lossy();
                        nom.ends_with(".age") && !nom.ends_with(".manifeste.age")
                    })
                    .count(),
            );
        }
    }
    n
}

fn refus(journal_sshd: Option<&Path>) -> Result<Vec<(&'static str, usize)>, String> {
    let texte = match journal_sshd {
        Some(f) => std::fs::read_to_string(f).map_err(|e| format!("{} : {e}", f.display()))?,
        None => {
            let s = Command::new("journalctl")
                .args(["-u", "ssh.service", "-u", "sshd.service", "--since", "-24h", "-o", "cat", "--no-pager"])
                .env_clear()
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
                .output()
                .map_err(|_| "journal système indisponible (donner --journal-sshd <fichier>)".to_owned())?;
            if !s.status.success() {
                return Err("journal système illisible (donner --journal-sshd <fichier>)".to_owned());
            }
            String::from_utf8_lossy(&s.stdout).into_owned()
        }
    };
    Ok(compter_refus(&texte))
}

/// Rassemble les entrées sur le vrai système (en root).
pub fn rassembler(r: &Racines, journal_sshd: Option<&Path>) -> Entrees {
    let comptes = compte::lister(r).unwrap_or_default();
    let config = Configuration::new(&r.config);
    let relations = comptes.iter().map(|(n, _)| config.relations(n).map(|l| l.len()).unwrap_or(0)).sum();
    let j = facteur::verifier_journal_sous_verrou(r, std::time::Duration::from_secs(30))
        .unwrap_or_else(|e| facteur::BilanJournal { fautes: vec![e.to_string()], ..facteur::BilanJournal::default() });
    Entrees {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        systeme: systeme(),
        openssh: premiere_ligne("sshd", &["-V"]),
        licence: LICENCE.into(),
        relations,
        en_attente: en_attente(&r.comptes),
        journal: (j.maillons, j.tete),
        constats: verifier::controler(r),
        refus: refus(journal_sshd),
        ferme: r.config.join("fermeture.txt").exists(),
        comptes,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::verifier::Niveau;

    fn profil(reception: bool) -> Profil {
        Profil { reception, mode_plisur: false, taille_max_depot: 1, quota: 1 }
    }

    #[test]
    fn anonymisation_par_mots_entiers() {
        let noms = vec!["dupont".to_owned(), "dupont-2".to_owned(), "cabinet".to_owned()];
        let t = anonymiser("/srv/plisur/comptes/dupont 0710 ; dupont-2 ; dupontel ; cabinet : x ; (cabinet)", &noms);
        assert_eq!(t, "/srv/plisur/comptes/compte-1 0710 ; compte-2 ; dupontel ; compte-3 : x ; (compte-3)");
    }

    #[test]
    fn refus_comptes_sans_adresse() {
        let journal = "Failed publickey for dupont from 203.0.113.7 port 5000 ssh2\n\
                       Connection refused by RefuseConnection for dupont\n\
                       Unable to negotiate with 198.51.100.2: no matching key exchange method found\n";
        let v = compter_refus(journal);
        assert_eq!(v.iter().map(|(_, n)| *n).collect::<Vec<_>>(), vec![1, 1, 0, 1]);
    }

    #[test]
    fn aucun_secret_ni_nom_dans_le_rapport() {
        let secrets = [
            "dupont-tresorerie",
            "cabinet",
            "facture-2026-12.pdf",
            "ssh-ed25519",
            "age1pq",
            "AGE-SECRET-KEY",
            "203.0.113.7",
            "SIREN",
        ];
        let e = Entrees {
            version: "0.1.0".into(),
            systeme: "Debian GNU/Linux 13 (trixie), noyau 6.12".into(),
            openssh: "OpenSSH_10.0p2".into(),
            licence: LICENCE.into(),
            comptes: vec![("dupont-tresorerie".into(), profil(false)), ("cabinet".into(), profil(true))],
            relations: 1,
            en_attente: 2,
            journal: (3, "ab".repeat(32)),
            constats: vec![
                Constat {
                    niveau: Niveau::Critique,
                    controle: "droits",
                    detail: "/srv/plisur/comptes/dupont-tresorerie ouvert à tous (0711)".into(),
                },
                Constat {
                    niveau: Niveau::Ok,
                    controle: "journal",
                    detail: "accusé cabinet/accuses/0123.accuse concordant".into(),
                },
                Constat {
                    niveau: Niveau::Critique,
                    controle: "comptes",
                    detail: "cabinet : mot de passe réactivé".into(),
                },
            ],
            refus: Ok(compter_refus("Failed publickey for cabinet from 203.0.113.7 port 5000 ssh2\n")),
            ferme: false,
        };
        let t = rapport(&e);
        for s in secrets {
            assert!(!t.contains(s), "« {s} » dans le rapport :\n{t}");
        }
        assert!(t.contains("compte-1") && t.contains("compte-2"), "{t}");
        assert!(t.contains("1  authentification refusée"), "{t}");
    }
}
