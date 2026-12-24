//! Comptes et relations (doc 04 § 5).
//!
//! Un compte, c'est : un utilisateur système (shell `plisur-sftp`, mot de passe `*`, groupe `plisur-comptes`), sa clé
//! SSH dans `cles/<compte>`, son profil dans `comptes/<compte>.txt`, ses clés `age1pq` dans
//! `destinataires/<compte>.txt` s'il reçoit, et son espace `/srv/plisur/comptes/<compte>` (0710, à lui et au groupe du
//! facteur ; boîtes en 2770 ; `plisur-admin migrer` y amène un serveur d'une version précédente). Le profil est
//! écrit en dernier : tant qu'il manque, `plisur-sftp` refuse le compte.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use plisur_stockage::{Configuration, Profil, QUOTA_PAR_DEFAUT, destinataires_depuis_texte, occupation};

use crate::systeme::{
    Systeme, dossier, dossier_et_parents, dossier_nouveau, ecrire_nouveau, ecrire_remplacer, exiger_mode,
};
use crate::{Erreur, FACTEUR, GROUPE_COMPTES, valider_nom};

/// Shell de connexion des comptes (D8) : `plisur-sftp` lui-même.
pub const SHELL_PLISUR: &str = plisur_serveur::COMMANDE_FORCEE;

/// Boîtes de l'espace d'un compte (doc 04 § 5) : à lui et au groupe du facteur, 2770.
pub const BOITES: [&str; 3] = ["sortie", "entree", "accuses"];

fn gid_facteur(sys: &(impl Systeme + ?Sized)) -> Result<u32, Erreur> {
    sys.gid(FACTEUR)?
        .ok_or_else(|| Erreur::new(format!("groupe {FACTEUR} absent : le paquet Plisur est-il installé ?")))
}

/// Taille maximale d'un dépôt par défaut : 10 Gio.
pub const TAILLE_MAX_PAR_DEFAUT: u64 = 10 * 1024 * 1024 * 1024;

/// Emplacements gérés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Racines {
    /// Configuration (`/etc/plisur`).
    pub config: PathBuf,
    /// Espaces des comptes (`/srv/plisur/comptes`).
    pub comptes: PathBuf,
}

impl Racines {
    /// Emplacements du serveur.
    pub fn production() -> Self {
        let c = plisur_serveur::Chemins::production();
        Racines { config: c.config, comptes: c.comptes }
    }

    pub(crate) fn fichier(&self, dossier: &str, compte: &str, extension: &str) -> PathBuf {
        self.config.join(dossier).join(format!("{compte}{extension}"))
    }
}

/// Compte à créer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NouveauCompte {
    /// Nom (voir [`valider_nom`]).
    pub nom: String,
    /// Clé publique SSH, telle que donnée par la personne (une ligne `ssh-ed25519 …`). `None` : certificats seulement
    /// (EXG-24) ; aucune clé n'est posée, seuls les certificats de l'autorité installée ouvrent le compte, et une clé
    /// volée ne sert que jusqu'à l'expiration de son certificat.
    pub cle_ssh: Option<String>,
    /// Le compte reçoit des fichiers.
    pub reception: bool,
    /// Le compte peut déposer des fichiers déjà chiffrés par le client Plisur (mode B).
    pub mode_plisur: bool,
    /// Taille maximale d'un dépôt, en octets.
    pub taille_max_depot: u64,
    /// Plafond de ce qui attend, en octets, à l'envoi et à la réception ; `None` : celui par défaut (EXG-16).
    pub quota: Option<u64>,
    /// Clés `age1pq1…` du compte, s'il reçoit (une par ligne).
    pub destinataires: String,
}

/// Longueur puis contenu (format des chaînes SSH, RFC 4251 § 5).
fn chaine(octets: &[u8]) -> Option<(&[u8], &[u8])> {
    let (longueur, reste) = octets.split_first_chunk::<4>()?;
    let longueur = usize::try_from(u32::from_be_bytes(*longueur)).ok()?;
    reste.split_at_checked(longueur)
}

