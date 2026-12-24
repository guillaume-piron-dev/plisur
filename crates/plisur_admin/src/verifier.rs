//! Autocontrôle du serveur, `plisur-admin verifier` (doc 10 § 4), et fermeture par `RefuseConnection`.
//!
//! Les contrôles relisent ce que le système fait vraiment (`sshd -T`, `/etc/shadow`, les droits sur le disque), jamais
//! ce que `plisur-admin` croit avoir écrit. En cas d'échec critique, le service est fermé au groupe Plisur : la
//! configuration d'OpenSSH est réécrite avec `RefuseConnection` et rechargée, la configuration trouvée est gardée pour
//! l'enquête, et rien n'est réparé en silence. `plisur-admin rouvrir` rouvre une fois la cause corrigée.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::compte::{self, BOITES, Racines, SHELL_PLISUR};
use crate::environnement;
use crate::ssh::{
    self, CHIFFREMENTS, ECHANGES_DE_CLES, ECHANGES_DE_CLES_DEROGATION, GROUPE_COMPAT, PID_DEROGATION, ReglagesSsh,
    SSHD_CONFIG_DEROGATION,
};
use crate::systeme::{ecrire_nouveau, identifiant};
use crate::{Erreur, FACTEUR, GROUPE_COMPTES};
use crate::{derogation, facteur, horloge};

/// Gravité d'un constat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Niveau {
    /// Contrôle pas encore disponible, ou information.
    Info,
    /// Conforme.
    Ok,
    /// À regarder, sans danger immédiat.
    Avertissement,
    /// Le service doit être fermé.
    Critique,
}

impl Niveau {
    fn etiquette(self) -> &'static str {
        match self {
            Niveau::Info => "INFO    ",
            Niveau::Ok => "OK      ",
            Niveau::Avertissement => "AVERT   ",
            Niveau::Critique => "CRITIQUE",
        }
    }
}

/// Un résultat de contrôle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constat {
    /// Gravité.
    pub niveau: Niveau,
    /// Contrôle (doc 10 § 4).
    pub controle: &'static str,
    /// Ce qui a été vu.
    pub detail: String,
}

impl fmt::Display for Constat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:<12} {}", self.niveau.etiquette(), self.controle, self.detail)
    }
}

fn constat(niveau: Niveau, controle: &'static str, detail: impl Into<String>) -> Constat {
    Constat { niveau, controle, detail: detail.into() }
}

/// Valeur d'un mot clé dans une sortie de `sshd -T` (mots clés en minuscules, une ligne chacun).
pub fn valeur_sshd<'a>(sortie: &'a str, cle: &str) -> Option<&'a str> {
    sortie.lines().find_map(|l| l.split_once(' ').filter(|(k, _)| *k == cle).map(|(_, v)| v.trim()))
}

/// Réglages globaux attendus dans `sshd -T` (doc 04 § 4).
const GLOBAL: [(&str, &str, Niveau); 14] = [
    ("kexalgorithms", ECHANGES_DE_CLES, Niveau::Critique),
    ("ciphers", CHIFFREMENTS, Niveau::Critique),
    ("hostkeyalgorithms", "ssh-ed25519", Niveau::Critique),
    ("pubkeyacceptedalgorithms", "ssh-ed25519,sk-ssh-ed25519@openssh.com", Niveau::Critique),
    ("passwordauthentication", "no", Niveau::Critique),
    ("kbdinteractiveauthentication", "no", Niveau::Critique),
    ("permitrootlogin", "no", Niveau::Critique),
    ("permituserenvironment", "no", Niveau::Critique),
    ("authorizedkeysfile", "none", Niveau::Critique),
    ("subsystem", "sftp internal-sftp", Niveau::Critique),
    ("usepam", "no", Niveau::Avertissement),
    ("loglevel", "VERBOSE", Niveau::Avertissement),
    ("clientaliveinterval", "15", Niveau::Avertissement),
    ("clientalivecountmax", "4", Niveau::Avertissement),
];

/// Réglages attendus pour un compte Plisur (`sshd -T -C user=<compte>,…`).
const COMPTE: [(&str, &str, Niveau); 7] = [
    ("forcecommand", SHELL_PLISUR, Niveau::Critique),
    ("authorizedkeysfile", "/etc/plisur/cles/%u", Niveau::Critique),
    ("authenticationmethods", "publickey", Niveau::Critique),
    ("disableforwarding", "yes", Niveau::Critique),
    ("permittty", "no", Niveau::Critique),
    ("permituserrc", "no", Niveau::Avertissement),
    ("permittunnel", "no", Niveau::Avertissement),
];

fn comparer(sortie: &str, attendus: &[(&str, &str, Niveau)], controle: &'static str, contexte: &str) -> Vec<Constat> {
    attendus
        .iter()
        .map(|(cle, attendu, niveau)| match valeur_sshd(sortie, cle) {
            Some(v) if v.eq_ignore_ascii_case(attendu) => constat(Niveau::Ok, controle, format!("{contexte}{cle} {v}")),
            Some(v) => constat(*niveau, controle, format!("{contexte}{cle} {v} (attendu : {attendu})")),
            None => constat(Niveau::Avertissement, controle, format!("{contexte}{cle} absent de sshd -T")),
        })
        .collect()
}

/// Contrôle 1 : configuration effective d'OpenSSH, globale puis pour un compte Plisur.
pub fn evaluer_sshd(global: &str, compte: Option<(&str, &str)>, ferme: bool) -> Vec<Constat> {
    // Certificats de courte durée (EXG-24) : la liste des types de clés s'allonge des seuls certificats de ces clés.
    let autorite = compte.and_then(|(_, s)| valeur_sshd(s, "trustedusercakeys")).is_some_and(|v| v != "none");
    let mut attendus = GLOBAL;
    if autorite {
        for a in &mut attendus {
            if a.0 == "pubkeyacceptedalgorithms" {
                a.1 = crate::autorite::ALGORITHMES_AVEC_CERTIFICATS;
            }
        }
    }
    let mut c = comparer(global, &attendus, "openssh", "");
    if autorite {
        let r = valeur_sshd(global, "revokedkeys").unwrap_or("none");
        let niveau = if r == crate::autorite::REVOCATIONS { Niveau::Ok } else { Niveau::Critique };
        c.push(constat(niveau, "openssh", format!("revokedkeys {r} (certificats de courte durée)")));
    }
    match valeur_sshd(global, "allowgroups") {
        Some(g) if g.split_ascii_whitespace().any(|x| x == GROUPE_COMPTES) => {
            c.push(constat(Niveau::Ok, "openssh", format!("allowgroups {g}")));
        }
        autre => c.push(constat(
            Niveau::Avertissement,
            "openssh",
            format!("allowgroups {} : {GROUPE_COMPTES} absent", autre.unwrap_or("-")),
        )),
    }
    match compte {
        Some((nom, sortie)) => {
            c.extend(comparer(sortie, &COMPTE, "openssh", &format!("[{nom}] ")));
            let refus = valeur_sshd(sortie, "refuseconnection").unwrap_or("no");
            let attendu = if ferme { "yes" } else { "no" };
            let niveau = if refus == attendu {
                Niveau::Ok
            } else if ferme {
                Niveau::Critique
            } else {
                Niveau::Avertissement
            };
            c.push(constat(niveau, "openssh", format!("[{nom}] refuseconnection {refus} (attendu : {attendu})")));
        }
        None => c.push(constat(Niveau::Info, "openssh", "aucun compte : réglages par compte non contrôlés")),
    }
    c
}

/// Version d'OpenSSH dans la sortie de `sshd -V` (« OpenSSH_10.0p2 Debian-7+deb13u4, OpenSSL … »).
pub fn version_openssh(sortie: &str) -> Option<(u32, u32)> {
    let v = sortie.split("OpenSSH_").nth(1)?;
    let (majeure, reste) = v.split_once('.')?;
    let mineure: String = reste.chars().take_while(char::is_ascii_digit).collect();
    Some((majeure.parse().ok()?, mineure.parse().ok()?))
}

/// Contrôle 2 : OpenSSH 10.0 au moins (ML-KEM par défaut, `RefuseConnection` dans un bloc `Match`, constat C3).
pub fn evaluer_version(sortie: &str) -> Constat {
    let ligne = sortie.lines().next().unwrap_or("").trim().to_owned();
    match version_openssh(sortie) {
        Some(v) if v >= (10, 0) => constat(Niveau::Ok, "version", ligne),
        Some(_) => constat(Niveau::Critique, "version", format!("{ligne} : OpenSSH 10.0 au moins")),
        None => constat(Niveau::Critique, "version", format!("version d'OpenSSH illisible : {ligne}")),
    }
}

/// Contrôle 8 (comptes) : mot de passe `*` (actif, sans mot de passe possible : C5) ou verrouillé `!…` (révoqué),
/// shell `plisur-sftp`. Un mot de passe réactivé est critique (doc 10 § 4).
pub fn evaluer_comptes(passwd: &str, shadow: &str, comptes: &[String]) -> Vec<Constat> {
    let mut c = Vec::new();
    for nom in comptes {
        let champs = |fichier: &str| -> Option<Vec<String>> {
            fichier
                .lines()
                .map(|l| l.split(':').map(str::to_owned).collect::<Vec<_>>())
                .find(|ch| ch.first().map(String::as_str) == Some(nom.as_str()))
        };
        match champs(shadow).and_then(|ch| ch.get(1).cloned()) {
            Some(m) if m == "*" => {
                c.push(constat(Niveau::Ok, "comptes", format!("{nom} : aucun mot de passe possible")))
            }
            Some(m) if m.starts_with('!') => {
                c.push(constat(Niveau::Ok, "comptes", format!("{nom} : verrouillé (révoqué)")))
            }
            Some(_) => c.push(constat(Niveau::Critique, "comptes", format!("{nom} : mot de passe réactivé"))),
            None => c.push(constat(Niveau::Critique, "comptes", format!("{nom} : profil sans utilisateur système"))),
        }
        match champs(passwd).and_then(|ch| ch.get(6).cloned()) {
            Some(s) if s == SHELL_PLISUR => {}
            Some(s) => {
                c.push(constat(Niveau::Critique, "comptes", format!("{nom} : shell {s} (attendu : {SHELL_PLISUR})")))
            }
            None => {}
        }
    }
    if comptes.is_empty() {
        c.push(constat(Niveau::Info, "comptes", "aucun compte"));
    }
    c
}

