//! Certificats SSH de courte durée (EXG-24, doc 10 § 2), en option.
//!
//! Une autorité du cabinet, dont la clé privée reste hors ligne (un poste débranché, une clé matérielle), signe pour
//! quelques heures la clé SSH d'un compte : `ssh-keygen -s ac -I <qui> -n <compte> -V +8h cle.pub`. Le serveur ne
//! connaît que la partie publique de l'autorité (`TrustedUserCAKeys`, pour les comptes Plisur seulement) : un
//! certificat expiré, émis pour un autre compte ou signé par une autre autorité est refusé par OpenSSH. Une clé volée
//! se révoque (`RevokedKeys`) : elle est refusée dès la connexion suivante, certificat ou pas, sans recharger OpenSSH.
//! Le fichier des révocations existe toujours quand l'option est active : OpenSSH refuse toute clé s'il est illisible.

use std::path::{Path, PathBuf};

use crate::Erreur;
use crate::compte::{Racines, cle_ssh};

/// Dossier de l'autorité, sous la configuration (`/etc/plisur/autorite`).
pub const DOSSIER: &str = "autorite";
/// Partie publique de l'autorité, telle qu'OpenSSH la lit (chemin écrit dans `sshd_config`).
pub const CLE_AC: &str = "/etc/plisur/autorite/ac.pub";
/// Clés révoquées, une par ligne (chemin écrit dans `sshd_config`).
pub const REVOCATIONS: &str = "/etc/plisur/autorite/revocations";
/// Types de clés acceptés quand l'option est active : les clés, et les certificats de ces mêmes clés.
pub const ALGORITHMES_AVEC_CERTIFICATS: &str = "ssh-ed25519,sk-ssh-ed25519@openssh.com,\
ssh-ed25519-cert-v01@openssh.com,sk-ssh-ed25519-cert-v01@openssh.com";

fn chemin(r: &Racines, nom: &str) -> PathBuf {
    r.config.join(DOSSIER).join(nom)
}

/// L'option est active quand la partie publique d'une autorité est installée.
pub fn active(r: &Racines) -> bool {
    chemin(r, "ac.pub").exists()
}

/// Installe (ou remplace) la partie publique de l'autorité, vérifiée comme une clé de compte : une seule ligne
/// `ssh-ed25519` ou `sk-ssh-ed25519`, sans options, rien d'autre. Crée le fichier des révocations s'il manque.
/// Renvoie l'empreinte lisible de ce qui est installé (le type et le début de la clé).
pub fn installer(r: &Racines, texte: &str) -> Result<String, Erreur> {
    let ligne = une_ligne(texte)?;
    let propre = cle_ssh(ligne, "autorite").map_err(|e| Erreur::new(format!("autorité : {e}")))?;
    crate::systeme::dossier(&r.config.join(DOSSIER), 0o755)?;
    crate::systeme::ecrire_remplacer(&chemin(r, "ac.pub"), &propre, 0o644)?;
    let revocations = chemin(r, "revocations");
    if std::fs::symlink_metadata(&revocations).is_err() {
        crate::systeme::ecrire_nouveau(
            &revocations,
            "# Clés révoquées (plisur-admin autorite revoquer) : refusées même avec un certificat valide.\n",
            0o644,
        )?;
    }
    Ok(resume(&propre))
}