/// Vérifie une clé publique SSH et la réécrit sur une ligne sûre : `<type> <clé> plisur:<compte>`.
///
/// Seules `ssh-ed25519` et `sk-ssh-ed25519@openssh.com` passent (doc 05) ; une ligne qui commence par des options
/// (`command=…`, `from=…`) est refusée, le commentaire d'origine n'est pas recopié, et le contenu de la clé est relu
/// octet par octet : type annoncé et type encodé identiques, clé de 32 octets, rien après.
pub fn cle_ssh(ligne: &str, compte: &str) -> Result<String, Erreur> {
    let refus = |raison: &str| Erreur::new(format!("clé SSH refusée : {raison}"));
    let texte = ligne.trim();
    if texte.len() > 2048 || texte.contains(['\n', '\r', '\0']) {
        return Err(refus("une seule ligne attendue"));
    }
    let mut morceaux = texte.split_ascii_whitespace();
    let (Some(genre), Some(b64)) = (morceaux.next(), morceaux.next()) else {
        return Err(refus("ligne incomplète"));
    };
    if genre != "ssh-ed25519" && genre != "sk-ssh-ed25519@openssh.com" {
        return Err(refus("seules les clés ssh-ed25519 et sk-ssh-ed25519 sont acceptées, sans options devant"));
    }
    let blob = STANDARD.decode(b64).map_err(|_| refus("contenu illisible (base64)"))?;
    let (encode, reste) = chaine(&blob).ok_or_else(|| refus("contenu tronqué"))?;
    if encode != genre.as_bytes() {
        return Err(refus("le type encodé ne correspond pas au type annoncé"));
    }
    let (cle, reste) = chaine(reste).ok_or_else(|| refus("contenu tronqué"))?;
    if cle.len() != 32 {
        return Err(refus("clé Ed25519 de 32 octets attendue"));
    }
    let reste = if genre == "sk-ssh-ed25519@openssh.com" {
        let (application, reste) = chaine(reste).ok_or_else(|| refus("contenu tronqué"))?;
        if !application.starts_with(b"ssh:") {
            return Err(refus("application FIDO2 inattendue"));
        }
        reste
    } else {
        reste
    };
    if !reste.is_empty() {
        return Err(refus("octets en trop après la clé"));
    }
    Ok(format!("{genre} {b64} plisur:{compte}\n"))
}

/// Texte du profil, relu par `plisur_stockage` avant d'être écrit.
pub fn texte_profil(c: &NouveauCompte) -> Result<String, Erreur> {
    let oui_non = |b: bool| if b { "oui" } else { "non" };
    let quota = c.quota.unwrap_or(QUOTA_PAR_DEFAUT.max(c.taille_max_depot));
    let texte = format!(
        "reception = {}\nplisur = {}\ntaille_max_depot = {}\nquota = {quota}\n",
        oui_non(c.reception),
        oui_non(c.mode_plisur),
        c.taille_max_depot
    );
    let relu =
        Profil::depuis_texte(&texte).map_err(|_| Erreur::new("profil invalide (taille maximale ou plafond nul ?)"))?;
    let voulu =
        Profil { reception: c.reception, mode_plisur: c.mode_plisur, taille_max_depot: c.taille_max_depot, quota };
    if relu != voulu {
        return Err(Erreur::new("profil relu différemment"));
    }
    Ok(texte)
}

/// Clés `age1pq` d'un compte qui reçoit, vérifiées par le code qui les relira, une par ligne.
pub fn texte_destinataires(texte: &str) -> Result<String, Erreur> {
    destinataires_depuis_texte(texte)
        .map_err(|_| Erreur::new("clés de réception refusées : de une à 32 clés age1pq1… attendues, rien d'autre"))?;
    // Les lignes relues à l'identique (sans commentaires ni blancs) : ce que `plisur_stockage` vient d'accepter.
    Ok(texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect())
}

fn existe(chemin: &Path) -> bool {
    std::fs::symlink_metadata(chemin).is_ok()
}

/// Ce que [`creer`] écrira, une fois tout contrôlé.
struct Pret {
    cle: String,
    profil: String,
    destinataires: Option<String>,
    f_cle: PathBuf,
    f_profil: PathBuf,
    f_dest: PathBuf,
    espace: PathBuf,
    facteur: u32,
}

