//! Configuration complète d'OpenSSH pour un serveur Plisur (doc 04 § 4, constats du doc 11).
//!
//! Un fichier entier, pas un ajout au `sshd_config` de la distribution : rien d'autre n'entre dans la configuration
//! (un `Subsystem` ou un `Match` venu d'ailleurs ne peut rien changer), et `plisur-admin verifier` compare la
//! configuration effective (`sshd -T`) à ce fichier.

use crate::{Erreur, GROUPE_COMPTES, valider_groupe, valider_nom};

/// Échanges de clés acceptés : hybrides post-quantiques seulement (D9 : obligatoire par défaut).
pub const ECHANGES_DE_CLES: &str = "mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com";
/// Échanges de clés de l'instance de la dérogation D9 : les post-quantiques d'abord (un client récent les obtient même
/// là), puis l'échange classique que les vieux clients connaissent.
pub const ECHANGES_DE_CLES_DEROGATION: &str = "mlkem768x25519-sha256,sntrup761x25519-sha512,\
sntrup761x25519-sha512@openssh.com,curve25519-sha256,curve25519-sha256@libssh.org";
/// Groupe des comptes autorisés sur l'instance de la dérogation D9.
pub const GROUPE_COMPAT: &str = "plisur-compat";
/// Configuration de l'instance de la dérogation D9 (seconde instance de `sshd`, port séparé).
pub const SSHD_CONFIG_DEROGATION: &str = "/etc/ssh/sshd_config_plisur_compat";
/// Processus maître de cette instance, hors systemd.
pub const PID_DEROGATION: &str = "/run/sshd-plisur-compat.pid";
/// Bannière de cette instance : montrée avant la connexion par WinSCP, FileZilla ou OpenSSH, pour que la personne qui
/// se connecte sache, sans avoir rien lu, que sa connexion n'est pas protégée contre un ordinateur quantique.
pub const BANNIERE_DEROGATION: &str = "/etc/plisur/banniere_derogation.txt";
/// Texte de la bannière (anglais ensuite, pour un client qui afficherait mal les accents).
pub const TEXTE_BANNIERE: &str = "\
ATTENTION : connexion Plisur SANS protection post-quantique (dérogation D9).
Ce compte y est autorisé à titre exceptionnel. Chaque fichier déposé ici est marqué
« transport classique » dans votre accusé et chez le destinataire.
Passez dès que possible à un client récent : client Plisur, ou WinSCP 6.5 ou plus récent.

WARNING: Plisur connection WITHOUT post-quantum protection (exception D9).
Every file sent here is marked \"classical transport\" for you and for the recipient.
Please move to an up-to-date client (Plisur client, WinSCP 6.5 or later) as soon as possible.
";
/// Chiffrements acceptés.
/// AES-256-GCM seul : Terrapin (CVE-2023-48795) ne le touche pas, même face à un client sans échange « strict » ;
/// ChaCha20-Poly1305 en est retiré (relecture par IA du 23/12, F8).
pub const CHIFFREMENTS: &str = "aes256-gcm@openssh.com";

/// Réglages de la configuration générée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReglagesSsh {
    /// Port d'écoute.
    pub port: u16,
    /// Groupe des administrateurs autorisés à se connecter avec un shell (par clé seulement), ou aucun : le serveur
    /// s'administre alors à la console.
    pub groupe_admin: Option<String>,
    /// Comptes révoqués (D10) : `RefuseConnection` avant tout le reste.
    pub revoques: Vec<String>,
    /// Service fermé au groupe Plisur par `plisur-admin verifier` après un échec critique (doc 10 § 4).
    pub ferme: bool,
    /// Certificats SSH de courte durée acceptés pour les comptes Plisur (EXG-24, [`crate::autorite`]).
    pub autorite: bool,
}

impl Default for ReglagesSsh {
    fn default() -> Self {
        ReglagesSsh { port: 22, groupe_admin: None, revoques: Vec::new(), ferme: false, autorite: false }
    }
}

/// Texte complet de `/etc/ssh/sshd_config`. Les noms sont vérifiés : rien de ce qui est donné ne peut ajouter une
/// ligne ou une directive.
pub fn configuration(r: &ReglagesSsh) -> Result<String, Erreur> {
    texte(r, None)
}