/// Les membres d'un groupe : ceux dont c'est le groupe principal (`/etc/passwd`) et ceux qu'il nomme (`/etc/group`),
/// triés, sans doublon. Groupe inconnu : aucun.
pub fn membres_du_groupe(groupe: &str, passwd: &str, groupes: &str) -> Vec<String> {
    let mut membres = std::collections::BTreeSet::new();
    let ligne = groupes.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|ch| ch.first() == Some(&groupe));
    if let Some(ch) = ligne {
        if let Some(liste) = ch.get(3) {
            membres.extend(liste.split(',').map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned));
        }
        if let Some(gid) = ch.get(2) {
            for l in passwd.lines() {
                let p: Vec<&str> = l.split(':').collect();
                if p.get(3) == Some(gid)
                    && let Some(nom) = p.first()
                {
                    membres.insert((*nom).to_owned());
                }
            }
        }
    }
    membres.into_iter().collect()
}

/// Constat C14 : avec `UsePAM no`, OpenSSH refuse tout compte au mot de passe verrouillé (« ! » en tête dans
/// `/etc/shadow`, ce que crée cloud-init pour un administrateur à clé seule), même avec sa clé. Rend les membres du
/// groupe d'administration qui pourront se connecter, puis ceux qui ne le pourront pas.
pub fn acces_administrateurs(groupe: &str, passwd: &str, groupes: &str, shadow: &str) -> (Vec<String>, Vec<String>) {
    let mut ok = Vec::new();
    let mut bloques = Vec::new();
    for nom in membres_du_groupe(groupe, passwd, groupes) {
        let verrouille = shadow
            .lines()
            .map(|l| l.split(':').collect::<Vec<_>>())
            .find(|ch| ch.first() == Some(&nom.as_str()))
            .and_then(|ch| ch.get(1).map(|m| m.starts_with('!')))
            .unwrap_or(false);
        if verrouille { bloques.push(nom) } else { ok.push(nom) }
    }
    (ok, bloques)
}

/// Contrôle 8 (doc 10 § 4) : les administrateurs gardent-ils l'accès par SSH (constat C14) ? Avertissement seulement :
/// la console reste, et Plisur n'en dépend pas.
pub fn evaluer_administrateurs(groupe: &str, passwd: &str, groupes: &str, shadow: &str) -> Vec<Constat> {
    let (ok, bloques) = acces_administrateurs(groupe, passwd, groupes, shadow);
    let mut c: Vec<Constat> = bloques
        .iter()
        .map(|b| {
            constat(
                Niveau::Avertissement,
                "administrateurs",
                format!(
                    "{b} : mot de passe verrouillé, OpenSSH (UsePAM no) le refuse même avec sa clé : usermod -p '*' {b} \
                     (constat C14)"
                ),
            )
        })
        .collect();
    if ok.is_empty() {
        c.push(constat(
            Niveau::Avertissement,
            "administrateurs",
            format!("aucun membre du groupe {groupe} ne peut se connecter par SSH : console seulement"),
        ));
    } else {
        c.push(constat(
            Niveau::Ok,
            "administrateurs",
            format!("groupe {groupe} : {} peu(ven)t se connecter, par clé seulement", ok.join(", ")),
        ));
    }
    c
}

/// Ce qu'un chemin doit être.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attendu {
    /// Dossier ou fichier de configuration, binaire : à root, que ni le groupe ni les autres ne peuvent modifier.
    Root,
    /// Espace d'un compte : à lui et au groupe du facteur (UID, GID), 0710.
    Compte(u32, u32),
    /// Boîte d'un compte (sortie, entrée, accusés) : à lui et au groupe du facteur (UID, GID), 2770.
    Boite(u32, u32),
    /// Dossier du journal, journal : au facteur (UID), fermé aux autres comptes.
    Facteur(u32),
    /// Clé privée des accusés : au facteur (UID), illisible de tout autre.
    ClePrivee(u32),
}

/// Contrôle 3, pour un chemin : `lien` vrai si c'est un lien symbolique (refusé partout).
pub fn evaluer_droit(chemin: &str, lien: bool, uid: u32, gid: u32, mode: u32, attendu: Attendu) -> Constat {
    let m = mode & 0o7777;
    match attendu {
        _ if lien => constat(Niveau::Critique, "droits", format!("{chemin} est un lien symbolique")),
        Attendu::Root if uid != 0 => {
            constat(Niveau::Critique, "droits", format!("{chemin} appartient à l'UID {uid}, pas à root"))
        }
        Attendu::Root if m & 0o022 != 0 => {
            constat(Niveau::Critique, "droits", format!("{chemin} modifiable par d'autres ({m:04o})"))
        }
        Attendu::Root => constat(Niveau::Ok, "droits", format!("{chemin} root {m:04o}")),
        Attendu::Facteur(u) | Attendu::ClePrivee(u) if uid != u => {
            constat(Niveau::Critique, "droits", format!("{chemin} appartient à l'UID {uid}, pas à {FACTEUR} ({u})"))
        }
        Attendu::ClePrivee(_) if m & 0o077 != 0 => {
            constat(Niveau::Critique, "droits", format!("{chemin} lisible par d'autres que {FACTEUR} ({m:04o})"))
        }
        Attendu::Facteur(_) if m & 0o027 != 0 => {
            constat(Niveau::Critique, "droits", format!("{chemin} ouvert à d'autres que {FACTEUR} ({m:04o})"))
        }
        Attendu::Facteur(_) | Attendu::ClePrivee(_) => {
            constat(Niveau::Ok, "droits", format!("{chemin} {FACTEUR} {m:04o}"))
        }
        Attendu::Compte(u, _) | Attendu::Boite(u, _) if uid != u => {
            constat(Niveau::Critique, "droits", format!("{chemin} appartient à l'UID {uid}, pas au compte ({u})"))
        }
        Attendu::Compte(_, g) | Attendu::Boite(_, g) if gid != g => constat(
            Niveau::Critique,
            "droits",
            format!("{chemin} au groupe {gid}, pas à {FACTEUR} ({g}) : d'autres que le facteur pourraient y entrer"),
        ),
        Attendu::Compte(..) | Attendu::Boite(..) if m & 0o007 != 0 => {
            constat(Niveau::Critique, "droits", format!("{chemin} ouvert à tous ({m:04o})"))
        }
        Attendu::Compte(..) if m != 0o710 => {
            constat(Niveau::Avertissement, "droits", format!("{chemin} en {m:04o} (attendu : 0710)"))
        }
        Attendu::Boite(..) if m != 0o2770 => {
            constat(Niveau::Avertissement, "droits", format!("{chemin} en {m:04o} (attendu : 2770)"))
        }
        Attendu::Compte(..) => constat(Niveau::Ok, "droits", format!("{chemin} 0710")),
        Attendu::Boite(..) => constat(Niveau::Ok, "droits", format!("{chemin} 2770")),
    }
}

// ------------------------------------------------------------------ sur le vrai système

fn commande(programme: &str, args: &[&str]) -> Result<(bool, String), Erreur> {
    let s = Command::new(programme)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
        .map_err(|e| Erreur::new(format!("{programme} : {e}")))?;
    let mut texte = String::from_utf8_lossy(&s.stdout).into_owned();
    texte.push_str(&String::from_utf8_lossy(&s.stderr));
    Ok((s.status.success(), texte))
}

#[cfg(unix)]
fn droit(chemin: &Path, attendu: Attendu) -> Constat {
    use std::os::unix::fs::MetadataExt as _;
    match std::fs::symlink_metadata(chemin) {
        Ok(m) => evaluer_droit(
            &chemin.display().to_string(),
            m.file_type().is_symlink(),
            m.uid(),
            m.gid(),
            m.mode(),
            attendu,
        ),
        Err(e) => constat(Niveau::Critique, "droits", format!("{} : {e}", chemin.display())),
    }
}

#[cfg(not(unix))]
fn droit(chemin: &Path, _attendu: Attendu) -> Constat {
    constat(Niveau::Info, "droits", format!("{} : non contrôlé hors Unix", chemin.display()))
}

/// Contrôle 7 : journal chaîné intact et concordant avec chaque accusé. Une faute est critique : le journal est la
/// preuve des remises.
fn controler_journal(r: &Racines) -> (Vec<Constat>, facteur::BilanJournal) {
    // Sous le verrou du journal ; une tournée qui le garde plus de deux minutes reporte le contrôle à la prochaine
    // heure, sans fermer le service.
    let b = match facteur::verifier_journal_sous_verrou(r, std::time::Duration::from_secs(120)) {
        Ok(b) => b,
        Err(e) => {
            let c = constat(Niveau::Avertissement, "journal", format!("non contrôlé cette fois : {e}"));
            return (vec![c], facteur::BilanJournal::default());
        }
    };
    if b.fautes.is_empty() {
        let tete: String = b.tete.chars().take(16).collect();
        let retires = if b.retires > 0 {
            format!(" (maillons 1 à {} retirés par la conservation)", b.retires)
        } else {
            String::new()
        };
        let mut c = vec![constat(
            Niveau::Ok,
            "journal",
            format!(
                "journal intact : {} maillon(s){retires}, tête {tete}…, {} accusé(s) concordant(s)",
                b.maillons, b.accuses
            ),
        )];
        if b.ligne_coupee {
            c.push(constat(
                Niveau::Avertissement,
                "journal",
                "dernière ligne coupée en pleine écriture (disque plein ?) : la prochaine tournée du facteur la retire ; \
                 vérifiez la place libre"
                    .to_owned(),
            ));
        }
        return (c, b);
    }
    let mut c: Vec<Constat> =
        b.fautes.iter().take(5).map(|f| constat(Niveau::Critique, "journal", f.clone())).collect();
    if b.fautes.len() > 5 {
        c.push(constat(
            Niveau::Critique,
            "journal",
            format!("et {} autre(s) faute(s)", b.fautes.len().saturating_sub(5)),
        ));
    }
    (c, b)
}

/// Minuterie des durées de conservation, livrée par le paquet.
const MINUTEUR_CONSERVATION: &str = "/usr/lib/systemd/system/plisur-conservation.timer";

fn jours(n: u32) -> String {
    if n == 0 { "jamais effacés".to_owned() } else { format!("{n} jour(s)") }
}