/// Tous les contrôles de [`creer`], sans rien écrire.
fn preparer(c: &NouveauCompte, r: &Racines, sys: &dyn Systeme) -> Result<Pret, Erreur> {
    valider_nom(&c.nom)?;
    let cle = match &c.cle_ssh {
        Some(ligne) => cle_ssh(ligne, &c.nom)?,
        None if crate::autorite::active(r) => String::new(),
        None => {
            return Err(Erreur::new(
                "certificats seulement : aucune autorité installée (plisur-admin autorite installer <ac.pub> d'abord)",
            ));
        }
    };
    let profil = texte_profil(c)?;
    let destinataires = match (c.reception, c.destinataires.trim().is_empty()) {
        (true, true) => return Err(Erreur::new("un compte qui reçoit a besoin d'au moins une clé age1pq1…")),
        (true, false) => Some(texte_destinataires(&c.destinataires)?),
        (false, true) => None,
        (false, false) => return Err(Erreur::new("clés de réception données pour un compte qui ne reçoit pas")),
    };

    let f_cle = r.config.join("cles").join(&c.nom);
    let f_profil = r.fichier("comptes", &c.nom, ".txt");
    let f_dest = r.fichier("destinataires", &c.nom, ".txt");
    let f_rel = r.fichier("relations", &c.nom, ".txt");
    let espace = r.comptes.join(&c.nom);
    if sys.uid(&c.nom)?.is_some() {
        return Err(Erreur::new(format!("l'utilisateur {} existe déjà", c.nom)));
    }
    for chemin in [&f_cle, &f_profil, &f_dest, &f_rel, &espace] {
        if existe(chemin) {
            return Err(Erreur::new(format!("{} existe déjà : rien n'a été touché", chemin.display())));
        }
    }
    sys.gid(GROUPE_COMPTES)?
        .ok_or_else(|| Erreur::new(format!("groupe {GROUPE_COMPTES} absent : le paquet Plisur est-il installé ?")))?;
    let facteur = gid_facteur(sys)?;

    Ok(Pret { cle, profil, destinataires, f_cle, f_profil, f_dest, espace, facteur })
}

/// Contrôle un compte à créer comme [`creer`] le ferait, sans rien écrire (import d'annuaire, `--essai`).
pub fn controler(c: &NouveauCompte, r: &Racines, sys: &dyn Systeme) -> Result<(), Erreur> {
    preparer(c, r, sys).map(|_| ())
}

/// Crée un compte. Tout est vérifié d'abord ; rien d'existant n'est écrasé ; le profil est écrit en dernier.
/// Renvoie le compte rendu, une ligne par action.
pub fn creer(c: &NouveauCompte, r: &Racines, sys: &mut dyn Systeme) -> Result<Vec<String>, Erreur> {
    let Pret { cle, profil, destinataires, f_cle, f_profil, f_dest, espace, facteur } = preparer(c, r, &*sys)?;
    let mut fait = Vec::new();
    dossier_et_parents(&r.config, 0o755)?;
    for sous in ["cles", "comptes", "destinataires", "relations"] {
        dossier(&r.config.join(sous), 0o755)?;
    }
    dossier_et_parents(&r.comptes, 0o755)?;
    sys.creer_utilisateur(&c.nom, SHELL_PLISUR, GROUPE_COMPTES)?;
    fait.push(format!("utilisateur {} créé (shell {SHELL_PLISUR}, mot de passe « * »)", c.nom));
    let uid = sys.uid(&c.nom)?.ok_or_else(|| Erreur::new("utilisateur créé mais introuvable"))?;
    ecrire_nouveau(&f_cle, &cle, 0o644)?;
    fait.push(if cle.is_empty() {
        format!("aucune clé SSH ({} vide) : certificats de l'autorité seulement", f_cle.display())
    } else {
        format!("clé SSH écrite : {}", f_cle.display())
    });
    if let Some(texte) = destinataires {
        ecrire_nouveau(&f_dest, &texte, 0o644)?;
        fait.push(format!("clés de réception écrites : {}", f_dest.display()));
    }
    // L'espace : traversable par le facteur seul (0710) ; les boîtes : au compte et au facteur (2770, les fichiers
    // créés dedans prennent le groupe du facteur). Aucun autre compte n'y entre.
    dossier_nouveau(&espace, 0o710)?;
    sys.donner(&espace, uid, facteur)?;
    for boite in BOITES {
        let p = espace.join(boite);
        dossier_nouveau(&p, 0o2770)?;
        sys.donner(&p, uid, facteur)?;
        exiger_mode(&p, 0o2770)?;
    }
    fait.push(format!(
        "espace créé : {} (0710, à {} et au groupe {FACTEUR}) ; boîtes sortie, entree, accuses (2770)",
        espace.display(),
        c.nom
    ));
    ecrire_nouveau(&f_profil, &profil, 0o644)?;
    fait.push(format!("profil écrit, compte actif : {}", f_profil.display()));
    Ok(fait)
}