/// Texte complet de la configuration de l'instance de la dérogation D9 (doc 04 § 4, doc 11) : mêmes réglages que
/// l'instance principale (fermeture et révocations comprises), mais sur `port`, réservée au groupe `plisur-compat`,
/// avec l'échange de clés classique en plus, et `PLISUR_TRANSPORT=classique` posé par sshd pour que chaque dépôt soit
/// marqué. Aucun administrateur n'y entre.
pub fn configuration_derogation(r: &ReglagesSsh, port: u16) -> Result<String, Erreur> {
    if port == r.port {
        return Err(Erreur::new(format!("le port de la dérogation doit différer du port principal ({port})")));
    }
    texte(r, Some(port))
}

fn texte(r: &ReglagesSsh, derogation: Option<u16>) -> Result<String, Erreur> {
    if r.port == 0 || derogation == Some(0) {
        return Err(Erreur::new("port 0 refusé"));
    }
    if let Some(g) = &r.groupe_admin {
        valider_groupe(g)?;
        if g == GROUPE_COMPTES {
            return Err(Erreur::new("le groupe des administrateurs ne peut pas être celui des comptes"));
        }
    }
    for nom in &r.revoques {
        valider_nom(nom)?;
    }
    let groupes = match (&r.groupe_admin, derogation) {
        (_, Some(_)) => GROUPE_COMPAT.to_owned(),
        (Some(g), None) => format!("{GROUPE_COMPTES} {g}"),
        (None, None) => GROUPE_COMPTES.to_owned(),
    };
    let (entete, port, echanges) = match derogation {
        None => (
            "# /etc/ssh/sshd_config généré par plisur-admin (docs/04 § 4) : ne pas modifier à la main, régénérer.\n\
             # plisur-admin verifier compare la configuration effective (sshd -T) à ce fichier.\n",
            r.port,
            ECHANGES_DE_CLES,
        ),
        Some(p) => (
            "# Instance de la dérogation D9 générée par plisur-admin (docs/04 § 4, doc 11) : ne pas modifier à la main.\n\
             # Comptes du groupe plisur-compat seulement ; échange de clés classique accepté ; chaque dépôt est marqué.\n\
             PidFile /run/sshd-plisur-compat.pid\n\
             SetEnv PLISUR_TRANSPORT=classique\n\
             Banner /etc/plisur/banniere_derogation.txt\n",
            p,
            ECHANGES_DE_CLES_DEROGATION,
        ),
    };
    let algorithmes = if r.autorite {
        crate::autorite::ALGORITHMES_AVEC_CERTIFICATS
    } else {
        "ssh-ed25519,sk-ssh-ed25519@openssh.com"
    };
    // Avec l'autorité, la liste des clés révoquées vaut pour tous (une clé volée d'administrateur aussi).
    let revocations =
        if r.autorite { format!("RevokedKeys {}\n", crate::autorite::REVOCATIONS) } else { String::new() };
    let mut t = format!(
        "{entete}Port {port}
HostKey /etc/ssh/ssh_host_ed25519_key

KexAlgorithms {echanges}
Ciphers {CHIFFREMENTS}
HostKeyAlgorithms ssh-ed25519
PubkeyAcceptedAlgorithms {algorithmes}

PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
UsePAM no
AllowGroups {groupes}
AuthorizedKeysFile none
{revocations}PermitUserEnvironment no
DisableForwarding yes
PermitTTY no
PrintMotd no
MaxAuthTries 3
LoginGraceTime 30
# Connexions pas encore authentifiées : au-delà de 10, de plus en plus de refus, tous à 100. Une adresse qui échoue
# souvent est mise à l'écart un moment.
MaxStartups 10:30:100
PerSourcePenalties yes
# Liaison perdue (plus de signal, câble arraché) : la session et son dépôt partiel sont fermés en 60 s environ.
ClientAliveInterval 15
ClientAliveCountMax 4
LogLevel VERBOSE
Subsystem sftp internal-sftp
"
    );
    if r.ferme {
        t.push_str(&format!(
            "\n# FERMÉ par plisur-admin verifier après un échec critique : voir {FERMETURE}.\n# Rouvrir avec « plisur-admin rouvrir » une fois la cause corrigée.\nMatch Group {GROUPE_COMPTES}\n    RefuseConnection yes\n"
        ));
    }
    if !r.revoques.is_empty() {
        t.push_str(&format!(
            "\n# Comptes révoqués (D10) : refusés avant toute authentification (aucun compte n'a de mot de passe utilisable : « * »).\nMatch User {}\n    RefuseConnection yes\n",
            r.revoques.join(",")
        ));
    }
    if let (Some(g), None) = (&r.groupe_admin, derogation) {
        t.push_str(&format!(
            "\n# Administrateurs : shell, par clé seulement.\nMatch Group {g}\n    AuthenticationMethods publickey\n    AuthorizedKeysFile .ssh/authorized_keys\n    PermitTTY yes\n"
        ));
    }
    // Certificats (EXG-24) : seulement pour les comptes Plisur ; le principal du certificat doit être le nom du compte.
    let autorite =
        if r.autorite { format!("    TrustedUserCAKeys {}\n", crate::autorite::CLE_AC) } else { String::new() };
    t.push_str(&format!(
        "\n# Comptes Plisur (D8) : plisur-sftp est leur shell et leur seule commande.\nMatch Group {GROUPE_COMPTES}\n    AuthenticationMethods publickey\n    AuthorizedKeysFile /etc/plisur/cles/%u\n{autorite}    ForceCommand {}\n    MaxSessions 4\n    PermitUserRC no\n    PermitTunnel no\n",
        plisur_serveur::COMMANDE_FORCEE
    ));
    Ok(t)
}