/// Ajoute une clé publique aux révocations (sans doublon). La clé, pas le certificat : révoquer la clé refuse tous les
/// certificats émis pour elle. Effet à la connexion suivante, sans recharger OpenSSH.
pub fn revoquer(r: &Racines, texte: &str) -> Result<String, Erreur> {
    if !active(r) {
        return Err(Erreur::new("aucune autorité installée : plisur-admin autorite installer <ac.pub> d'abord"));
    }
    let ligne = une_ligne(texte)?;
    if ligne.split_ascii_whitespace().next().is_some_and(|t| t.contains("-cert-")) {
        return Err(Erreur::new(
            "c'est un certificat : donnez la clé publique (fichier .pub sans -cert), qui révoque tous ses certificats",
        ));
    }
    let propre = cle_ssh(ligne, "revoquee").map_err(|e| Erreur::new(format!("révocation : {e}")))?;
    let fichier = chemin(r, "revocations");
    let actuel = std::fs::read_to_string(&fichier).map_err(|e| Erreur::new(format!("{} : {e}", fichier.display())))?;
    let cle = cle_de(&propre);
    if actuel.lines().any(|l| cle_de(l) == cle) {
        return Ok(format!("{} déjà révoquée", resume(&propre)));
    }
    let mut nouveau = actuel;
    if !nouveau.is_empty() && !nouveau.ends_with('\n') {
        nouveau.push('\n');
    }
    nouveau.push_str(&propre);
    crate::systeme::ecrire_remplacer(&fichier, &nouveau, 0o644)?;
    Ok(format!("{} révoquée", resume(&propre)))
}

/// Nombre de clés révoquées (lignes de clé, commentaires exclus).
pub fn nombre_de_revocations(r: &Racines) -> usize {
    std::fs::read_to_string(chemin(r, "revocations"))
        .map(|t| t.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).count())
        .unwrap_or(0)
}

/// Partie publique installée, telle quelle.
pub fn lire(r: &Racines) -> Option<String> {
    std::fs::read_to_string(chemin(r, "ac.pub")).ok()
}

/// Ce que `verifier` contrôle quand l'option est active : les deux fichiers présents, lisibles, jamais modifiables par
/// un autre que root, et la clé de l'autorité toujours valide. Chaque problème est une ligne ; aucune : tout va bien.
pub fn problemes(r: &Racines) -> Vec<String> {
    let mut p = Vec::new();
    match lire(r) {
        Some(t) => {
            if let Err(e) = une_ligne(&t).and_then(|l| cle_ssh(l, "autorite")) {
                p.push(format!("{CLE_AC} : {e}"));
            }
        }
        None => p.push(format!("{CLE_AC} illisible")),
    }
    // Le dossier compte autant que les fichiers : qui peut y écrire peut les remplacer.
    let dossier = r.config.join(DOSSIER);
    match std::fs::symlink_metadata(&dossier) {
        Ok(m) if !m.is_dir() => p.push(format!("{} n'est pas un dossier ordinaire", dossier.display())),
        Ok(m) => p.extend(droits_trop_larges(&m, &dossier)),
        Err(_) => {} // les fichiers, absents, le disent
    }
    for f in ["ac.pub", "revocations"] {
        let c = chemin(r, f);
        match std::fs::symlink_metadata(&c) {
            Ok(m) if !m.is_file() => p.push(format!("{} n'est pas un fichier ordinaire", c.display())),
            Ok(m) => {
                if let Some(e) = droits_trop_larges(&m, &c) {
                    p.push(e);
                }
            }
            Err(_) => p.push(format!(
                "{} absent : OpenSSH refuserait toute clé (RevokedKeys illisible) ou tout certificat",
                c.display()
            )),
        }
    }
    p
}

#[cfg(unix)]
fn droits_trop_larges(m: &std::fs::Metadata, c: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    if m.mode() & 0o022 != 0 || m.uid() != 0 {
        Some(format!(
            "{} : modifiable par un autre que root (mode {:04o}, uid {})",
            c.display(),
            m.mode() & 0o7777,
            m.uid()
        ))
    } else {
        None
    }
}

#[cfg(not(unix))]
fn droits_trop_larges(_m: &std::fs::Metadata, _c: &Path) -> Option<String> {
    None
}

/// La seule ligne utile d'un fichier de clé publique (lignes vides et commentaires ignorés).
fn une_ligne(texte: &str) -> Result<&str, Erreur> {
    let mut lignes = texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    match (lignes.next(), lignes.next()) {
        (Some(l), None) => Ok(l),
        (None, _) => Err(Erreur::new("fichier vide : une clé publique attendue")),
        (Some(_), Some(_)) => Err(Erreur::new("plusieurs clés dans le fichier : une seule attendue")),
    }
}