/// Contrôle 8 bis : durées de conservation : réglages lisibles et minuterie quotidienne active. Un
/// fichier illisible n'efface rien : c'est un avertissement, pas un danger.
fn controler_conservation(r: &Racines) -> Vec<Constat> {
    let mut c = vec![match plisur_facteur::conservation::lire(&r.config) {
        Ok((g, du_fichier)) => constat(
            Niveau::Info,
            "conservation",
            format!(
                "fichiers jamais retirés : {} ; journal et accusés : {} ({})",
                jours(g.fichiers),
                jours(g.traces),
                if du_fichier { "conservation.txt" } else { "valeurs par défaut" }
            ),
        ),
        Err(e) => constat(
            Niveau::Avertissement,
            "conservation",
            format!("{e} : rien n'est effacé tant qu'il n'est pas corrigé"),
        ),
    }];
    if sous_systemd() && Path::new(MINUTEUR_CONSERVATION).exists() {
        match commande("systemctl", &["is-enabled", "--quiet", "plisur-conservation.timer"]) {
            Ok((true, _)) => {}
            _ => c.push(constat(
                Niveau::Avertissement,
                "conservation",
                "plisur-conservation.timer inactif : rien n'est effacé (systemctl enable --now plisur-conservation.timer)",
            )),
        }
    }
    c
}

/// Contrôle 2 bis (doc 19 § 7) : ce serveur tourne-t-il sur un environnement essayé ? Avertissement seulement, avec
/// l'écart exact ; le tableau des versions essayées est livré dans le programme.
fn controler_versions() -> Vec<Constat> {
    let essais = environnement::essais(environnement::TABLEAU);
    if essais.is_empty() {
        return vec![constat(Niveau::Info, "versions", "aucun jeu de versions essayées livré avec ce programme")];
    }
    let env = environnement::mesurer();
    evaluer_versions(&env, &environnement::ecarts(&env, &essais))
}

fn evaluer_versions(env: &environnement::Environnement, ecarts: &[String]) -> Vec<Constat> {
    if ecarts.is_empty() {
        return vec![constat(
            Niveau::Ok,
            "versions",
            format!(
                "environnement essayé : {}, OpenSSH {}, glibc {}, noyau {}, Landlock {}",
                env.distribution, env.openssh, env.glibc, env.noyau, env.landlock
            ),
        )];
    }
    ecarts
        .iter()
        .map(|e| {
            constat(
                Niveau::Avertissement,
                "versions",
                format!("{e} : hors des versions essayées (docs/versions_essayees.md), à essayer avant d'y compter"),
            )
        })
        .collect()
}

/// Contrôle 7 ter : la clé des accusés (doc 05) : lisible, hybride, accordée à sa partie publique (sinon
/// le facteur ne remet plus rien) et changée au moins une fois par an.
fn controler_cle_accuses(r: &Racines) -> Vec<Constat> {
    let f = facteur::fichier_cle(r);
    let Ok(meta) = std::fs::symlink_metadata(&f) else {
        return vec![constat(
            Niveau::Info,
            "cle_accuses",
            format!("{} absente : facteur pas encore préparé (plisur-admin facteur preparer)", f.display()),
        )];
    };
    let cle = match plisur_facteur::cle::lire(&f) {
        Ok(c) => c,
        Err(e) => return vec![constat(Niveau::Critique, "cle_accuses", e.to_string())],
    };
    let annoncee = facteur::lire_cle_publique(&facteur::fichier_cle_publique(r)).ok().map(|p| p == cle.publique());
    let age_jours = meta
        .modified()
        .ok()
        .and_then(|m| std::time::SystemTime::now().duration_since(m).ok())
        .map(|d| d.as_secs() / 86_400);
    evaluer_cle_accuses(cle.hybride(), annoncee, age_jours)
}

/// `annoncee` : `None` si `cle_accuses.pub` manque ou ne se lit pas, sinon si elle est bien la partie publique de la clé.
fn evaluer_cle_accuses(hybride: bool, annoncee: Option<bool>, age_jours: Option<u64>) -> Vec<Constat> {
    let mut c = Vec::new();
    match annoncee {
        Some(true) => {}
        Some(false) => c.push(constat(
            Niveau::Critique,
            "cle_accuses",
            "cle_accuses.pub n'est pas la partie publique de la clé : le facteur ne remet plus rien ; \
             plisur-admin facteur preparer la réécrit",
        )),
        None => c.push(constat(
            Niveau::Avertissement,
            "cle_accuses",
            "cle_accuses.pub absente ou illisible : accusés invérifiables ; plisur-admin facteur preparer la réécrit",
        )),
    }
    if !hybride {
        c.push(constat(
            Niveau::Avertissement,
            "cle_accuses",
            "clé des accusés d'avant le 22/12 (Ed25519 seule) : passez à la clé hybride, plisur-admin facteur rotation",
        ));
    }
    if let Some(j) = age_jours.filter(|j| *j > 365) {
        c.push(constat(
            Niveau::Avertissement,
            "cle_accuses",
            format!("clé des accusés vieille de {j} jours : changez-la chaque année, plisur-admin facteur rotation"),
        ));
    }
    if c.is_empty() {
        c.push(constat(
            Niveau::Ok,
            "cle_accuses",
            "clé des accusés hybride, Ed25519 + ML-DSA-65, accordée à sa partie publique",
        ));
    }
    c
}

/// Contrôle de l'heure (doc 19 § 3) : plausible, sans recul depuis la dernière remise, synchronisée.
/// Jamais critique : une heure fausse ne ferme pas le service.
fn controler_horloge(bilan: &facteur::BilanJournal) -> Vec<Constat> {
    let maintenant =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    horloge::evaluer(maintenant, bilan.dernier, &bilan.reculs, &lire_synchro())
        .into_iter()
        .map(|(n, d)| constat(n, "horloge", d))
        .collect()
}

/// État de synchronisation de l'horloge : chrony s'il répond (il donne l'écart), sinon `timedatectl` sous systemd.
fn lire_synchro() -> horloge::Synchro {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    if chronyc_utilisable(Path::new("/sys/fs/selinux/enforce").exists(), &status)
        && let Some(s) = commande("chronyc", &["-n", "tracking"])
            .ok()
            .filter(|(ok, _)| *ok)
            .and_then(|(_, sortie)| horloge::lire_chrony(&sortie))
    {
        return s;
    }
    if Path::new("/run/systemd/system").exists() {
        match commande("timedatectl", &["show", "--property=NTPSynchronized", "--value"]) {
            Ok((true, s)) if s.trim() == "yes" => return horloge::Synchro::Oui { source: "timedatectl", ecart: None },
            Ok((true, s)) if s.trim() == "no" => return horloge::Synchro::Non { source: "timedatectl" },
            _ => {}
        }
    }
    horloge::Synchro::Inconnue
}

/// `chronyc` a son propre domaine SELinux (`chronyc_t`). Sous `NoNewPrivileges` (le service durci de `verifier`), le
/// noyau refuse cette transition : `chronyc` tourne alors dans le domaine du service, `chronyd` ne peut pas lui
/// répondre, et chaque essai laisse des refus au journal d'audit (constat C15, Fedora 44). Là, seul `timedatectl` est
/// interrogé ; lancé à la main par un administrateur, `verifier` garde l'écart mesuré par chrony. `selinux` : SELinux
/// est chargé (en mode strict ou permissif : un refus permis s'inscrit aussi) ; `status` : `/proc/self/status`.
pub fn chronyc_utilisable(selinux: bool, status: &str) -> bool {
    let sans_nouveaux_privileges =
        status.lines().any(|l| l.split_once(':').is_some_and(|(k, v)| k == "NoNewPrivs" && v.trim() == "1"));
    !(selinux && sans_nouveaux_privileges)
}

fn controler_droits(r: &Racines, comptes: &[String], passwd: &str, groupes: &str) -> Vec<Constat> {
    let mut c = Vec::new();
    let mut racines: Vec<PathBuf> = vec![r.config.clone()];
    // `facteur/` et `anciennes/` : une clé publique remplacée ferait passer de faux accusés pour vrais (relecture du
    // 23/12, B7). Ils manquent tant que le facteur n'est pas préparé ou qu'aucune rotation n'a eu lieu.
    let anciennes = facteur::dossier_anciennes(r);
    let facultatifs = [r.config.join("facteur"), facteur::fichier_cle_publique(r), anciennes.clone()];
    racines.extend(facultatifs.into_iter().filter(|p| std::fs::symlink_metadata(p).is_ok()));
    if let Ok(entrees) = std::fs::read_dir(&anciennes) {
        racines.extend(entrees.flatten().map(|e| e.path()));
    }
    for sous in ["cles", "comptes", "destinataires", "relations"] {
        let d = r.config.join(sous);
        racines.push(d.clone());
        if let Ok(entrees) = std::fs::read_dir(&d) {
            let mut fichiers: Vec<PathBuf> = entrees.flatten().map(|e| e.path()).collect();
            fichiers.sort();
            racines.extend(fichiers);
        }
    }
    for f in ["revoques.txt", "fermeture.txt", "conservation.txt", "derogation.txt"] {
        let p = r.config.join(f);
        if std::fs::symlink_metadata(&p).is_ok() {
            racines.push(p);
        }
    }
    if let Some(parent) = r.comptes.parent() {
        racines.push(parent.to_path_buf());
    }
    racines.push(r.comptes.clone());
    racines.push(PathBuf::from(SHELL_PLISUR));
    if std::fs::symlink_metadata(BINAIRE_FACTEUR).is_ok() {
        racines.push(PathBuf::from(BINAIRE_FACTEUR));
    }
    racines.push(PathBuf::from("/etc/ssh/sshd_config"));
    if let Ok(moi) = std::env::current_exe() {
        racines.push(moi);
    }
    let mut ecarts = 0usize;
    for p in &racines {
        let k = droit(p, Attendu::Root);
        if k.niveau != Niveau::Ok {
            ecarts = ecarts.saturating_add(1);
            c.push(k);
        }
    }
    let mut du_facteur = 0usize;
    if let Some(uid) = identifiant(passwd, FACTEUR) {
        let journal = Path::new(facteur::JOURNAL);
        let mut chemins = vec![(facteur::fichier_cle(r), Attendu::ClePrivee(uid))];
        chemins.extend(journal.parent().map(|d| (d.to_path_buf(), Attendu::Facteur(uid))));
        chemins.push((journal.to_path_buf(), Attendu::Facteur(uid)));
        // Absents tant que le facteur n'est pas préparé : dit par les contrôles de la clé et du journal.
        for (p, attendu) in chemins.iter().filter(|(p, _)| std::fs::symlink_metadata(p).is_ok()) {
            du_facteur = du_facteur.saturating_add(1);
            let k = droit(p, *attendu);
            if k.niveau != Niveau::Ok {
                ecarts = ecarts.saturating_add(1);
                c.push(k);
            }
        }
    }
    let facteur = identifiant(groupes, FACTEUR);
    let mut comptes_vus = 0usize;
    for nom in comptes {
        let espace = r.comptes.join(nom);
        let ks = match (identifiant(passwd, nom), facteur) {
            (Some(uid), Some(gid)) => {
                let mut v = vec![droit(&espace, Attendu::Compte(uid, gid))];
                v.extend(BOITES.iter().map(|b| droit(&espace.join(b), Attendu::Boite(uid, gid))));
                // Les boîtes de relation (`sortie/<vers>/`) aussi : sans leur bit setgid, le facteur ne lit plus rien.
                let relations = std::fs::read_dir(espace.join("sortie")).into_iter().flatten().flatten();
                v.extend(
                    relations
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|e| droit(&e.path(), Attendu::Boite(uid, gid))),
                );
                v
            }
            (None, _) => vec![constat(Niveau::Critique, "droits", format!("{nom} : utilisateur introuvable"))],
            (_, None) => vec![constat(Niveau::Critique, "droits", format!("groupe {FACTEUR} introuvable"))],
        };
        comptes_vus = comptes_vus.saturating_add(ks.len());
        for k in ks {
            if k.niveau != Niveau::Ok {
                ecarts = ecarts.saturating_add(1);
                c.push(k);
            }
        }
    }
    if ecarts == 0 {
        c.push(constat(
            Niveau::Ok,
            "droits",
            format!("{} chemins conformes", racines.len().saturating_add(comptes_vus).saturating_add(du_facteur)),
        ));
    }
    c
}

