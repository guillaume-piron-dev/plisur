//! Le fichier de connexion d'un compte : tout ce que son titulaire doit savoir du serveur, en un seul fichier à lui
//! remettre (adresse, port, compte, empreinte de la clé d'hôte, clé des accusés). Rien de secret.
//!
//! Qui l'intercepte et le change pourrait y mettre **son** serveur : le client ne s'en sert donc qu'après comparaison de
//! l'empreinte, donnée par un autre chemin (de vive voix, sur papier).

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::{Digest as _, Sha256};

use crate::{Erreur, valider_nom};

/// La clé d'hôte publique du serveur (la seule que règle `plisur-admin ssh`).
pub const CLE_HOTE: &str = "/etc/ssh/ssh_host_ed25519_key.pub";
/// Première ligne du fichier ; le client la connaît aussi (`plisur_client::connexion`).
pub const ENTETE: &str = "plisur-connexion v1";

/// L'empreinte d'une clé d'hôte publique (« ssh-ed25519 AAAA… »), comme `ssh-keygen -lf` l'écrit.
pub fn empreinte(cle_hote: &str) -> Result<String, Erreur> {
    let mut mots = cle_hote.split_whitespace();
    let (Some("ssh-ed25519"), Some(corps)) = (mots.next(), mots.next()) else {
        return Err(Erreur::new("clé d'hôte Ed25519 illisible"));
    };
    let octets = STANDARD.decode(corps).map_err(|_| Erreur::new("clé d'hôte Ed25519 illisible"))?;
    Ok(format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(octets))))
}

/// Le texte du fichier de connexion de `compte`. `cle_accuses` : la ligne `plisur-accuses-hybride:…`, si le facteur est
/// en place.
pub fn fichier(
    adresse: &str,
    port: u16,
    compte: &str,
    cle_hote: &str,
    cle_accuses: Option<&str>,
) -> Result<String, Erreur> {
    valider_nom(compte)?;
    if adresse.is_empty() || adresse.len() > 253 || adresse.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Erreur::new(
            "--adresse : un nom ou une adresse IP, sans espace, que vos utilisateurs peuvent joindre",
        ));
    }
    if port == 0 {
        return Err(Erreur::new("--port : de 1 à 65535"));
    }
    let mut t =
        format!("{ENTETE}\nhote: {adresse}\nport: {port}\ncompte: {compte}\nempreinte: {}\n", empreinte(cle_hote)?);
    if let Some(cle) = cle_accuses.map(str::trim).filter(|c| !c.is_empty()) {
        if cle.contains(['\n', '\r']) {
            return Err(Erreur::new("clé des accusés illisible (plisur-admin facteur preparer la réécrit)"));
        }
        t.push_str(&format!("cle-accuses: {cle}\n"));
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    /// La clé publique d'exemple de github.com (publiée, avec son empreinte, dans leur documentation).
    const CLE: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl hote";
    const EMPREINTE: &str = "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU";

    #[test]
    fn meme_empreinte_que_ssh_keygen() {
        assert_eq!(empreinte(CLE).unwrap(), EMPREINTE);
        for mauvaise in ["", "ssh-rsa AAAA", "ssh-ed25519", "ssh-ed25519 pas+du+base64!"] {
            assert!(empreinte(mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn un_fichier_par_compte() {
        let t = fichier("sftp.exemple.fr", 2222, "cabinet", CLE, Some("plisur-accuses-hybride:x\n")).unwrap();
        assert_eq!(
            t,
            format!(
                "plisur-connexion v1\nhote: sftp.exemple.fr\nport: 2222\ncompte: cabinet\nempreinte: {EMPREINTE}\n\
                 cle-accuses: plisur-accuses-hybride:x\n"
            )
        );
        assert!(!fichier("192.0.2.1", 22, "cabinet", CLE, None).unwrap().contains("accuses"));
        for (adresse, port, compte) in [
            ("", 22, "cabinet"),
            ("a b", 22, "cabinet"),
            ("a\nport: 1", 22, "cabinet"),
            ("a", 0, "cabinet"),
            ("a", 22, "Cabinet"),
            ("a", 22, "x\ny"),
        ] {
            assert!(fichier(adresse, port, compte, CLE, None).is_err(), "{adresse} {port} {compte}");
        }
        assert!(fichier("a", 22, "cabinet", CLE, Some("x\nempreinte: autre")).is_err());
    }
}
