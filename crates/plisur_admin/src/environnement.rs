//! Environnement du serveur et jeux de versions essayées (doc 19 § 7).
//!
//! `plisur-admin environnement` dit sur quoi tourne ce serveur : distribution, noyau, OpenSSH, glibc, Landlock. Le
//! banc l'écrit pour chaque système où Plisur est essayé de bout en bout, et `cargo xtask versions` en tire
//! `docs/versions_essayees.md`, livré dans le programme. `verifier` compare le serveur à ce tableau : ce qui n'a
//! jamais été essayé est signalé en avertissement, avec l'écart exact. Jamais de refus pour autant : un environnement
//! non essayé n'est pas un environnement dangereux, et les contrôles de sécurité restent en place.

use std::process::Command;

use crate::verifier::{self, Niveau};

/// Le tableau des versions essayées, produit par le banc (`cargo xtask versions`).
pub const TABLEAU: &str = include_str!("../../../docs/versions_essayees.md");

/// Ce que l'on mesure d'un serveur.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Environnement {
    /// `ID VERSION_ID` d'`/etc/os-release` (« debian 13 »).
    pub distribution: String,
    /// Version du noyau (« 6.12.48+deb13-amd64 »).
    pub noyau: String,
    /// Version d'OpenSSH (« 10.0p2 »).
    pub openssh: String,
    /// Version de la glibc (« 2.41 »).
    pub glibc: String,
    /// Landlock d'après l'essai d'enfermement : `complet`, `partiel` ou `absent`.
    pub landlock: String,
}

impl Environnement {
    /// Une ligne `clé=valeur` par mesure (le banc les reprend telles quelles).
    pub fn texte(&self) -> String {
        format!(
            "distribution={}\nnoyau={}\nopenssh={}\nglibc={}\nlandlock={}\n",
            self.distribution, self.noyau, self.openssh, self.glibc, self.landlock
        )
    }
}

/// `ID VERSION_ID` d'un `/etc/os-release`, sans guillemets (« debian 13 », « fedora 43 »).
pub fn distribution(os_release: &str) -> String {
    let champ = |cle: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(cle)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_owned())
            .unwrap_or_default()
    };
    format!("{} {}", champ("ID"), champ("VERSION_ID")).trim().to_owned()
}

/// Version d'OpenSSH dans la sortie de `sshd -V` (« OpenSSH_10.0p2 Debian-7, OpenSSL 3.5.4 … » → « 10.0p2 »).
pub fn openssh(sortie: &str) -> String {
    sortie
        .split_whitespace()
        .find_map(|m| m.strip_prefix("OpenSSH_"))
        .map(|v| v.trim_end_matches(',').to_owned())
        .unwrap_or_default()
}

/// Version de la glibc dans la sortie de `getconf GNU_LIBC_VERSION` (« glibc 2.41 » → « 2.41 »).
pub fn glibc(sortie: &str) -> String {
    let mut mots = sortie.split_whitespace();
    match (mots.next(), mots.next()) {
        (Some("glibc"), Some(v)) => v.to_owned(),
        _ => String::new(),
    }
}

/// (majeure, mineure) au début d'une version : « 6.12.48+deb13-amd64 » → (6, 12) ; « 10.0p2 » → (10, 0).
pub fn majeure_mineure(version: &str) -> Option<(u32, u32)> {
    let mut parties = version.split('.');
    let majeure = parties.next()?.parse().ok()?;
    let mineure: String = parties.next()?.chars().take_while(char::is_ascii_digit).collect();
    Some((majeure, mineure.parse().ok()?))
}

fn ou_absent(v: String) -> String {
    if v.is_empty() { "absent".to_owned() } else { v }
}