/// Essai réel de l'enfermement des sessions (Landlock puis seccomp, le code même de `plisur-sftp`) dans un processus
/// jetable : `plisur-admin enfermement essayer <dossier>`. Sur un noyau sans Landlock, `plisur-sftp` refuse toute
/// session : on le dit à l'installation et à chaque contrôle, au lieu de le découvrir à la première connexion
/// (doc 19 § 1). Le dossier temporaire est créé et effacé ici : l'enfant, une fois enfermé, ne le peut plus.
pub fn essayer_enfermement() -> Constat {
    // Nom imprévisible, dossier neuf en 0700 : `create` refuse un dossier ou un lien déjà là, qu'un autre utilisateur
    // aurait posé dans /tmp pour faire créer des dossiers par root ailleurs (contre-relecture du 24/12, C7).
    let alea = {
        use std::hash::{BuildHasher as _, Hasher as _};
        std::collections::hash_map::RandomState::new().build_hasher().finish()
    };
    let dossier = std::env::temp_dir().join(format!("plisur-essai-enfermement-{}-{alea:016x}", std::process::id()));
    let mut creation = std::fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut creation, 0o700);
    if let Err(e) = creation.create(&dossier) {
        return constat(
            Niveau::Critique,
            "noyau",
            format!("essai d'enfermement : dossier temporaire impossible ({e})"),
        );
    }
    let resultat = std::env::current_exe()
        .and_then(|moi| Command::new(moi).args(["enfermement", "essayer"]).arg(&dossier).output());
    let _ = std::fs::remove_dir_all(&dossier);
    match resultat {
        Ok(o) => evaluer_enfermement(o.status.success(), &String::from_utf8_lossy(&o.stdout)),
        Err(e) => constat(Niveau::Critique, "noyau", format!("essai d'enfermement impossible à lancer : {e}")),
    }
}

/// Lit la réponse de l'essai d'enfermement : `complet`, `partiel`, ou un refus (ou rien, si le noyau a tué l'enfant).
pub fn evaluer_enfermement(succes: bool, sortie: &str) -> Constat {
    match (succes, sortie.trim()) {
        (true, "complet") => constat(Niveau::Ok, "noyau", "enfermement essayé : Landlock et seccomp appliqués"),
        (true, "partiel") => constat(
            Niveau::Avertissement,
            "noyau",
            "enfermement essayé : Landlock partiel (noyau plus ancien que 6.12) ; seccomp couvre ce que ce noyau ne \
             gère pas (réseau, sockets locales, signaux vers un autre processus, troncature par chemin) ; les sessions \
             restent permises",
        ),
        (_, detail) => constat(
            Niveau::Critique,
            "noyau",
            format!(
                "enfermement impossible, plisur-sftp refusera toute session ({}) : il faut un noyau Linux 5.13 ou plus \
                 récent, avec Landlock actif",
                if detail.is_empty() { "sans réponse" } else { detail }
            ),
        ),
    }
}

/// Manifeste des empreintes des binaires de Plisur, écrit par le paquet (EXG-26, doc 10 § 4).
pub const MANIFESTE_EMPREINTES: &str = "/usr/share/plisur/empreintes.sha256";
/// Taille du manifeste, au plus : au-delà, il est tenu pour illisible.
const TAILLE_MAX_MANIFESTE: u64 = 64 * 1024;

/// Lit le manifeste : une ligne `<SHA-256 en hexadécimal minuscule>  <chemin absolu>` par binaire. Une seule ligne d'une
/// autre forme le rend illisible : rien n'est deviné.
pub fn lire_manifeste_empreintes(texte: &str) -> Option<Vec<(String, PathBuf)>> {
    let mut lignes = Vec::new();
    for l in texte.lines().filter(|l| !l.is_empty()) {
        let (empreinte, chemin) = l.split_once("  ")?;
        let hex = empreinte.len() == 64 && empreinte.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !hex
            || !chemin.starts_with('/')
            || chemin.split('/').any(|p| p == "..")
            || chemin.chars().any(char::is_control)
        {
            return None;
        }
        lignes.push((empreinte.to_owned(), PathBuf::from(chemin)));
    }
    (!lignes.is_empty()).then_some(lignes)
}

/// Compare les empreintes de `empreinte` à celles du manifeste (`None` : pas de manifeste). Un binaire absent, illisible
/// ou modifié, ou un manifeste illisible, est critique : le service se ferme (doc 10 § 4).
pub fn evaluer_integrite(manifeste: Option<&str>, empreinte: impl Fn(&Path) -> Option<String>) -> Vec<Constat> {
    let Some(texte) = manifeste else {
        return vec![constat(
            Niveau::Avertissement,
            "integrite",
            format!(
                "{MANIFESTE_EMPREINTES} absent : Plisur n'a pas été installé par son paquet, l'intégrité de ses binaires \
                 n'est pas contrôlée"
            ),
        )];
    };
    let Some(lignes) = lire_manifeste_empreintes(texte) else {
        return vec![constat(Niveau::Critique, "integrite", format!("{MANIFESTE_EMPREINTES} illisible : modifié ?"))];
    };
    let mut c = Vec::new();
    for (attendue, chemin) in &lignes {
        match empreinte(chemin) {
            Some(e) if e == *attendue => {}
            Some(_) => c.push(constat(
                Niveau::Critique,
                "integrite",
                format!(
                    "{} modifié : son empreinte SHA-256 n'est plus celle de la version installée",
                    chemin.display()
                ),
            )),
            None => c.push(constat(Niveau::Critique, "integrite", format!("{} absent ou illisible", chemin.display()))),
        }
    }
    if c.is_empty() {
        c.push(constat(
            Niveau::Ok,
            "integrite",
            format!("{} binaires conformes au manifeste de la version installée (SHA-256)", lignes.len()),
        ));
    }
    c
}

/// L'empreinte SHA-256 d'un fichier, en hexadécimal minuscule, lue par morceaux.
fn empreinte_fichier(chemin: &Path) -> Option<String> {
    use sha2::Digest as _;
    use std::fmt::Write as _;
    use std::io::Read as _;
    let mut f = std::fs::File::open(chemin).ok()?;
    let mut h = sha2::Sha256::new();
    let mut tampon = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut tampon).ok()?;
        if n == 0 {
            break;
        }
        h.update(tampon.get(..n)?);
    }
    let mut s = String::with_capacity(64);
    for o in h.finalize() {
        let _ = write!(s, "{o:02x}");
    }
    Some(s)
}

fn lire_manifeste() -> Option<String> {
    let m = std::fs::symlink_metadata(MANIFESTE_EMPREINTES).ok()?;
    if !m.is_file() || m.len() > TAILLE_MAX_MANIFESTE {
        // Un lien ou un fichier démesuré : présent, mais illisible.
        return Some(String::new());
    }
    Some(std::fs::read_to_string(MANIFESTE_EMPREINTES).unwrap_or_default())
}

/// Contrôle 4, intégrité des binaires (EXG-26). Une mise à jour du paquet remplace binaires et manifeste en quelques instants :
/// un écart vu pendant ce temps n'est pas une modification. Un second regard, cinq secondes plus tard, tranche.
fn controler_integrite() -> Vec<Constat> {
    let c = evaluer_integrite(lire_manifeste().as_deref(), empreinte_fichier);
    if !c.iter().any(|x| x.niveau == Niveau::Critique) {
        return c;
    }
    std::thread::sleep(std::time::Duration::from_secs(5));
    evaluer_integrite(lire_manifeste().as_deref(), empreinte_fichier)
}

fn controler_noyau() -> Vec<Constat> {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let seccomp = status.lines().any(|l| l.starts_with("Seccomp:"));
    let landlock = essayer_enfermement();
    vec![
        landlock,
        if seccomp {
            constat(Niveau::Ok, "noyau", "seccomp disponible")
        } else {
            constat(Niveau::Avertissement, "noyau", "seccomp absent")
        },
    ]
}

fn controler_disque(r: &Racines) -> Constat {
    let chemin = r.comptes.display().to_string();
    match commande("df", &["-Pk", &chemin]) {
        Ok((true, sortie)) => {
            let libre = sortie
                .lines()
                .nth(1)
                .and_then(|l| l.split_ascii_whitespace().nth(3))
                .and_then(|v| v.parse::<u64>().ok());
            match libre {
                Some(k) if k < 1024 * 1024 => {
                    constat(Niveau::Avertissement, "disque", format!("{} Mio libres sous {chemin}", k / 1024))
                }
                Some(k) => constat(Niveau::Ok, "disque", format!("{} Gio libres sous {chemin}", k / (1024 * 1024))),
                None => constat(Niveau::Avertissement, "disque", "espace libre illisible"),
            }
        }
        _ => constat(Niveau::Avertissement, "disque", "df a échoué"),
    }
}