/// Fichier dont la présence ferme le service au groupe Plisur ; il contient la date et les raisons.
pub const FERMETURE: &str = "/etc/plisur/fermeture.txt";

/// Port et groupe des administrateurs d'une configuration écrite par [`configuration`] (pour la réécrire à
/// l'identique, fermée ou rouverte).
pub fn lire_reglages(texte: &str) -> (u16, Option<String>) {
    let (mut port, mut groupe) = (22, None);
    for ligne in texte.lines().map(str::trim) {
        let mut mots = ligne.split_ascii_whitespace();
        match (mots.next(), mots.next(), mots.next()) {
            (Some("Port"), Some(p), None) => port = p.parse().unwrap_or(22),
            (Some("AllowGroups"), Some(GROUPE_COMPTES), Some(g)) => groupe = Some(g.to_owned()),
            _ => {}
        }
    }
    (port, groupe)
}

/// Comptes révoqués lus dans `revoques.txt` (un nom par ligne, `#` pour commenter) ; fichier absent : aucun.
pub fn lire_revoques(texte: Option<&str>) -> Result<Vec<String>, Erreur> {
    let Some(texte) = texte else { return Ok(Vec::new()) };
    let mut noms = Vec::new();
    for ligne in texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        valider_nom(ligne)?;
        noms.push(ligne.to_owned());
    }
    noms.sort();
    noms.dedup();
    Ok(noms)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn par_defaut() {
        let t = configuration(&ReglagesSsh::default()).unwrap();
        assert!(t.contains(&format!("KexAlgorithms {ECHANGES_DE_CLES}\n")));
        assert!(t.contains("AllowGroups plisur-comptes\n"));
        assert!(t.contains("ForceCommand /usr/libexec/plisur/plisur-sftp\n"));
        assert!(t.contains("Subsystem sftp internal-sftp\n"));
        assert!(!t.contains("RefuseConnection"));
        assert!(!t.contains("PermitTTY yes"));
        // Le bloc des comptes vient en dernier : après lui, plus rien n'est global.
        assert!(t.trim_end().ends_with("PermitTunnel no"));
    }

    #[test]
    fn admin_et_revoques() {
        let r = ReglagesSsh {
            port: 2222,
            groupe_admin: Some("sudo".into()),
            revoques: vec!["dupont".into()],
            ferme: false,
            autorite: false,
        };
        let t = configuration(&r).unwrap();
        assert!(t.contains("Port 2222\n"));
        assert!(t.contains("AllowGroups plisur-comptes sudo\n"));
        let refus = t.find("Match User dupont\n    RefuseConnection yes").unwrap();
        let admin = t.find("Match Group sudo").unwrap();
        let comptes = t.find("Match Group plisur-comptes").unwrap();
        assert!(refus < admin && admin < comptes);
    }

    #[test]
    fn aucune_injection() {
        for g in ["sudo\nPermitRootLogin yes", "sudo plisur", "plisur-comptes", ""] {
            let r = ReglagesSsh { groupe_admin: Some(g.into()), ..ReglagesSsh::default() };
            assert!(configuration(&r).is_err(), "{g:?}");
        }
        let r = ReglagesSsh { revoques: vec!["dupont,root".into()], ..ReglagesSsh::default() };
        assert!(configuration(&r).is_err());
        assert!(configuration(&ReglagesSsh { port: 0, ..ReglagesSsh::default() }).is_err());
    }

    #[test]
    fn fermeture() {
        let r = ReglagesSsh { ferme: true, revoques: vec!["martin".into()], ..ReglagesSsh::default() };
        let t = configuration(&r).unwrap();
        let ferme = t.find("Match Group plisur-comptes\n    RefuseConnection yes").unwrap();
        assert!(ferme < t.find("Match User martin").unwrap());
        assert!(ferme < t.find("ForceCommand").unwrap());
        assert!(!configuration(&ReglagesSsh::default()).unwrap().contains("RefuseConnection"));
    }

    #[test]
    fn autorite_de_certificats() {
        let sans = configuration(&ReglagesSsh::default()).unwrap();
        assert!(!sans.contains("TrustedUserCAKeys") && !sans.contains("RevokedKeys") && !sans.contains("-cert-"));
        let r = ReglagesSsh { autorite: true, groupe_admin: Some("sudo".into()), ..ReglagesSsh::default() };
        let t = configuration(&r).unwrap();
        let lignes: Vec<&str> = t.lines().collect();
        assert!(
            lignes.contains(
                &format!("PubkeyAcceptedAlgorithms {}", crate::autorite::ALGORITHMES_AVEC_CERTIFICATS).as_str()
            )
        );
        assert!(lignes.contains(&"RevokedKeys /etc/plisur/autorite/revocations"));
        // L'autorité ne vaut que dans le bloc des comptes Plisur : pas pour les administrateurs.
        let ac = t.find("    TrustedUserCAKeys /etc/plisur/autorite/ac.pub\n").unwrap();
        assert!(ac > t.find("Match Group plisur-comptes").unwrap());
        assert!(ac > t.find("Match Group sudo").unwrap());
        assert_eq!(t.matches("TrustedUserCAKeys").count(), 1);
        assert!(t.trim_end().ends_with("PermitTunnel no"));
        // La dérogation suit les mêmes réglages.
        assert!(configuration_derogation(&r, 2222).unwrap().contains("TrustedUserCAKeys"));
    }

    #[test]
    fn reglages_relus() {
        let r = ReglagesSsh { port: 2222, groupe_admin: Some("sudo".into()), ..ReglagesSsh::default() };
        assert_eq!(lire_reglages(&configuration(&r).unwrap()), (2222, Some("sudo".into())));
        assert_eq!(lire_reglages(&configuration(&ReglagesSsh::default()).unwrap()), (22, None));
    }

    #[test]
    fn revoques() {
        assert_eq!(lire_revoques(None).unwrap(), Vec::<String>::new());
        assert_eq!(lire_revoques(Some("# révoqués\nmartin\ndupont\nmartin\n")).unwrap(), ["dupont", "martin"]);
        assert!(lire_revoques(Some("dupont root")).is_err());
    }

    #[test]
    fn derogation_d9() {
        let r = ReglagesSsh {
            groupe_admin: Some("sudo".into()),
            ferme: true,
            revoques: vec!["martin".into()],
            ..ReglagesSsh::default()
        };
        let t = configuration_derogation(&r, 2222).unwrap();
        let lignes: Vec<&str> = t.lines().collect();
        assert!(lignes.contains(&"Port 2222"));
        assert!(lignes.contains(&"AllowGroups plisur-compat"), "seuls les comptes autorisés");
        assert!(lignes.contains(&"SetEnv PLISUR_TRANSPORT=classique"));
        assert!(lignes.contains(&"PidFile /run/sshd-plisur-compat.pid"));
        assert!(lignes.contains(&format!("Banner {BANNIERE_DEROGATION}").as_str()));
        assert!(TEXTE_BANNIERE.starts_with("ATTENTION : connexion Plisur SANS protection post-quantique"));
        let kex = lignes.iter().find_map(|l| l.strip_prefix("KexAlgorithms ")).unwrap();
        assert!(kex.starts_with(ECHANGES_DE_CLES), "post-quantique d'abord : {kex}");
        assert!(kex.ends_with(",curve25519-sha256,curve25519-sha256@libssh.org"));
        assert!(!t.contains("Match Group sudo"), "aucun administrateur sur la dérogation");
        assert!(t.contains("Match Group plisur-comptes\n    RefuseConnection yes"), "fermeture aussi ici");
        assert!(t.contains("Match User martin\n    RefuseConnection yes"), "révocations aussi ici");
        assert!(t.contains("ForceCommand"));
        // L'instance principale reste post-quantique seulement, sans marque.
        let principale = configuration(&r).unwrap();
        assert!(!principale.contains("curve25519-sha256,") && !principale.contains("SetEnv"));
        assert!(configuration_derogation(&r, 22).is_err(), "même port que l'instance principale");
        assert!(configuration_derogation(&r, 0).is_err());
    }
}