/// Type et contenu d'une ligne de clé, sans le commentaire.
fn cle_de(ligne: &str) -> (String, String) {
    let mut m = ligne.split_ascii_whitespace();
    (m.next().unwrap_or_default().to_owned(), m.next().unwrap_or_default().to_owned())
}

fn resume(ligne: &str) -> String {
    let (genre, b64) = cle_de(ligne);
    let fin: String = b64.chars().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{genre} …{fin}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::*;

    fn cle(octet: u8) -> String {
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32u32.to_be_bytes());
        blob.extend_from_slice(&[octet; 32]);
        format!("ssh-ed25519 {} ac@cabinet", STANDARD.encode(blob))
    }

    fn racines() -> (tempfile::TempDir, Racines) {
        let d = tempfile::tempdir().unwrap();
        let r = Racines { config: d.path().join("etc"), comptes: d.path().join("comptes") };
        std::fs::create_dir_all(&r.config).unwrap();
        (d, r)
    }

    #[test]
    fn installer_puis_revoquer() {
        let (_d, r) = racines();
        assert!(!active(&r));
        assert!(revoquer(&r, &cle(2)).is_err(), "pas de révocation sans autorité");
        installer(&r, &format!("# autorité du cabinet\n{}\n", cle(1))).unwrap();
        assert!(active(&r));
        assert!(lire(&r).unwrap().ends_with(" plisur:autorite\n"), "commentaire d'origine non recopié");
        assert_eq!(nombre_de_revocations(&r), 0);
        assert!(revoquer(&r, &cle(2)).unwrap().ends_with("révoquée"));
        assert!(revoquer(&r, &cle(2)).unwrap().ends_with("déjà révoquée"), "sans doublon");
        revoquer(&r, &cle(3)).unwrap();
        assert_eq!(nombre_de_revocations(&r), 2);
        // Réinstaller (nouvelle autorité) garde les révocations.
        installer(&r, &cle(4)).unwrap();
        assert_eq!(nombre_de_revocations(&r), 2);
    }

    #[test]
    fn refus() {
        let (_d, r) = racines();
        assert!(installer(&r, "").is_err(), "vide");
        assert!(installer(&r, &format!("{}\n{}\n", cle(1), cle(2))).is_err(), "deux clés");
        assert!(installer(&r, &format!("command=\"sh\" {}", cle(1))).is_err(), "options devant");
        assert!(installer(&r, "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ== x").is_err(), "RSA");
        assert!(!active(&r), "rien d'installé après un refus");
        installer(&r, &cle(1)).unwrap();
        let cert = cle(5).replacen("ssh-ed25519", "ssh-ed25519-cert-v01@openssh.com", 1);
        assert!(revoquer(&r, &cert).unwrap_err().to_string().contains("certificat"));
        assert!(revoquer(&r, "pas une clé").is_err());
        assert_eq!(nombre_de_revocations(&r), 0);
    }

    #[cfg(unix)]
    #[test]
    fn problemes_signales() {
        let (_d, r) = racines();
        installer(&r, &cle(1)).unwrap();
        // Hors root, le propriétaire n'est pas root : seul ce constat-là est attendu pour chaque fichier.
        let p = problemes(&r);
        assert!(p.iter().all(|l| l.contains("uid")), "{p:?}");
        use std::os::unix::fs::PermissionsExt as _;
        let dossier = r.config.join(DOSSIER);
        std::fs::set_permissions(&dossier, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(problemes(&r).iter().any(|l| l.contains("autorite :") && l.contains("0777")), "dossier ouvert à tous");
        std::fs::set_permissions(&dossier, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_file(dossier.join("revocations")).unwrap();
        assert!(problemes(&r).iter().any(|l| l.contains("absent")));
    }
}