/// Contrôle 8 : un compte dont les fichiers en attente dépassent quatre cinquièmes de son plafond (EXG-16) sera bientôt
/// refusé (à l'envoi) ou ne recevra plus rien (à la réception) : averti avant.
fn controler_plafonds(r: &Racines) -> Vec<Constat> {
    let mut c = Vec::new();
    for (nom, p) in compte::lister(r).unwrap_or_default() {
        let (sortie, entree) = compte::attente(r, &nom);
        for (octets, ou) in [(sortie, "à l'envoi"), (entree, "à la réception")] {
            if octets > (p.quota / 5).saturating_mul(4) {
                c.push(constat(
                    Niveau::Avertissement,
                    "plafond",
                    format!("{nom} : {octets} octets attendent {ou}, plafond {} (plisur-admin compte quota)", p.quota),
                ));
            }
        }
    }
    c
}

/// Tous les contrôles disponibles à ce lot, dans l'ordre du doc 10 § 4.
pub fn controler(r: &Racines) -> Vec<Constat> {
    let ferme = r.config.join("fermeture.txt").exists();
    let comptes: Vec<String> = compte::lister(r).map(|l| l.into_iter().map(|(n, _)| n).collect()).unwrap_or_default();
    let revoques =
        ssh::lire_revoques(std::fs::read_to_string(r.config.join("revoques.txt")).ok().as_deref()).unwrap_or_default();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let shadow = std::fs::read_to_string("/etc/shadow").unwrap_or_default();
    let groupes = std::fs::read_to_string("/etc/group").unwrap_or_default();
    let mut c = Vec::new();
    // 1. configuration effective d'OpenSSH
    match commande("sshd", &["-T"]) {
        Ok((true, global)) => {
            let temoin = comptes.iter().find(|n| !revoques.contains(n));
            let par_compte = temoin.and_then(|n| {
                let spec = format!("user={n},host=plisur-verifier,addr=127.0.0.1");
                commande("sshd", &["-T", "-C", &spec]).ok().filter(|(ok, _)| *ok).map(|(_, s)| (n.as_str(), s))
            });
            c.extend(evaluer_sshd(&global, par_compte.as_ref().map(|(n, s)| (*n, s.as_str())), ferme));
        }
        Ok((false, sortie)) => {
            c.push(constat(Niveau::Critique, "openssh", format!("sshd -T refuse la configuration : {}", sortie.trim())))
        }
        Err(e) => c.push(constat(Niveau::Critique, "openssh", e.to_string())),
    }
    // 1 bis. certificats de courte durée (EXG-24), s'ils sont en service : un fichier des révocations absent ferait
    // refuser toute clé, une autorité modifiable par un autre que root laisserait entrer n'importe qui.
    if crate::autorite::active(r) {
        let p = crate::autorite::problemes(r);
        if p.is_empty() {
            let n = crate::autorite::nombre_de_revocations(r);
            c.push(constat(
                Niveau::Ok,
                "openssh",
                format!("autorité des certificats en place, {n} clé(s) révoquée(s)"),
            ));
        } else {
            c.extend(p.into_iter().map(|e| constat(Niveau::Critique, "openssh", e)));
        }
    }
    // 2. version d'OpenSSH
    match commande("sshd", &["-V"]) {
        Ok((_, sortie)) => c.push(evaluer_version(&sortie)),
        Err(e) => c.push(constat(Niveau::Critique, "version", e.to_string())),
    }
    c.push(constat(Niveau::Info, "version", "liste des failles connues : livrée avec le paquet (phase 2)"));
    // 2 bis. environnement comparé aux versions essayées (doc 19 § 7)
    c.extend(controler_versions());
    // 3. droits et propriétaires
    c.extend(controler_droits(r, &comptes, &passwd, &groupes));
    // 4. intégrité des binaires
    c.extend(controler_integrite());
    // 5. noyau
    c.extend(controler_noyau());
    // 6 et 7. témoin et journal
    c.push(crate::temoin::controler(&r.comptes, &[Path::new("/tmp"), Path::new("/var/tmp")]));
    let (journal, bilan) = controler_journal(r);
    c.extend(journal);
    c.extend(controler_cle_accuses(r));
    // 7 bis. heure du serveur
    c.extend(controler_horloge(&bilan));
    // 7 ter. dérogation D9
    c.extend(controler_derogation(r, ferme));
    // 8. comptes et disque
    c.extend(evaluer_comptes(&passwd, &shadow, &comptes));
    if let Some(g) = reglages_actuels(r).ok().and_then(|g| g.groupe_admin) {
        c.extend(evaluer_administrateurs(&g, &passwd, &groupes, &shadow));
    }
    c.push(controler_disque(r));
    c.extend(controler_plafonds(r));
    // 8 bis. durées de conservation
    c.extend(controler_conservation(r));
    if ferme {
        c.push(constat(
            Niveau::Critique,
            "fermeture",
            "service fermé au groupe Plisur (voir fermeture.txt) : rouvrir avec plisur-admin rouvrir",
        ));
    }
    c
}

// ------------------------------------------------------------------ installer, fermer, rouvrir

const SSHD_CONFIG: &str = "/etc/ssh/sshd_config";

/// Réglages actuels : port et groupe d'administration relus dans `sshd_config`, révoqués et fermeture dans `/etc/plisur`.
pub fn reglages_actuels(r: &Racines) -> Result<ReglagesSsh, Erreur> {
    let (port, groupe_admin) = ssh::lire_reglages(&std::fs::read_to_string(SSHD_CONFIG).unwrap_or_default());
    let revoques = ssh::lire_revoques(std::fs::read_to_string(r.config.join("revoques.txt")).ok().as_deref())?;
    Ok(ReglagesSsh {
        port,
        groupe_admin,
        revoques,
        ferme: r.config.join("fermeture.txt").exists(),
        autorite: crate::autorite::active(r),
    })
}

/// Nom du service OpenSSH : `ssh` sous Debian et Ubuntu, `sshd` sous Fedora et RHEL (doc 19 § 6).
fn unite_openssh() -> &'static str {
    unite_openssh_selon(|p| Path::new(p).exists())
}

/// Le choix lui-même, séparé pour l'essayer sans système réel : `ssh` dès qu'une unité de ce nom existe.
fn unite_openssh_selon(existe: impl Fn(&str) -> bool) -> &'static str {
    let debian =
        ["/lib/systemd/system/ssh.service", "/usr/lib/systemd/system/ssh.service", "/etc/systemd/system/ssh.service"];
    if debian.iter().any(|p| existe(p)) { "ssh" } else { "sshd" }
}

/// Recharge OpenSSH : systemd s'il est là, sinon SIGHUP au processus maître (`/run/sshd.pid`).
fn recharger() -> Result<String, Erreur> {
    if Path::new("/run/systemd/system").exists() {
        let unite = unite_openssh();
        return match commande("systemctl", &["reload", unite])? {
            (true, _) => Ok(format!("OpenSSH rechargé (systemctl reload {unite})")),
            (false, s) => Err(Erreur::new(format!("systemctl reload {unite} : {}", s.trim()))),
        };
    }
    match std::fs::read_to_string("/run/sshd.pid") {
        Ok(pid) if pid.trim().chars().all(|c| c.is_ascii_digit()) && !pid.trim().is_empty() => {
            match commande("kill", &["-HUP", pid.trim()])? {
                (true, _) => Ok(format!("OpenSSH rechargé (SIGHUP au processus {})", pid.trim())),
                (false, s) => Err(Erreur::new(format!("kill -HUP : {}", s.trim()))),
            }
        }
        _ => Ok("OpenSSH ne tourne pas : configuration prise au prochain démarrage".into()),
    }
}

/// Le fichier d'essai de `sshd -t` est à nous (nom fixe, dans `/etc/ssh`, qui n'appartient qu'à root) : un reste d'une
/// installation interrompue est effacé, sans quoi toutes les installations suivantes, fermeture comprise, échoueraient
/// (relecture par IA du 23/12, M1). Un lien ou un dossier à ce nom n'est pas le nôtre : refusé.
fn effacer_ancien_essai(essai: &Path) -> Result<(), Erreur> {
    match std::fs::symlink_metadata(essai) {
        Err(_) => Ok(()),
        Ok(m) if m.is_file() => {
            std::fs::remove_file(essai).map_err(|e| Erreur::new(format!("{} : {e}", essai.display())))
        }
        Ok(_) => Err(Erreur::new(format!("{} n'est pas un fichier ordinaire : à examiner", essai.display()))),
    }
}

/// Écrit la configuration d'OpenSSH après l'avoir fait valider par `sshd -t`, puis recharge OpenSSH.
pub fn installer(reglages: &ReglagesSsh) -> Result<Vec<String>, Erreur> {
    let texte = ssh::configuration(reglages)?;
    let essai = Path::new("/etc/ssh/.sshd_config.plisur");
    effacer_ancien_essai(essai)?;
    ecrire_nouveau(essai, &texte, 0o644)?;
    let chemin = essai.display().to_string();
    match commande("sshd", &["-t", "-f", &chemin])? {
        (true, _) => {}
        (false, s) => {
            let _ = std::fs::remove_file(essai);
            return Err(Erreur::new(format!(
                "sshd -t refuse la configuration générée, rien n'est changé : {}",
                s.trim()
            )));
        }
    }
    std::fs::rename(essai, SSHD_CONFIG).map_err(|e| Erreur::new(format!("{SSHD_CONFIG} : {e}")))?;
    Ok(vec![format!("{SSHD_CONFIG} écrit et validé par sshd -t"), recharger()?])
}

/// Installe la configuration principale puis, si la dérogation D9 est déclarée, celle de son instance avec les mêmes
/// réglages (fermeture et révocations comprises), et recharge les deux. Utilisée partout où la configuration change.
pub fn installer_tout(r: &Racines, reglages: &ReglagesSsh) -> Result<Vec<String>, Erreur> {
    let mut fait = installer(reglages)?;
    if let Some(port) = derogation::lire(r)? {
        fait.extend(installer_derogation(reglages, port)?);
    }
    Ok(fait)
}