/// Change le plafond de `nom` (EXG-16) ; il vaut dès la session suivante, et dès la tournée suivante à la réception.
pub fn changer_quota(r: &Racines, nom: &str, quota: u64) -> Result<(), Erreur> {
    let p = profil_connu(r, nom)?;
    let texte = texte_profil(&NouveauCompte {
        nom: nom.to_owned(),
        cle_ssh: None,
        reception: p.reception,
        mode_plisur: p.mode_plisur,
        taille_max_depot: p.taille_max_depot,
        quota: Some(quota),
        destinataires: String::new(),
    })?;
    crate::systeme::ecrire_remplacer(&r.fichier("comptes", nom, ".txt"), &texte, 0o644)
}

/// Profil d'un compte existant, ou une erreur qui dit comment trouver son nom.
fn profil_connu(r: &Racines, nom: &str) -> Result<Profil, Erreur> {
    valider_nom(nom)?;
    Configuration::new(&r.config)
        .profil(nom)
        .map_err(|_| Erreur::new(format!("{nom} : compte inconnu ou profil illisible (plisur-admin compte lister)")))
}

/// Remplace les clés SSH de `nom` par `ligne`, ou l'y ajoute (`ajouter`) ; rend le nombre de clés du compte ensuite.
///
/// Un compte à certificats seulement (fichier vide, EXG-24) le reste : lui poser une clé durable ouvrirait ce que
/// l'administrateur a voulu fermer. À l'ajout, les clés déjà là sont relues comme la nouvelle : une ligne écrite à la
/// main qui ne passerait pas est refusée au lieu d'être recopiée.
pub fn changer_cle_ssh(r: &Racines, nom: &str, ligne: &str, ajouter: bool) -> Result<usize, Erreur> {
    profil_connu(r, nom)?;
    let nouvelle = cle_ssh(ligne, nom)?;
    let chemin = r.config.join("cles").join(nom);
    let actuel = std::fs::read_to_string(&chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    let actuelles: Vec<&str> = actuel.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if actuelles.is_empty() {
        return Err(Erreur::new(format!("{nom} : compte à certificats seulement, aucune clé posée (autorite voir)")));
    }
    let mut lignes = Vec::new();
    if ajouter {
        for l in actuelles {
            lignes.push(cle_ssh(l, nom).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?);
        }
        if lignes.contains(&nouvelle) {
            return Err(Erreur::new(format!("{nom} : cette clé est déjà la sienne")));
        }
    }
    lignes.push(nouvelle);
    crate::systeme::ecrire_remplacer(&chemin, &lignes.concat(), 0o644)?;
    Ok(lignes.len())
}

/// Remplace les clés de réception de `nom` ; rend leur nombre. Les dépôts suivants sont chiffrés pour elles ; ceux qui
/// attendent déjà ne s'ouvrent qu'avec les anciennes (le kit de récupération du destinataire).
pub fn changer_destinataires(r: &Racines, nom: &str, texte: &str) -> Result<usize, Erreur> {
    if !profil_connu(r, nom)?.reception {
        return Err(Erreur::new(format!("{nom} : ce compte ne reçoit pas de fichiers")));
    }
    let cles = texte_destinataires(texte)?;
    crate::systeme::ecrire_remplacer(&r.fichier("destinataires", nom, ".txt"), &cles, 0o644)?;
    Ok(cles.lines().count())
}

/// Ce qui attend pour `nom` : octets dans ses boîtes de sortie, octets dans sa boîte d'entrée.
pub fn attente(r: &Racines, nom: &str) -> (u64, u64) {
    let espace = r.comptes.join(nom);
    (occupation(&espace.join("sortie")).0, occupation(&espace.join("entree")).0)
}

/// Révoque `nom` (ou le rétablit) dans `revoques.txt`, que `ssh installer` traduit en `Match User … RefuseConnection`
/// (D10) : le compte est refusé dès la connexion suivante, sans rien effacer de ses fichiers ni de ses accusés. Un compte
/// inconnu n'est pas révoqué (faute de frappe). Rend vrai si la liste a changé (relecture par IA du 23/12, F5).
pub fn revoquer(r: &Racines, nom: &str, revoque: bool) -> Result<bool, Erreur> {
    valider_nom(nom)?;
    if revoque && std::fs::symlink_metadata(r.fichier("comptes", nom, ".txt")).is_err() {
        return Err(Erreur::new(format!("{nom} : compte inconnu (plisur-admin compte lister)")));
    }
    let chemin = r.config.join("revoques.txt");
    let actuel = std::fs::read_to_string(&chemin).ok();
    let mut noms = crate::ssh::lire_revoques(actuel.as_deref())?;
    if noms.iter().any(|n| n == nom) == revoque {
        return Ok(false);
    }
    if revoque {
        noms.push(nom.to_owned());
        noms.sort();
    } else {
        noms.retain(|n| n != nom);
    }
    let mut texte = String::from("# Comptes révoqués (plisur-admin compte revoquer | retablir), un nom par ligne\n");
    for n in &noms {
        texte.push_str(n);
        texte.push('\n');
    }
    crate::systeme::ecrire_remplacer(&chemin, &texte, 0o644)?;
    Ok(true)
}

/// Comptes existants : ceux qui ont un profil lisible.
pub fn lister(r: &Racines) -> Result<Vec<(String, Profil)>, Erreur> {
    let dossier = r.config.join("comptes");
    let config = Configuration::new(&r.config);
    let mut comptes = Vec::new();
    let entrees = match std::fs::read_dir(&dossier) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(comptes),
        Err(e) => return Err(Erreur::new(format!("{} : {e}", dossier.display()))),
    };
    for entree in entrees.flatten() {
        let nom = entree.file_name().to_string_lossy().into_owned();
        if let Some(compte) = nom.strip_suffix(".txt")
            && let Ok(profil) = config.profil(compte)
        {
            comptes.push((compte.to_owned(), profil));
        }
    }
    comptes.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(comptes)
}