/// Mesure l'environnement de ce serveur (lance `sshd -V`, `getconf` et l'essai d'enfermement).
pub fn mesurer() -> Environnement {
    let lire = |f: &str| std::fs::read_to_string(f).unwrap_or_default();
    let sortie = |programme: &str, args: &[&str]| {
        Command::new(programme)
            .args(args)
            .output()
            .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
            .unwrap_or_default()
    };
    let landlock = match verifier::essayer_enfermement().niveau {
        Niveau::Ok => "complet",
        Niveau::Avertissement => "partiel",
        _ => "absent",
    };
    Environnement {
        distribution: ou_absent(distribution(&lire("/etc/os-release"))),
        noyau: ou_absent(lire("/proc/sys/kernel/osrelease").trim().to_owned()),
        openssh: ou_absent(openssh(&sortie("sshd", &["-V"]))),
        glibc: ou_absent(glibc(&sortie("getconf", &["GNU_LIBC_VERSION"]))),
        landlock: landlock.to_owned(),
    }
}

/// Un essai du tableau : où, sur quoi, quand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Essai {
    /// Ce qui a été essayé (`banc`, `paquet`, `conteneur`, `machine`).
    pub contexte: String,
    /// L'environnement de l'essai.
    pub environnement: Environnement,
    /// Date de l'essai (AAAA-MM-JJ).
    pub date: String,
}

/// Les lignes du tableau : `| contexte | distribution | noyau | OpenSSH | glibc | Landlock | essayé le |`.
pub fn essais(tableau: &str) -> Vec<Essai> {
    tableau
        .lines()
        .filter_map(|l| {
            let cellules: Vec<&str> =
                l.trim().strip_prefix('|')?.strip_suffix('|')?.split('|').map(str::trim).collect();
            let [contexte, distribution, noyau, openssh, glibc, landlock, date] = cellules.as_slice() else {
                return None;
            };
            if *contexte == "Contexte" || contexte.starts_with("---") {
                return None;
            }
            Some(Essai {
                contexte: (*contexte).to_owned(),
                environnement: Environnement {
                    distribution: (*distribution).to_owned(),
                    noyau: (*noyau).to_owned(),
                    openssh: (*openssh).to_owned(),
                    glibc: (*glibc).to_owned(),
                    landlock: (*landlock).to_owned(),
                },
                date: (*date).to_owned(),
            })
        })
        .collect()
}

fn liste(valeurs: impl Iterator<Item = String>) -> String {
    let mut v: Vec<String> = valeurs.collect();
    v.sort();
    v.dedup();
    v.join(", ")
}

fn texte_mm((majeure, mineure): (u32, u32)) -> String {
    format!("{majeure}.{mineure}")
}