/// Écrit la configuration de l'instance de la dérogation après `sshd -t`, puis la recharge si elle tourne.
pub fn installer_derogation(reglages: &ReglagesSsh, port: u16) -> Result<Vec<String>, Erreur> {
    let texte = ssh::configuration_derogation(reglages, port)?;
    let essai = Path::new("/etc/ssh/.sshd_config_plisur_compat.plisur");
    effacer_ancien_essai(essai)?;
    crate::systeme::ecrire_remplacer(Path::new(ssh::BANNIERE_DEROGATION), ssh::TEXTE_BANNIERE, 0o644)?;
    ecrire_nouveau(essai, &texte, 0o644)?;
    let chemin = essai.display().to_string();
    if let (false, s) = commande("sshd", &["-t", "-f", &chemin])? {
        let _ = std::fs::remove_file(essai);
        return Err(Erreur::new(format!(
            "sshd -t refuse la configuration de la dérogation, rien n'est changé : {}",
            s.trim()
        )));
    }
    std::fs::rename(essai, SSHD_CONFIG_DEROGATION)
        .map_err(|e| Erreur::new(format!("{SSHD_CONFIG_DEROGATION} : {e}")))?;
    Ok(vec![format!("{SSHD_CONFIG_DEROGATION} écrit et validé par sshd -t (port {port})"), recharger_derogation()?])
}

/// Processus maître de l'instance de la dérogation, s'il tourne (fichier de PID et processus vivant).
fn pid_derogation() -> Option<String> {
    let pid = std::fs::read_to_string(PID_DEROGATION).ok()?.trim().to_owned();
    (!pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) && Path::new(&format!("/proc/{pid}")).exists())
        .then_some(pid)
}

fn sous_systemd() -> bool {
    Path::new("/run/systemd/system").exists()
}

/// Recharge l'instance de la dérogation si elle tourne : systemd, sinon SIGHUP à son processus maître.
fn recharger_derogation() -> Result<String, Erreur> {
    let unite = derogation::UNITE;
    if sous_systemd() {
        if let Ok((true, _)) = commande("systemctl", &["is-active", "--quiet", unite]) {
            return match commande("systemctl", &["reload", unite])? {
                (true, _) => Ok(format!("instance de la dérogation rechargée (systemctl reload {unite})")),
                (false, s) => Err(Erreur::new(format!("systemctl reload {unite} : {}", s.trim()))),
            };
        }
        return Ok(format!("instance de la dérogation arrêtée : rien à recharger ({unite})"));
    }
    match pid_derogation() {
        Some(pid) => match commande("kill", &["-HUP", &pid])? {
            (true, _) => Ok(format!("instance de la dérogation rechargée (SIGHUP au processus {pid})")),
            (false, s) => Err(Erreur::new(format!("kill -HUP {pid} : {}", s.trim()))),
        },
        None => Ok("instance de la dérogation arrêtée : rien à recharger".into()),
    }
}

/// Démarre l'instance de la dérogation : par systemd s'il est là et l'unité installée ; sinon, dit quoi lancer.
pub fn demarrer_derogation() -> Result<String, Erreur> {
    let unite = derogation::UNITE;
    if sous_systemd() && Path::new(&format!("/usr/lib/systemd/system/{unite}")).exists() {
        return match commande("systemctl", &["enable", "--now", unite])? {
            (true, _) => Ok(format!("OK       instance de la dérogation démarrée (systemctl enable --now {unite})")),
            (false, s) => Err(Erreur::new(format!("systemctl enable --now {unite} : {}", s.trim()))),
        };
    }
    Ok(format!("INFO     sans systemd : lancer /usr/sbin/sshd -f {SSHD_CONFIG_DEROGATION}, et au démarrage du serveur"))
}

/// Arrête l'instance de la dérogation : systemd, sinon SIGTERM à son processus maître.
pub fn arreter_derogation() -> Result<String, Erreur> {
    let unite = derogation::UNITE;
    if sous_systemd() {
        return match commande("systemctl", &["disable", "--now", unite])? {
            (true, _) => Ok(format!("instance de la dérogation arrêtée et désactivée ({unite})")),
            (false, s) => Ok(format!("{unite} : {}", s.trim())),
        };
    }
    match pid_derogation() {
        Some(pid) => match commande("kill", &["-TERM", &pid])? {
            (true, _) => Ok(format!("instance de la dérogation arrêtée (processus {pid})")),
            (false, s) => Err(Erreur::new(format!("kill -TERM {pid} : {}", s.trim()))),
        },
        None => Ok("instance de la dérogation déjà arrêtée".into()),
    }
}

/// Date UTC pour un nom de fichier (`2026-12-22T10-00-00Z`).
pub fn date_pour_nom() -> String {
    commande("date", &["-u", "+%Y-%m-%dT%H-%M-%SZ"]).map(|(_, s)| s.trim().to_owned()).unwrap_or_default()
}

/// Contrôle de la dérogation D9 : déclarée, son instance doit être réglée comme prévu (sinon critique : elle laisserait
/// entrer sans post-quantique d'autres comptes que ceux autorisés) ; non déclarée, aucune instance ne doit tourner.
fn controler_derogation(r: &Racines, ferme: bool) -> Vec<Constat> {
    let port = match derogation::lire(r) {
        Ok(p) => p,
        Err(e) => return vec![constat(Niveau::Critique, "derogation", e.to_string())],
    };
    let Some(port) = port else {
        return match pid_derogation() {
            Some(pid) => vec![constat(
                Niveau::Critique,
                "derogation",
                format!("une instance de la dérogation tourne (processus {pid}) sans dérogation déclarée"),
            )],
            None => vec![constat(Niveau::Ok, "derogation", "dérogation D9 inactive : post-quantique pour tous")],
        };
    };
    let membres = crate::systeme::membres_de(&std::fs::read_to_string("/etc/group").unwrap_or_default(), GROUPE_COMPAT);
    let global = match commande("sshd", &["-T", "-f", SSHD_CONFIG_DEROGATION]) {
        Ok((true, s)) => s,
        Ok((false, s)) => {
            let detail = format!("sshd -T refuse {SSHD_CONFIG_DEROGATION} : {}", s.trim());
            return vec![constat(Niveau::Critique, "derogation", detail)];
        }
        Err(e) => return vec![constat(Niveau::Critique, "derogation", e.to_string())],
    };
    let par_compte = membres.first().and_then(|n| {
        let spec = format!("user={n},host=plisur-verifier,addr=127.0.0.1");
        commande("sshd", &["-T", "-f", SSHD_CONFIG_DEROGATION, "-C", &spec]).ok().filter(|(ok, _)| *ok).map(|(_, s)| s)
    });
    evaluer_derogation(port, &global, par_compte.as_deref(), ferme, membres.len())
}

/// Le jugement lui-même, sur les sorties de `sshd -T` (essayé sans système réel).
fn evaluer_derogation(port: u16, global: &str, par_compte: Option<&str>, ferme: bool, comptes: usize) -> Vec<Constat> {
    let mut c = vec![constat(
        Niveau::Avertissement,
        "derogation",
        format!(
            "dérogation D9 active : port {port}, {comptes} compte(s) autorisé(s) sans post-quantique (groupe \
             {GROUPE_COMPAT}) ; leurs dépôts sont marqués « transport classique »"
        ),
    )];
    let attendu = [
        ("port", port.to_string()),
        ("allowgroups", GROUPE_COMPAT.to_owned()),
        ("kexalgorithms", ECHANGES_DE_CLES_DEROGATION.to_owned()),
        ("setenv", "PLISUR_TRANSPORT=classique".to_owned()),
        ("banner", ssh::BANNIERE_DEROGATION.to_owned()),
        ("passwordauthentication", "no".to_owned()),
        ("permitrootlogin", "no".to_owned()),
    ];
    let mut ecarts = Vec::new();
    for (cle, valeur) in &attendu {
        let lu = valeur_sshd(global, cle).unwrap_or("(absent)");
        if lu != valeur {
            ecarts.push(format!("{cle} {lu} (attendu : {valeur})"));
        }
    }
    if let Some(s) = par_compte {
        let refuse = valeur_sshd(s, "refuseconnection").unwrap_or("no");
        let voulu = if ferme { "yes" } else { "no" };
        if refuse != voulu {
            ecarts.push(format!("refuseconnection {refuse} pour un compte autorisé (attendu : {voulu})"));
        }
        if valeur_sshd(s, "forcecommand") != Some(plisur_serveur::COMMANDE_FORCEE) {
            ecarts.push("forcecommand absent pour un compte autorisé".into());
        }
    }
    if ecarts.is_empty() {
        let detail = format!("instance de la dérogation réglée comme prévu ({SSHD_CONFIG_DEROGATION})");
        c.push(constat(Niveau::Ok, "derogation", detail));
    } else {
        c.extend(ecarts.into_iter().map(|e| constat(Niveau::Critique, "derogation", e)));
    }
    c
}
/// Minuteur de l'autocontrôle, installé par le paquet Debian (`paquet/systemd`).
const MINUTEUR_VERIFIER: &str = "/usr/lib/systemd/system/plisur-verifier.timer";

/// Posé par `conteneur/demarrage.sh` (le PID de sa boucle) : en conteneur, c'est lui qui lance l'autocontrôle chaque heure.
const DEMARRAGE_CONTENEUR: &str = "/run/plisur/demarrage_conteneur";

/// L'autocontrôle tourne déjà par la boucle de `demarrage.sh` : son fichier est là et son processus est vivant.
fn boucle_du_conteneur() -> bool {
    std::fs::read_to_string(DEMARRAGE_CONTENEUR)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .is_some_and(|pid| Path::new(&format!("/proc/{pid}")).is_dir())
}

/// Binaire du facteur installé par le paquet : contrôlé comme les autres (à root, non modifiable).
const BINAIRE_FACTEUR: &str = "/usr/libexec/plisur/plisur-facteur";