fn ecrire_relations(r: &Racines, de: &str, liste: &std::collections::BTreeSet<String>) -> Result<(), Erreur> {
    let texte: String = liste.iter().map(|d| format!("{d}\n")).collect();
    ecrire_remplacer(&r.fichier("relations", de, ".txt"), &texte, 0o644)
}

/// Autorise `de` à déposer pour `vers`. `vers` doit recevoir et avoir des clés valides. Prépare la boîte
/// `sortie/<vers>/` de `de` (à lui et au groupe du facteur, 2770) : le stockage ne la crée jamais lui-même avec ces
/// droits. Faux si la relation existait déjà.
pub fn ajouter_relation(de: &str, vers: &str, r: &Racines, sys: &impl Systeme) -> Result<bool, Erreur> {
    valider_nom(de)?;
    valider_nom(vers)?;
    if de == vers {
        return Err(Erreur::new("un compte ne dépose pas pour lui-même"));
    }
    let config = Configuration::new(&r.config);
    config.profil(de).map_err(|_| Erreur::new(format!("compte inconnu : {de}")))?;
    let profil = config.profil(vers).map_err(|_| Erreur::new(format!("compte inconnu : {vers}")))?;
    if !profil.reception {
        return Err(Erreur::new(format!("{vers} ne reçoit pas de fichiers")));
    }
    config.destinataires(vers).map_err(|_| Erreur::new(format!("{vers} n'a pas de clé de réception valide")))?;
    let mut liste = config.relations(de).map_err(|_| Erreur::new(format!("relations de {de} illisibles")))?;
    let sortie = r.comptes.join(de).join("sortie");
    if !std::fs::symlink_metadata(&sortie).is_ok_and(|m| m.is_dir()) {
        return Err(Erreur::new(format!("{} absent : espace de {de} incomplet", sortie.display())));
    }
    let boite = sortie.join(vers);
    match std::fs::symlink_metadata(&boite) {
        Err(_) => {
            let uid = sys.uid(de)?.ok_or_else(|| Erreur::new(format!("utilisateur {de} introuvable")))?;
            dossier_nouveau(&boite, 0o2770)?;
            sys.donner(&boite, uid, gid_facteur(sys)?)?;
        }
        // La boîte appartient au compte : un lien ou un fichier à sa place est refusé, jamais suivi (M2).
        Ok(m) if !m.is_dir() => {
            return Err(Erreur::new(format!("{} n'est pas un dossier (lien symbolique ?) : refusé", boite.display())));
        }
        Ok(_) => {}
    }
    // Vérifié même si la boîte existait : elle a pu être créée sans le bit setgid (voir `exiger_mode`).
    exiger_mode(&boite, 0o2770)?;
    if !liste.insert(vers.to_owned()) {
        return Ok(false);
    }
    ecrire_relations(r, de, &liste)?;
    Ok(true)
}