/// Ce que cet environnement a de jamais essayé ; vide si tout l'a été. Le noyau est noté mais pas comparé : son
/// interface ne change pas d'une version à l'autre, ce qui compte pour Plisur est le niveau de Landlock, comparé, lui ;
/// et les essais en conteneur tournent sur le noyau de la machine qui les lance, quelle qu'elle soit.
pub fn ecarts(env: &Environnement, essais: &[Essai]) -> Vec<String> {
    let envs: Vec<&Environnement> = essais.iter().map(|e| &e.environnement).collect();
    let mut ecarts = Vec::new();
    if envs.is_empty() {
        return ecarts;
    }
    if !envs.iter().any(|e| e.distribution == env.distribution) {
        ecarts.push(format!(
            "distribution « {} » jamais essayée (essayées : {})",
            env.distribution,
            liste(envs.iter().map(|e| e.distribution.clone()))
        ));
    }
    for (nom, de) in [
        ("OpenSSH", (|e: &Environnement| e.openssh.clone()) as fn(&Environnement) -> String),
        ("glibc", |e: &Environnement| e.glibc.clone()),
    ] {
        let ici = majeure_mineure(&de(env));
        if ici.is_none() || !envs.iter().any(|e| majeure_mineure(&de(e)) == ici) {
            ecarts.push(format!(
                "{nom} {} jamais essayé (essayés : {})",
                de(env),
                liste(envs.iter().filter_map(|e| majeure_mineure(&de(e))).map(texte_mm))
            ));
        }
    }
    if !envs.iter().any(|e| e.landlock == env.landlock) {
        ecarts.push(format!(
            "Landlock {} jamais essayé (essayé : {})",
            env.landlock,
            liste(envs.iter().map(|e| e.landlock.clone()))
        ));
    }
    ecarts
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const ESSAI: &str = "# Versions essayées\n\ntexte\n\n| Contexte | Distribution | Noyau | OpenSSH | glibc | Landlock | Essayé le |\n|---|---|---|---|---|---|---|\n| paquet | debian 13 | 6.6.87.2-microsoft-standard-WSL2 | 10.0p2 | 2.41 | complet | 2026-12-22 |\n| machine | debian 13 | 6.12.48+deb13-amd64 | 10.0p2 | 2.41 | complet | 2026-12-22 |\n| paquet | fedora 43 | 6.6.87.2-microsoft-standard-WSL2 | 10.2p1 | 2.42 | complet | 2026-12-22 |\n";

    fn debian() -> Environnement {
        Environnement {
            distribution: "debian 13".into(),
            noyau: "6.12.57+deb13-amd64".into(),
            openssh: "10.0p2".into(),
            glibc: "2.41".into(),
            landlock: "complet".into(),
        }
    }

    #[test]
    fn mesures_lues() {
        assert_eq!(
            distribution("PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\nVERSION_ID=\"13\"\n"),
            "debian 13"
        );
        assert_eq!(distribution("ID_LIKE=rhel\nID=\"almalinux\"\nVERSION_ID=\"10.1\"\n"), "almalinux 10.1");
        assert_eq!(openssh("OpenSSH_10.0p2 Debian-7, OpenSSL 3.5.4 30 Sep 2025\n"), "10.0p2");
        assert_eq!(openssh("unknown option -- V\nOpenSSH_9.9p1, OpenSSL 3.2.2"), "9.9p1");
        assert_eq!(glibc("glibc 2.41\n"), "2.41");
        assert_eq!(glibc("getconf: Unrecognized variable"), "");
        assert_eq!(majeure_mineure("6.12.48+deb13-amd64"), Some((6, 12)));
        assert_eq!(majeure_mineure("10.0p2"), Some((10, 0)));
        assert_eq!(majeure_mineure("absent"), None);
    }

    #[test]
    fn tableau_lu() {
        let e = essais(ESSAI);
        assert_eq!(e.len(), 3);
        assert_eq!((e[2].contexte.as_str(), e[2].environnement.openssh.as_str()), ("paquet", "10.2p1"));
        assert!(essais("# rien\n").is_empty());
        let texte = debian().texte();
        assert!(texte.starts_with("distribution=debian 13\nnoyau=6.12.57"), "{texte}");
    }

    #[test]
    fn environnement_essaye_sans_ecart() {
        assert_eq!(ecarts(&debian(), &essais(ESSAI)), Vec::<String>::new());
        // Le noyau n'est pas comparé, ni plus récent ni plus ancien : le niveau de Landlock l'est.
        for noyau in ["6.18.1", "6.1.0-28-amd64"] {
            assert!(ecarts(&Environnement { noyau: noyau.into(), ..debian() }, &essais(ESSAI)).is_empty());
        }
        // Sans tableau, rien à comparer.
        assert!(ecarts(&Environnement::default(), &[]).is_empty());
    }

    #[test]
    fn ecarts_dits_exactement() {
        let ancien = Environnement {
            distribution: "debian 12".into(),
            noyau: "6.1.0-28-amd64".into(),
            openssh: "9.2p1".into(),
            glibc: "2.36".into(),
            landlock: "partiel".into(),
        };
        let e = ecarts(&ancien, &essais(ESSAI));
        assert_eq!(e.len(), 4, "{e:?}");
        assert_eq!(e[0], "distribution « debian 12 » jamais essayée (essayées : debian 13, fedora 43)");
        assert_eq!(e[1], "OpenSSH 9.2p1 jamais essayé (essayés : 10.0, 10.2)");
        assert_eq!(e[2], "glibc 2.36 jamais essayé (essayés : 2.41, 2.42)");
        assert_eq!(e[3], "Landlock partiel jamais essayé (essayé : complet)");
        // Même OpenSSH à un correctif près : essayé.
        let correctif = Environnement { openssh: "10.0p5".into(), ..debian() };
        assert!(ecarts(&correctif, &essais(ESSAI)).is_empty());
    }
}