/// Active l'autocontrôle horaire une fois la configuration d'OpenSSH installée par `ssh installer`. Le paquet ne le
/// fait pas lui-même : avant, `verifier` jugerait la configuration d'origine du serveur et fermerait le service. Appelée
/// seulement par la commande `ssh installer`, jamais par une fermeture.
pub fn activer_autocontrole() -> Result<String, Erreur> {
    if !Path::new("/run/systemd/system").is_dir() {
        if boucle_du_conteneur() {
            return Ok("INFO     conteneur : demarrage.sh lance déjà plisur-admin verifier chaque heure".into());
        }
        return Ok("INFO     systemd absent : lancez plisur-admin verifier au démarrage, puis chaque heure".into());
    }
    if std::fs::symlink_metadata(MINUTEUR_VERIFIER).is_err() {
        return Ok(format!(
            "INFO     {MINUTEUR_VERIFIER} absent (Plisur installé hors paquet) : lancez plisur-admin verifier chaque heure"
        ));
    }
    match commande("systemctl", &["enable", "--now", "plisur-verifier.timer"])? {
        (true, _) => Ok("OK       autocontrôle horaire activé (plisur-verifier.timer)".into()),
        (false, s) => Err(Erreur::new(format!("systemctl enable --now plisur-verifier.timer : {}", s.trim()))),
    }
}

/// Coupe les sessions ouvertes de ces comptes (`pkill`) : une session en cours ne repasse pas par OpenSSH, elle
/// survivrait à une révocation ou à une fermeture. `true` s'il y en avait.
pub fn couper_sessions(compte: &str) -> Result<bool, Erreur> {
    let sortie = std::process::Command::new("pkill")
        .args(["-TERM", "-u", compte])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .output();
    match sortie.map(|s| s.status.code()) {
        Ok(Some(0)) => Ok(true),
        Ok(Some(1)) => Ok(false),
        Ok(code) => Err(Erreur::new(format!("sessions ouvertes de {compte} non coupées (pkill : {code:?})"))),
        Err(e) => Err(Erreur::new(format!("sessions ouvertes de {compte} non coupées : {e}"))),
    }
}