/// Retire le droit de `de` de déposer pour `vers`. Faux s'il n'existait pas.
pub fn retirer_relation(de: &str, vers: &str, r: &Racines) -> Result<bool, Erreur> {
    valider_nom(de)?;
    valider_nom(vers)?;
    let config = Configuration::new(&r.config);
    let mut liste = config.relations(de).map_err(|_| Erreur::new(format!("relations de {de} illisibles")))?;
    if !liste.remove(vers) {
        return Ok(false);
    }
    ecrire_relations(r, de, &liste)?;
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Système en mémoire : les utilisateurs créés reçoivent un UID à partir de 1001.
    #[derive(Default)]
    struct Faux {
        utilisateurs: BTreeMap<String, (u32, String, String)>,
    }

    impl Systeme for Faux {
        fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
            Ok(self.utilisateurs.get(nom).map(|u| u.0))
        }
        fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok(match groupe {
                GROUPE_COMPTES => Some(999),
                FACTEUR => Some(998),
                _ => None,
            })
        }
        fn creer_utilisateur(&mut self, nom: &str, shell: &str, groupe: &str) -> Result<(), Erreur> {
            let uid = 1001 + u32::try_from(self.utilisateurs.len()).unwrap();
            self.utilisateurs.insert(nom.to_owned(), (uid, shell.to_owned(), groupe.to_owned()));
            Ok(())
        }
        fn donner(&self, _chemin: &Path, _uid: u32, _gid: u32) -> Result<(), Erreur> {
            Ok(())
        }
    }

    /// Clé ssh-ed25519 bien formée (32 octets à `octet`).
    fn cle(octet: u8) -> String {
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32u32.to_be_bytes());
        blob.extend_from_slice(&[octet; 32]);
        format!("ssh-ed25519 {} poste@dupont", STANDARD.encode(blob))
    }

    fn age_pq() -> String {
        age::pq::Identity::generate().to_public().to_string()
    }

    fn racines(d: &Path) -> Racines {
        // Comme en production : ni `/etc/plisur` ni `/srv/plisur` n'existent avant le premier compte.
        Racines { config: d.join("etc/plisur"), comptes: d.join("srv/plisur/comptes") }
    }

    fn deposant(nom: &str) -> NouveauCompte {
        NouveauCompte {
            nom: nom.into(),
            cle_ssh: Some(cle(1)),
            reception: false,
            mode_plisur: false,
            taille_max_depot: 1 << 20,
            quota: None,
            destinataires: String::new(),
        }
    }

    fn receveur(nom: &str) -> NouveauCompte {
        NouveauCompte { reception: true, mode_plisur: true, destinataires: age_pq(), ..deposant(nom) }
    }

    #[test]
    fn creation_complete() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        let fait = creer(&deposant("dupont"), &r, &mut sys).unwrap();
        assert_eq!(fait.len(), 4);
        let (_, shell, groupe) = &sys.utilisateurs["dupont"];
        assert_eq!((shell.as_str(), groupe.as_str()), (SHELL_PLISUR, GROUPE_COMPTES));
        let cle_ecrite = std::fs::read_to_string(r.config.join("cles/dupont")).unwrap();
        assert!(cle_ecrite.starts_with("ssh-ed25519 ") && cle_ecrite.ends_with(" plisur:dupont\n"));
        assert!(!cle_ecrite.contains("poste@dupont"));
        let config = Configuration::new(&r.config);
        assert_eq!(
            config.profil("dupont").unwrap(),
            Profil { reception: false, mode_plisur: false, taille_max_depot: 1 << 20, quota: QUOTA_PAR_DEFAUT }
        );
        assert!(!r.config.join("destinataires/dupont.txt").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&r.comptes.join("dupont")), 0o710);
            for b in BOITES {
                let m = std::fs::metadata(r.comptes.join("dupont").join(b)).unwrap().permissions().mode();
                assert_eq!(m & 0o7777, 0o2770, "{b}");
            }
            assert_eq!(mode(&r.config.join("cles/dupont")), 0o644);
            assert_eq!(mode(&r.config.join("comptes/dupont.txt")), 0o644);
        }

        creer(&receveur("cabinet"), &r, &mut sys).unwrap();
        assert_eq!(config.destinataires("cabinet").unwrap().len(), 1);
        let liste: Vec<String> = lister(&r).unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(liste, ["cabinet", "dupont"]);
    }

    #[test]
    fn rien_n_est_ecrase() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        creer(&deposant("dupont"), &r, &mut sys).unwrap();
        let avant = std::fs::read(r.config.join("comptes/dupont.txt")).unwrap();
        let mut autre = deposant("dupont");
        autre.taille_max_depot = 5;
        assert!(creer(&autre, &r, &mut sys).is_err());
        assert_eq!(std::fs::read(r.config.join("comptes/dupont.txt")).unwrap(), avant);

        // Fichier déjà là sans utilisateur (reste d'une ancienne installation) : refus, rien de créé.
        std::fs::write(r.config.join("cles/martin"), "x").unwrap();
        assert!(creer(&deposant("martin"), &r, &mut sys).is_err());
        assert!(!sys.utilisateurs.contains_key("martin"));
    }

    #[test]
    fn refus_avant_toute_ecriture() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        let cas = [
            NouveauCompte { nom: "root".into(), ..deposant("x") },
            NouveauCompte { cle_ssh: Some("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ== x".into()), ..deposant("a1") },
            NouveauCompte { cle_ssh: Some(format!("command=\"/bin/sh\" {}", cle(1))), ..deposant("a2") },
            NouveauCompte { cle_ssh: None, ..deposant("a7") },
            NouveauCompte { reception: true, ..deposant("a3") },
            NouveauCompte { destinataires: age_pq(), ..deposant("a4") },
            NouveauCompte { reception: true, destinataires: "age1qqqq".into(), ..deposant("a5") },
            NouveauCompte { taille_max_depot: 0, ..deposant("a6") },
            NouveauCompte { quota: Some(0), ..deposant("a8") },
        ];
        for c in cas {
            assert!(creer(&c, &r, &mut sys).is_err(), "{c:?}");
        }
        assert!(sys.utilisateurs.is_empty());
        assert!(!r.config.exists());
    }

    #[test]
    fn certificats_seulement() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        std::fs::create_dir_all(&r.config).unwrap();
        crate::autorite::installer(&r, &cle(9)).unwrap();
        let fait = creer(&NouveauCompte { cle_ssh: None, ..deposant("dupont") }, &r, &mut sys).unwrap();
        assert!(fait.iter().any(|l| l.contains("certificats de l'autorité seulement")), "{fait:?}");
        assert_eq!(std::fs::read_to_string(r.config.join("cles/dupont")).unwrap(), "");
        assert!(sys.utilisateurs.contains_key("dupont"));
    }

    /// Poste perdu : les clés d'un compte se changent sans éditeur, et rien de faux ne s'écrit.
    #[test]
    fn cles_changees_sans_editeur() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        creer(&receveur("cabinet"), &r, &mut sys).unwrap();
        creer(&deposant("dupont"), &r, &mut sys).unwrap();
        let cles = || std::fs::read_to_string(r.config.join("cles/cabinet")).unwrap();
        let reception = || std::fs::read_to_string(r.config.join("destinataires/cabinet.txt")).unwrap();

        assert_eq!(changer_cle_ssh(&r, "cabinet", &cle(2), true).unwrap(), 2);
        assert!(changer_cle_ssh(&r, "cabinet", &cle(2), true).is_err(), "déjà là");
        assert_eq!(cles().lines().count(), 2);
        assert_eq!(changer_cle_ssh(&r, "cabinet", &cle(3), false).unwrap(), 1);
        assert_eq!(cles(), cle_ssh(&cle(3), "cabinet").unwrap(), "les anciennes ne servent plus");

        let (avant, neuve) = (reception(), age_pq());
        assert_eq!(changer_destinataires(&r, "cabinet", &format!("# poste neuf\n{neuve}\n")).unwrap(), 1);
        assert_eq!(reception(), format!("{neuve}\n"));
        assert_ne!(reception(), avant);

        let (c, x) = (cles(), reception());
        assert!(changer_cle_ssh(&r, "cabinet", "command=\"id\" ssh-ed25519 AAAA", false).is_err());
        assert!(changer_cle_ssh(&r, "inconnu", &cle(4), false).is_err());
        assert!(changer_cle_ssh(&r, "../cabinet", &cle(4), false).is_err());
        assert!(changer_destinataires(&r, "cabinet", "").is_err());
        assert!(changer_destinataires(&r, "cabinet", "AGE-SECRET-KEY-1").is_err());
        assert!(changer_destinataires(&r, "dupont", &neuve).is_err(), "dupont ne reçoit pas");
        assert_eq!((cles(), reception()), (c, x), "un refus n'écrit rien");

        // Une ligne à options écrite à la main n'est pas recopiée ; un compte à certificats seulement le reste.
        std::fs::write(r.config.join("cles/dupont"), format!("command=\"id\" {}\n", cle(1))).unwrap();
        assert!(changer_cle_ssh(&r, "dupont", &cle(5), true).is_err());
        std::fs::write(r.config.join("cles/dupont"), "").unwrap();
        assert!(changer_cle_ssh(&r, "dupont", &cle(5), false).is_err());
        assert_eq!(std::fs::read_to_string(r.config.join("cles/dupont")).unwrap(), "");
    }

    #[test]
    fn cles_ssh() {
        assert!(cle_ssh(&cle(7), "dupont").is_ok());
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&31u32.to_be_bytes());
        blob.extend_from_slice(&[0; 31]);
        let courte = format!("ssh-ed25519 {}", STANDARD.encode(&blob));
        let annonce_trompeuse = cle(7).replacen("ssh-ed25519", "sk-ssh-ed25519@openssh.com", 1);
        let mut longue = Vec::new();
        longue.extend_from_slice(&11u32.to_be_bytes());
        longue.extend_from_slice(b"ssh-ed25519");
        longue.extend_from_slice(&32u32.to_be_bytes());
        longue.extend_from_slice(&[1; 32]);
        longue.push(0);
        for mauvaise in [
            String::new(),
            "ssh-ed25519".into(),
            courte,
            annonce_trompeuse,
            format!("ssh-ed25519 {}", STANDARD.encode(&longue)),
            "ssh-ed25519 %%%".into(),
            format!("{}\nssh-ed25519 AAAA", cle(7)),
            "ecdsa-sha2-nistp256 AAAA x".into(),
        ] {
            assert!(cle_ssh(&mauvaise, "dupont").is_err(), "{mauvaise:?}");
        }
    }

    #[test]
    fn relations() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        creer(&deposant("dupont"), &r, &mut sys).unwrap();
        creer(&receveur("cabinet"), &r, &mut sys).unwrap();
        creer(&receveur("compta"), &r, &mut sys).unwrap();
        assert!(ajouter_relation("dupont", "cabinet", &r, &sys).unwrap());
        assert!(!ajouter_relation("dupont", "cabinet", &r, &sys).unwrap());
        assert!(ajouter_relation("dupont", "compta", &r, &sys).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let boite = r.comptes.join("dupont/sortie/cabinet");
            assert_eq!(std::fs::metadata(&boite).unwrap().permissions().mode() & 0o7777, 0o2770);
        }
        let config = Configuration::new(&r.config);
        assert_eq!(config.relations("dupont").unwrap().into_iter().collect::<Vec<_>>(), ["cabinet", "compta"]);
        assert!(ajouter_relation("cabinet", "dupont", &r, &sys).is_err(), "dupont ne reçoit pas");
        assert!(ajouter_relation("dupont", "dupont", &r, &sys).is_err());
        assert!(ajouter_relation("dupont", "inconnu", &r, &sys).is_err());
        assert!(ajouter_relation("inconnu", "cabinet", &r, &sys).is_err());
        assert!(retirer_relation("dupont", "cabinet", &r).unwrap());
        assert!(!retirer_relation("dupont", "cabinet", &r).unwrap());
        assert_eq!(config.relations("dupont").unwrap().into_iter().collect::<Vec<_>>(), ["compta"]);
    }

    /// Relecture du 23/12, M2 : une boîte remplacée par un lien (le compte en est propriétaire) est refusée, jamais
    /// suivie ; la cible garde ses droits.
    #[cfg(unix)]
    #[test]
    fn relation_refusee_sur_une_boite_remplacee_par_un_lien() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        creer(&deposant("dupont"), &r, &mut sys).unwrap();
        creer(&receveur("cabinet"), &r, &mut sys).unwrap();
        let cible = d.path().join("fichier_du_systeme");
        std::fs::write(&cible, b"x").unwrap();
        std::fs::set_permissions(&cible, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&cible, r.comptes.join("dupont/sortie/cabinet")).unwrap();
        let refus = ajouter_relation("dupont", "cabinet", &r, &sys).unwrap_err().to_string();
        assert!(refus.contains("n'est pas un dossier"), "{refus}");
        assert_eq!(std::fs::metadata(&cible).unwrap().permissions().mode() & 0o7777, 0o600);
        let config = Configuration::new(&r.config);
        assert!(config.relations("dupont").map(|l| l.is_empty()).unwrap_or(true));
    }
}