/// Ferme le service au groupe Plisur : raisons et date dans `fermeture.txt`, configuration trouvée gardée,
/// configuration fermée installée. N'efface ni ne répare rien d'autre. Si les raisons ne peuvent pas être écrites (disque
/// plein), le service est fermé quand même, et le bilan le dit.
pub fn fermer(r: &Racines, critiques: &[&Constat]) -> Result<Vec<String>, Erreur> {
    let date = commande("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).map(|(_, s)| s.trim().to_owned()).unwrap_or_default();
    let mut texte = format!("# Service Plisur fermé par plisur-admin verifier le {date}\n");
    for c in critiques {
        texte.push_str(&format!("{c}\n"));
    }
    let fermeture = r.config.join("fermeture.txt");
    let mut fait = vec![match crate::systeme::ecrire_remplacer(&fermeture, &texte, 0o600) {
        Ok(()) => format!("raisons écrites dans {}", fermeture.display()),
        Err(e) => {
            format!("raisons NON écrites ({e}) : elles sont dans la sortie de verifier ; service fermé quand même")
        }
    }];
    if let Ok(trouvee) = std::fs::read_to_string(SSHD_CONFIG) {
        let copie = r.config.join(format!("sshd_config.au_{}", date.replace(':', "-")));
        if ecrire_nouveau(&copie, &trouvee, 0o600).is_ok() {
            fait.push(format!("configuration trouvée gardée dans {}", copie.display()));
        }
    }
    let mut reglages = reglages_actuels(r)?;
    reglages.ferme = true;
    let installation = installer_tout(r, &reglages);
    // Les sessions déjà ouvertes continueraient à déposer et à lire : coupées, même si l'installation a échoué.
    for (compte, _) in crate::compte::lister(r).unwrap_or_default() {
        match couper_sessions(&compte) {
            Ok(true) => fait.push(format!("sessions ouvertes de {compte} coupées")),
            Ok(false) => {}
            Err(e) => fait.push(e.to_string()),
        }
    }
    fait.extend(installation?);
    Ok(fait)
}

/// Rouvre le service, seulement si plus rien de critique n'est constaté (hors la fermeture elle-même).
pub fn rouvrir(r: &Racines) -> Result<Vec<String>, Erreur> {
    let restants: Vec<String> = controler(r)
        .into_iter()
        .filter(|c| c.niveau == Niveau::Critique && c.controle != "fermeture")
        .map(|c| c.to_string())
        .collect();
    if !restants.is_empty() {
        return Err(Erreur::new(format!("toujours critique, le service reste fermé :\n{}", restants.join("\n"))));
    }
    let fermeture = r.config.join("fermeture.txt");
    let date = commande("date", &["-u", "+%Y-%m-%dT%H-%M-%SZ"]).map(|(_, s)| s.trim().to_owned()).unwrap_or_default();
    let archive = r.config.join(format!("fermeture.levee_{date}.txt"));
    std::fs::rename(&fermeture, &archive).map_err(|e| Erreur::new(format!("{} : {e}", fermeture.display())))?;
    let mut reglages = reglages_actuels(r)?;
    reglages.ferme = false;
    let mut fait = vec![format!("fermeture levée, raisons gardées dans {}", archive.display())];
    fait.extend(installer_tout(r, &reglages)?);
    Ok(fait)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// EXG-26 : un binaire modifié d'un octet est détecté ; un manifeste retouché aussi.
    #[test]
    fn binaire_modifie_d_un_octet_detecte() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("plisur-sftp"), d.path().join("plisur-facteur"));
        std::fs::write(&a, b"programme a").unwrap();
        std::fs::write(&b, b"programme b").unwrap();
        let manifeste = format!(
            "{}  {}\n{}  {}\n",
            empreinte_fichier(&a).unwrap(),
            a.display(),
            empreinte_fichier(&b).unwrap(),
            b.display()
        );
        let niveaux = |c: &[Constat]| c.iter().map(|x| x.niveau).collect::<Vec<_>>();
        let ok = evaluer_integrite(Some(&manifeste), empreinte_fichier);
        assert_eq!(niveaux(&ok), [Niveau::Ok], "{ok:?}");
        assert!(ok[0].detail.starts_with("2 binaires conformes"));
        std::fs::write(&b, b"programme c").unwrap();
        let modifie = evaluer_integrite(Some(&manifeste), empreinte_fichier);
        assert_eq!(niveaux(&modifie), [Niveau::Critique]);
        assert!(modifie[0].detail.contains("plisur-facteur modifié"), "{modifie:?}");
        std::fs::remove_file(&a).unwrap();
        assert_eq!(evaluer_integrite(Some(&manifeste), empreinte_fichier).len(), 2, "absent et modifié");
        assert_eq!(niveaux(&evaluer_integrite(None, empreinte_fichier)), [Niveau::Avertissement]);
        for faux in
            ["", "zz  /usr/sbin/x\n", &*manifeste.replace("  /", " /"), &*manifeste.to_uppercase(), "0000  relatif\n"]
        {
            assert_eq!(niveaux(&evaluer_integrite(Some(faux), empreinte_fichier)), [Niveau::Critique], "{faux:?}");
        }
        assert!(lire_manifeste_empreintes(&format!("{}  /usr/../etc/shadow\n", "a".repeat(64))).is_none());
        assert_eq!(empreinte_fichier(Path::new("/nulle/part")), None);
        // L'empreinte de « abc », vecteur connu de SHA-256.
        let c = d.path().join("abc");
        std::fs::write(&c, b"abc").unwrap();
        assert_eq!(empreinte_fichier(&c).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn environnement_compare_aux_versions_essayees() {
        let env = environnement::Environnement { distribution: "debian 13".into(), ..Default::default() };
        let niveaux = |c: Vec<Constat>| c.into_iter().map(|c| c.niveau).collect::<Vec<_>>();
        assert_eq!(niveaux(evaluer_versions(&env, &[])), [Niveau::Ok]);
        let ecarts =
            ["OpenSSH 10.3p1 jamais essayé (essayés : 10.0)".to_owned(), "glibc 2.43 jamais essayé".to_owned()];
        assert_eq!(niveaux(evaluer_versions(&env, &ecarts)), [Niveau::Avertissement, Niveau::Avertissement]);
    }

    #[test]
    fn cle_des_accuses() {
        let niveaux = |c: Vec<Constat>| c.into_iter().map(|c| c.niveau).collect::<Vec<_>>();
        assert_eq!(niveaux(evaluer_cle_accuses(true, Some(true), Some(10))), [Niveau::Ok]);
        assert_eq!(niveaux(evaluer_cle_accuses(true, Some(false), Some(10))), [Niveau::Critique]);
        assert_eq!(niveaux(evaluer_cle_accuses(true, None, None)), [Niveau::Avertissement]);
        assert_eq!(
            niveaux(evaluer_cle_accuses(false, Some(true), Some(400))),
            [Niveau::Avertissement, Niveau::Avertissement]
        );
    }

    #[test]
    fn derogation_jugee_sur_sshd_t() {
        let global = |allow: &str, kex: &str| {
            format!(
                "port 2222\nallowgroups {allow}\nkexalgorithms {kex}\nsetenv PLISUR_TRANSPORT=classique\n\
                 banner /etc/plisur/banniere_derogation.txt\npasswordauthentication no\npermitrootlogin no\n"
            )
        };
        let compte =
            |refuse: &str| format!("refuseconnection {refuse}\nforcecommand {}\n", plisur_serveur::COMMANDE_FORCEE);
        let bon = global(GROUPE_COMPAT, ECHANGES_DE_CLES_DEROGATION);
        let c = evaluer_derogation(2222, &bon, Some(&compte("no")), false, 1);
        assert_eq!(c.iter().map(|c| c.niveau).collect::<Vec<_>>(), [Niveau::Avertissement, Niveau::Ok]);
        assert!(c[0].detail.contains("1 compte(s)"));
        // Ouverte à tous les comptes : critique.
        let large = global("plisur-comptes", ECHANGES_DE_CLES_DEROGATION);
        assert!(evaluer_derogation(2222, &large, None, false, 0).iter().any(|c| c.niveau == Niveau::Critique));
        // Service fermé mais la dérogation laisse entrer : critique.
        let c = evaluer_derogation(2222, &bon, Some(&compte("no")), true, 1);
        assert!(c.iter().any(|c| c.niveau == Niveau::Critique && c.detail.contains("refuseconnection")));
        assert!(
            !evaluer_derogation(2222, &bon, Some(&compte("yes")), true, 1).iter().any(|c| c.niveau == Niveau::Critique)
        );
        // Mauvais port.
        assert!(evaluer_derogation(2223, &bon, None, false, 0).iter().any(|c| c.niveau == Niveau::Critique));
    }

    #[test]
    fn unite_openssh_selon_le_systeme() {
        assert_eq!(unite_openssh_selon(|p| p == "/lib/systemd/system/ssh.service"), "ssh");
        assert_eq!(unite_openssh_selon(|p| p == "/usr/lib/systemd/system/ssh.service"), "ssh");
        assert_eq!(unite_openssh_selon(|p| p == "/usr/lib/systemd/system/sshd.service"), "sshd");
        assert_eq!(unite_openssh_selon(|_| false), "sshd");
    }

    #[test]
    fn chronyc_evite_sous_selinux_sans_nouveaux_privileges() {
        let durci = "Name:\tplisur-admin\nNoNewPrivs:\t1\nSeccomp:\t2\n";
        let libre = "Name:\tplisur-admin\nNoNewPrivs:\t0\n";
        assert!(!chronyc_utilisable(true, durci));
        assert!(chronyc_utilisable(true, libre));
        assert!(chronyc_utilisable(false, durci));
        assert!(chronyc_utilisable(true, ""));
    }

    #[test]
    fn enfermement_essaye() {
        assert!(matches!(evaluer_enfermement(true, "complet\n").niveau, Niveau::Ok));
        assert!(matches!(evaluer_enfermement(true, "partiel").niveau, Niveau::Avertissement));
        let refus = evaluer_enfermement(false, "refus : Landlock, création : non pris en charge");
        assert!(matches!(refus.niveau, Niveau::Critique));
        assert!(refus.detail.contains("5.13") && refus.detail.contains("non pris en charge"));
        assert!(matches!(evaluer_enfermement(false, "").niveau, Niveau::Critique));
        assert!(matches!(evaluer_enfermement(true, "autre chose").niveau, Niveau::Critique));
    }

    const GLOBAL_BON: &str = "port 22\nkexalgorithms mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com\n\
ciphers aes256-gcm@openssh.com\nhostkeyalgorithms ssh-ed25519\n\
pubkeyacceptedalgorithms ssh-ed25519,sk-ssh-ed25519@openssh.com\npasswordauthentication no\n\
kbdinteractiveauthentication no\npermitrootlogin no\npermituserenvironment no\nauthorizedkeysfile none\n\
subsystem sftp internal-sftp\nusepam no\nloglevel VERBOSE\nclientaliveinterval 15\nclientalivecountmax 4\n\
allowgroups plisur-comptes\n";
    const COMPTE_BON: &str = "forcecommand /usr/libexec/plisur/plisur-sftp\nauthorizedkeysfile /etc/plisur/cles/%u\n\
authenticationmethods publickey\ndisableforwarding yes\npermittty no\npermituserrc no\npermittunnel no\nrefuseconnection no\n";

    fn critiques(c: &[Constat]) -> Vec<String> {
        c.iter().filter(|k| k.niveau == Niveau::Critique).map(ToString::to_string).collect()
    }

    #[test]
    fn sshd_conforme() {
        let c = evaluer_sshd(GLOBAL_BON, Some(("dupont", COMPTE_BON)), false);
        assert!(c.iter().all(|k| k.niveau == Niveau::Ok), "{c:?}");
    }

    #[test]
    fn sshd_derives_critiques() {
        for (cle, mauvais) in [
            ("passwordauthentication no", "passwordauthentication yes"),
            ("kexalgorithms mlkem768x25519-sha256,", "kexalgorithms curve25519-sha256,mlkem768x25519-sha256,"),
            ("subsystem sftp internal-sftp", "subsystem sftp /usr/lib/openssh/sftp-server"),
            ("permitrootlogin no", "permitrootlogin prohibit-password"),
        ] {
            let g = GLOBAL_BON.replace(cle, mauvais);
            assert_eq!(critiques(&evaluer_sshd(&g, Some(("dupont", COMPTE_BON)), false)).len(), 1, "{mauvais}");
        }
        let sans_force = COMPTE_BON.replace("forcecommand /usr/libexec/plisur/plisur-sftp\n", "forcecommand none\n");
        assert_eq!(critiques(&evaluer_sshd(GLOBAL_BON, Some(("dupont", &sans_force)), false)).len(), 1);
        // fermé : refuseconnection doit être à yes, sinon la fermeture n'a pas pris
        assert_eq!(critiques(&evaluer_sshd(GLOBAL_BON, Some(("dupont", COMPTE_BON)), true)).len(), 1);
        let ferme = COMPTE_BON.replace("refuseconnection no", "refuseconnection yes");
        assert!(critiques(&evaluer_sshd(GLOBAL_BON, Some(("dupont", &ferme)), true)).is_empty());
    }

    #[test]
    fn versions() {
        assert_eq!(version_openssh("OpenSSH_10.0p2 Debian-7+deb13u4, OpenSSL 3.5.10"), Some((10, 0)));
        assert_eq!(version_openssh("OpenSSH_9.6p1 Ubuntu-3ubuntu13"), Some((9, 6)));
        assert_eq!(evaluer_version("OpenSSH_10.0p2 Debian").niveau, Niveau::Ok);
        assert_eq!(evaluer_version("OpenSSH_9.9p1").niveau, Niveau::Critique);
        assert_eq!(evaluer_version("sshd: illegal option").niveau, Niveau::Critique);
    }

    #[test]
    fn comptes() {
        let passwd = "dupont:x:1001:999::/nonexistent:/usr/libexec/plisur/plisur-sftp\nmartin:x:1002:999::/nonexistent:/bin/bash\n";
        let noms = ["dupont".to_owned(), "martin".to_owned()];
        let ok = evaluer_comptes(passwd, "dupont:*:20000::::::\nmartin:!*:20000::::::\n", &noms);
        assert_eq!(critiques(&ok).len(), 1, "le shell de martin");
        let reactive = evaluer_comptes(passwd, "dupont:$y$j9T$abc:20000::::::\nmartin:!*:20000::::::\n", &noms[..1]);
        assert!(critiques(&reactive)[0].contains("mot de passe réactivé"));
        let vide = evaluer_comptes(passwd, "dupont::20000::::::\n", &noms[..1]);
        assert_eq!(critiques(&vide).len(), 1);
    }

    #[test]
    fn administrateurs_verrouilles_vus() {
        let passwd = "essai:x:1000:1000::/home/essai:/bin/bash\nroot:x:0:0::/root:/bin/bash\nops:x:1001:27::/home/ops:/bin/bash\n";
        let groupes = "sudo:x:27:essai\nessai:x:1000:\n";
        assert_eq!(membres_du_groupe("sudo", passwd, groupes), ["essai", "ops"]);
        assert!(membres_du_groupe("wheel", passwd, groupes).is_empty());
        // cloud-init : « ! » ; passwd -l : « !$y$… » : verrouillés tous les deux.
        let verrou = "essai:!:20000::::::\nops:!$y$j9T$abc:20000::::::\n";
        assert_eq!(
            acces_administrateurs("sudo", passwd, groupes, verrou),
            (Vec::<String>::new(), vec!["essai".to_owned(), "ops".to_owned()])
        );
        let ouverts = "essai:*:20000::::::\nops:$y$j9T$abc:20000::::::\n";
        assert_eq!(acces_administrateurs("sudo", passwd, groupes, ouverts).0, ["essai", "ops"]);
        let c = evaluer_administrateurs("sudo", passwd, groupes, verrou);
        assert_eq!(c.iter().filter(|c| matches!(c.niveau, Niveau::Avertissement)).count(), 3);
        assert!(
            evaluer_administrateurs("sudo", passwd, groupes, ouverts).iter().all(|c| matches!(c.niveau, Niveau::Ok))
        );
        assert!(
            evaluer_administrateurs("wheel", passwd, groupes, ouverts).iter().any(|c| c.detail.contains("console"))
        );
    }

    #[test]
    fn droits() {
        assert_eq!(evaluer_droit("/etc/plisur", false, 0, 0, 0o40755, Attendu::Root).niveau, Niveau::Ok);
        assert_eq!(evaluer_droit("/etc/plisur/cles/x", false, 0, 0, 0o100666, Attendu::Root).niveau, Niveau::Critique);
        assert_eq!(
            evaluer_droit("/etc/plisur/cles/x", false, 1001, 0, 0o100644, Attendu::Root).niveau,
            Niveau::Critique
        );
        assert_eq!(evaluer_droit("/etc/plisur/cles/x", true, 0, 0, 0o120777, Attendu::Root).niveau, Niveau::Critique);
        let espace = |uid, gid, mode| {
            evaluer_droit("/srv/plisur/comptes/d", false, uid, gid, mode, Attendu::Compte(1001, 998)).niveau
        };
        assert_eq!(espace(1001, 998, 0o40710), Niveau::Ok);
        assert_eq!(espace(1001, 998, 0o40700), Niveau::Avertissement, "le facteur ne pourrait pas entrer");
        assert_eq!(espace(1001, 998, 0o40711), Niveau::Critique);
        assert_eq!(espace(1001, 999, 0o40710), Niveau::Critique, "groupe des comptes : tous entreraient");
        assert_eq!(espace(0, 998, 0o40710), Niveau::Critique);
        let boite = |gid, mode| {
            evaluer_droit("/srv/plisur/comptes/d/sortie", false, 1001, gid, mode, Attendu::Boite(1001, 998)).niveau
        };
        assert_eq!(boite(998, 0o42770), Niveau::Ok);
        assert_eq!(boite(998, 0o40770), Niveau::Avertissement, "sans setgid, les dépôts échapperaient au facteur");
        assert_eq!(boite(998, 0o42777), Niveau::Critique);
        assert_eq!(boite(999, 0o42770), Niveau::Critique);
        let cle = |uid, mode| evaluer_droit("cle_accuses", false, uid, 998, mode, Attendu::ClePrivee(998)).niveau;
        assert_eq!(cle(998, 0o100400), Niveau::Ok);
        assert_eq!(cle(998, 0o100440), Niveau::Critique, "le groupe du facteur ne lit pas la clé");
        assert_eq!(cle(1001, 0o100400), Niveau::Critique);
        let journal = |uid, mode| evaluer_droit("journal", false, uid, 998, mode, Attendu::Facteur(998)).niveau;
        assert_eq!(journal(998, 0o40750), Niveau::Ok);
        assert_eq!(journal(998, 0o100640), Niveau::Ok);
        assert_eq!(journal(998, 0o100644), Niveau::Critique, "qui écrit à qui n'est pas public");
        assert_eq!(journal(1001, 0o40750), Niveau::Critique);
    }
}
