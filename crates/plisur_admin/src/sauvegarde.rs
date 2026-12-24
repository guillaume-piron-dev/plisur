//! Sauvegarde et restauration d'un serveur Plisur (ticket #31).
//!
//! `plisur-admin sauvegarde <dossier>` écrit, dans un dossier neuf (0700) :
//!
//! - `donnees.tar` : `/etc/plisur` sans la clé privée des accusés, `/srv/plisur` (dépôts en attente, boîtes, accusés)
//!   et le journal chaîné. Rien n'y est lisible sans les clés des destinataires : les dépôts sont chiffrés pour eux.
//! - `secrets.tar` : la clé privée des accusés et les clés privées d'hôte SSH, que les clients ont épinglées. À garder
//!   à part, chiffré, jamais sur le même support que `donnees.tar` : qui la vole peut se faire passer pour le serveur.
//! - `empreintes.txt` : SHA-256 des deux archives.
//!
//! Le verrou du journal est tenu pendant la copie : aucune tournée du facteur ne remet ni n'inscrit pendant ce temps.
//!
//! `plisur-admin restaurer <dossier>` sur un serveur neuf (paquet installé, aucun compte, ni journal, ni ancienne clé
//! des accusés) vérifie d'abord tout : les empreintes, puis chaque membre des archives (des fichiers et des dossiers
//! seulement, sous les chemins attendus, sans `..`). Il recrée ensuite les utilisateurs des comptes ; les
//! propriétaires sont rendus par leur nom, leurs numéros peuvent changer. Il extrait enfin les deux archives. Une
//! vérification qui échoue arrête tout avant le moindre changement. La clé des accusés que l'installation vient de
//! créer (paquet, premier démarrage du conteneur) n'a encore rien signé, faute de compte et de journal : celle de la
//! sauvegarde la remplace. Sans cela, le chemin normal (installer le paquet, puis restaurer) serait toujours refusé.

use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest as _, Sha256};

use crate::compte::SHELL_PLISUR;
use crate::systeme::Systeme;
use crate::{Erreur, FACTEUR, GROUPE_COMPTES, valider_nom};

/// Archive des données.
pub const DONNEES: &str = "donnees.tar";
/// Archive des secrets, à garder à part.
pub const SECRETS: &str = "secrets.tar";
/// Empreintes des deux archives.
pub const EMPREINTES: &str = "empreintes.txt";
/// Première ligne de `empreintes.txt`.
const ENTETE: &str = "plisur-sauvegarde v1";

/// Où se trouvent, sous une racine (`/` sur un serveur), les parties d'un serveur Plisur ; chemins relatifs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emplacements {
    /// Racine du système de fichiers.
    pub racine: PathBuf,
}

impl Emplacements {
    /// Le serveur lui-même.
    pub fn production() -> Self {
        Emplacements { racine: PathBuf::from("/") }
    }
}

/// Données sauvegardées (chemins relatifs à la racine).
const PARTIES: [&str; 3] = ["etc/plisur", "srv/plisur", "var/lib/plisur/journal"];
/// Clé privée des accusés.
const CLE_ACCUSES: &str = "etc/plisur/facteur/cle_accuses";
/// Sa clé publique.
const CLE_ACCUSES_PUB: &str = "etc/plisur/facteur/cle_accuses.pub";
/// Anciennes clés publiques des accusés, gardées à chaque rotation.
const ANCIENNES: &str = "etc/plisur/facteur/anciennes";
/// Clés d'hôte SSH.
const SSH: &str = "etc/ssh";

fn erreur_io(chemin: &Path, e: &std::io::Error) -> Erreur {
    Erreur::new(format!("{} : {e}", chemin.display()))
}

/// Lance `tar` sans shell ni environnement hérité ; rend sa sortie standard.
fn tar(args: &[&str]) -> Result<String, Erreur> {
    let sortie = Command::new("/usr/bin/tar")
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| Erreur::new(format!("tar : {e}")))?;
    if sortie.status.success() {
        Ok(String::from_utf8_lossy(&sortie.stdout).into_owned())
    } else {
        Err(Erreur::new(format!("tar a échoué : {}", String::from_utf8_lossy(&sortie.stderr).trim())))
    }
}

/// Crée un fichier vide réservé à root (0600), qui ne doit pas exister.
fn fichier_prive(chemin: &Path) -> Result<(), Erreur> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(chemin).map(|_| ()).map_err(|e| erreur_io(chemin, &e))
}

fn sha256(chemin: &Path) -> Result<String, Erreur> {
    let mut f = std::fs::File::open(chemin).map_err(|e| erreur_io(chemin, &e))?;
    let mut h = Sha256::new();
    let mut tampon = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut tampon).map_err(|e| erreur_io(chemin, &e))?;
        if n == 0 {
            break;
        }
        h.update(tampon.get(..n).unwrap_or_default());
    }
    Ok(h.finalize().iter().map(|o| format!("{o:02x}")).collect())
}

/// Clés d'hôte SSH présentes (`etc/ssh/ssh_host_*_key` et leur `.pub`), triées, relatives à la racine.
fn cles_hote(e: &Emplacements) -> Result<Vec<String>, Erreur> {
    let dossier = e.racine.join(SSH);
    let mut cles = Vec::new();
    for entree in std::fs::read_dir(&dossier).map_err(|x| erreur_io(&dossier, &x))?.flatten() {
        let Some(nom) = entree.file_name().to_str().map(str::to_owned) else { continue };
        let Ok(type_) = entree.file_type() else { continue };
        if type_.is_file() && nom.starts_with("ssh_host_") && (nom.ends_with("_key") || nom.ends_with("_key.pub")) {
            cles.push(format!("{SSH}/{nom}"));
        }
    }
    cles.sort();
    Ok(cles)
}

/// Sauvegarde le serveur dans `dossier`, qui ne doit pas exister. `verrou` est tenu par l'appelant (journal).
pub fn sauvegarder(e: &Emplacements, dossier: &Path) -> Result<Vec<String>, Erreur> {
    let racine = e.racine.to_str().ok_or_else(|| Erreur::new("racine illisible"))?;
    if !e.racine.join(CLE_ACCUSES).is_file() {
        return Err(Erreur::new(format!("{CLE_ACCUSES} absente : le facteur est-il préparé ?")));
    }
    let hote = cles_hote(e)?;
    if !hote.iter().any(|c| c.ends_with("_key")) {
        return Err(Erreur::new("aucune clé d'hôte SSH sous /etc/ssh"));
    }
    crate::systeme::dossier_nouveau(dossier, 0o700)?;
    let (donnees, secrets) = (dossier.join(DONNEES), dossier.join(SECRETS));
    fichier_prive(&donnees)?;
    fichier_prive(&secrets)?;
    let parties: Vec<&str> = PARTIES.iter().copied().filter(|p| e.racine.join(p).exists()).collect();
    let d = donnees.to_str().ok_or_else(|| Erreur::new("chemin de sauvegarde illisible"))?;
    let s = secrets.to_str().ok_or_else(|| Erreur::new("chemin de sauvegarde illisible"))?;
    let exclusion = format!("--exclude={CLE_ACCUSES}");
    // Reste d'une rotation interrompue : une clé privée, elle aussi (relecture du 23/12, B6).
    let exclusion_nouvelle = format!("--exclude={CLE_ACCUSES}.nouvelle");
    // Les dépôts en cours (`.partiel`) et les fichiers à moitié remplacés (`.nouveau`) ne se restaurent pas.
    let mut args = vec![
        "--create",
        "--file",
        d,
        "--directory",
        racine,
        "--anchored",
        exclusion.as_str(),
        exclusion_nouvelle.as_str(),
        "--exclude=*.partiel",
        "--exclude=*/.*.nouveau",
    ];
    args.extend(parties.iter().copied());
    tar(&args).map_err(|x| {
        if x.to_string().contains("changed as we read it") {
            Erreur::new(format!(
                "{x} : des dépôts arrivaient pendant la copie ; relancez la sauvegarde à un moment calme"
            ))
        } else {
            x
        }
    })?;
    let mut args = vec!["--create", "--file", s, "--directory", racine, CLE_ACCUSES];
    args.extend(hote.iter().map(String::as_str));
    tar(&args)?;
    // Relue comme à la restauration : une archive qui ne se restaurerait pas est refusée tout de suite, par exemple
    // si /srv/plisur ou un de ses dossiers est un lien (tar n'en garde que le lien, pas les dépôts : contre-relecture
    // du 24/12, C5).
    membres(&donnees, &PARTIES)
        .and_then(|_| membres(&secrets, &[CLE_ACCUSES, SSH]))
        .map_err(|x| Erreur::new(format!("sauvegarde inutilisable, elle ne se restaurerait pas : {x}")))?;
    // Sur le disque avant d'annoncer quoi que ce soit : le support peut être retiré dès le « OK ».
    for f in [&donnees, &secrets] {
        std::fs::File::open(f).and_then(|f| f.sync_all()).map_err(|x| erreur_io(f, &x))?;
    }
    let (h_d, h_s) = (sha256(&donnees)?, sha256(&secrets)?);
    let texte = format!("{ENTETE}\n{h_d}  {DONNEES}\n{h_s}  {SECRETS}\n");
    let f_empreintes = dossier.join(EMPREINTES);
    fichier_prive(&f_empreintes)?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&f_empreintes)
        .and_then(|mut f| f.write_all(texte.as_bytes()).and_then(|()| f.sync_all()))
        .map_err(|x| erreur_io(&f_empreintes, &x))?;
    crate::systeme::synchroniser_dossier(dossier)?;
    Ok(vec![
        format!("données : {} ({})", donnees.display(), parties.join(", ")),
        format!(
            "secrets : {} (clé des accusés, {} clé(s) d'hôte) : à garder à part, chiffré",
            secrets.display(),
            hote.len()
        ),
        format!("empreintes : {}", f_empreintes.display()),
    ])
}

/// Lit `empreintes.txt` : (empreinte des données, empreinte des secrets).
fn lire_empreintes(texte: &str) -> Result<(String, String), Erreur> {
    let illisible = || Erreur::new(format!("{EMPREINTES} illisible"));
    let mut l = texte.strip_suffix('\n').ok_or_else(illisible)?.split('\n');
    if l.next() != Some(ENTETE) {
        return Err(illisible());
    }
    let mut ligne = |nom: &str| {
        let (h, n) = l.next().and_then(|x| x.split_once("  ")).ok_or_else(illisible)?;
        if n != nom || h.len() != 64 || !h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(illisible());
        }
        Ok(h.to_owned())
    };
    let d = ligne(DONNEES)?;
    let s = ligne(SECRETS)?;
    if l.next().is_some() {
        return Err(illisible());
    }
    Ok((d, s))
}

/// Vérifie les membres d'une archive d'après `tar --list --verbose` (types et droits) et `tar --list` (noms) : des
/// fichiers et des dossiers seulement, chaque nom sous un des `prefixes` (jamais un dossier parent comme `etc/`, que
/// l'extraction réécrirait), sans `..` ni chemin absolu ; aucun setuid, aucun setgid hors des dossiers (les boîtes sont
/// en 2770), aucun sticky, rien de modifiable par tous ; une clé privée lisible de son seul propriétaire. Une archive
/// retouchée ne peut ainsi ni ouvrir `/etc` à tous ni poser un programme setuid root (relecture du 23/12, H1). Rend
/// les noms.
pub fn membres_surs(liste_verbeuse: &str, noms: &str, prefixes: &[&str]) -> Result<Vec<String>, Erreur> {
    let droits: Vec<Vec<char>> = liste_verbeuse.lines().map(|l| l.chars().take(10).collect()).collect();
    let noms: Vec<String> = noms.lines().map(str::to_owned).collect();
    if droits.len() != noms.len() || noms.is_empty() || droits.iter().any(|d| d.len() != 10) {
        return Err(Erreur::new("archive illisible"));
    }
    for (d, nom) in droits.iter().zip(&noms) {
        let car = |i: usize| d.get(i).copied().unwrap_or('?');
        if !matches!(car(0), '-' | 'd') {
            return Err(Erreur::new(format!("archive refusée : « {nom} » n'est ni un fichier ni un dossier")));
        }
        let propre = nom.trim_end_matches('/');
        let dedans = prefixes.iter().any(|p| propre == *p || propre.starts_with(&format!("{p}/")));
        if nom.starts_with('/') || propre.split('/').any(|c| c == ".." || c.is_empty()) || !dedans {
            return Err(Erreur::new(format!("archive refusée : « {nom} » est hors des chemins de Plisur")));
        }
        let setuid = matches!(car(3), 's' | 'S');
        let setgid_fichier = matches!(car(6), 's' | 'S') && car(0) != 'd';
        let sticky = matches!(car(9), 't' | 'T');
        let pour_tous = car(8) == 'w';
        let cle_privee = propre.ends_with(CLE_ACCUSES.rsplit('/').next().unwrap_or("cle_accuses"))
            || (propre.contains("ssh_host_") && !propre.ends_with(".pub"));
        let cle_ouverte = cle_privee && (4..10).any(|i| car(i) != '-');
        if setuid || setgid_fichier || sticky || pour_tous || cle_ouverte {
            let droits: String = d.iter().collect();
            return Err(Erreur::new(format!("archive refusée : « {nom} » a des droits dangereux ({droits})")));
        }
    }
    Ok(noms)
}

fn membres(archive: &Path, prefixes: &[&str]) -> Result<Vec<String>, Erreur> {
    let a = archive.to_str().ok_or_else(|| Erreur::new("chemin d'archive illisible"))?;
    membres_surs(&tar(&["--list", "--verbose", "--file", a])?, &tar(&["--list", "--file", a])?, prefixes)
}

/// Comptes d'une sauvegarde : ceux qui ont un profil `etc/plisur/comptes/<nom>.txt`.
pub fn comptes(noms: &[String]) -> Result<Vec<String>, Erreur> {
    let mut v = Vec::new();
    for n in noms {
        if let Some(c) = n.strip_prefix("etc/plisur/comptes/").and_then(|r| r.strip_suffix(".txt")) {
            valider_nom(c)?;
            v.push(c.to_owned());
        }
    }
    v.sort();
    v.dedup();
    Ok(v)
}

/// Restaure la sauvegarde de `dossier` sur un serveur neuf. `proprietaires` : rendre les propriétaires (root).
pub fn restaurer(
    e: &Emplacements,
    dossier: &Path,
    sys: &mut dyn Systeme,
    proprietaires: bool,
) -> Result<Vec<String>, Erreur> {
    let racine = e.racine.to_str().ok_or_else(|| Erreur::new("racine illisible"))?;
    let (donnees, secrets) = (dossier.join(DONNEES), dossier.join(SECRETS));
    let f_empreintes = dossier.join(EMPREINTES);
    let texte = std::fs::read_to_string(&f_empreintes).map_err(|x| erreur_io(&f_empreintes, &x))?;
    let (h_d, h_s) = lire_empreintes(&texte)?;
    if sha256(&donnees)? != h_d || sha256(&secrets)? != h_s {
        return Err(Erreur::new(
            "empreinte différente de celle d'empreintes.txt : archive abîmée, rien restauré (une archive retouchée avec son empreinte ne se voit pas ici : guide de l'administrateur, § 10)",
        ));
    }
    let noms = membres(&donnees, &PARTIES)?;
    if noms.iter().any(|n| n.trim_end_matches('/') == CLE_ACCUSES) {
        return Err(Erreur::new("archive refusée : la clé des accusés n'a rien à faire dans les données"));
    }
    membres(&secrets, &[CLE_ACCUSES, SSH]).and_then(|n| {
        if n.iter().all(|x| {
            x == CLE_ACCUSES
                || (x.starts_with("etc/ssh/ssh_host_") && !x.contains("/..") && x.matches('/').count() == 2)
        }) {
            Ok(())
        } else {
            Err(Erreur::new("archive des secrets refusée : membre inattendu"))
        }
    })?;
    // Serveur neuf : rien à écraser. Une clé des accusés sans compte, ni journal, ni ancienne clé est celle que
    // l'installation vient de créer : elle n'a jamais rien signé, celle de la sauvegarde la remplace.
    let compter = |d: &str| std::fs::read_dir(e.racine.join(d)).map(|l| l.flatten().count()).unwrap_or(0);
    let (deja, espaces, anciennes) = (compter("etc/plisur/comptes"), compter("srv/plisur/comptes"), compter(ANCIENNES));
    for (vrai, quoi) in [
        (deja > 0, "des comptes existent déjà dans /etc/plisur/comptes"),
        (espaces > 0, "des espaces de comptes existent déjà dans /srv/plisur/comptes"),
        (e.racine.join("var/lib/plisur/journal/journal.txt").exists(), "un journal existe déjà"),
        (
            e.racine.join(crate::copie_journal::ENVOYE.trim_start_matches('/')).exists(),
            "la copie distante du journal a déjà été alimentée depuis cette machine (/var/lib/plisur/journal_envoye)",
        ),
        (anciennes > 0, "d'anciennes clés des accusés existent (rotation)"),
    ] {
        if vrai {
            return Err(Erreur::new(format!("serveur pas neuf : {quoi} ; rien restauré")));
        }
    }
    let liste = comptes(&noms)?;
    for g in [GROUPE_COMPTES, FACTEUR] {
        sys.gid(g)?.ok_or_else(|| Erreur::new(format!("groupe {g} absent : le paquet Plisur est-il installé ?")))?;
    }
    for c in &liste {
        if sys.uid(c)?.is_some() {
            return Err(Erreur::new(format!("serveur pas neuf : l'utilisateur {c} existe déjà ; rien restauré")));
        }
    }
    let mut fait = Vec::new();
    for c in &liste {
        sys.creer_utilisateur(c, SHELL_PLISUR, GROUPE_COMPTES)?;
        fait.push(format!("utilisateur {c} recréé"));
    }
    if e.racine.join(CLE_ACCUSES).exists() {
        for f in [CLE_ACCUSES, CLE_ACCUSES_PUB] {
            let chemin = e.racine.join(f);
            match std::fs::remove_file(&chemin) {
                Ok(()) => {}
                Err(x) if x.kind() == std::io::ErrorKind::NotFound => {}
                Err(x) => return Err(erreur_io(&chemin, &x)),
            }
        }
        fait.push(
            "clé des accusés créée à l'installation, jamais utilisée : remplacée par celle de la sauvegarde".to_owned(),
        );
    }
    let proprio = if proprietaires { "--same-owner" } else { "--no-same-owner" };
    for archive in [&donnees, &secrets] {
        let a = archive.to_str().ok_or_else(|| Erreur::new("chemin d'archive illisible"))?;
        // Un dossier qui existe déjà (créé par le paquet) garde ses droits : l'archive ne les réécrit pas.
        tar(&[
            "--extract",
            "--preserve-permissions",
            proprio,
            "--no-overwrite-dir",
            "--file",
            a,
            "--directory",
            racine,
        ])?;
    }
    fait.push(format!("{} compte(s), dépôts en attente, accusés et journal restaurés", liste.len()));
    // Les données sont en place : un journal restauré illisible n'arrête plus rien, `journal verifier` le dira.
    match noter_restauration(&e.racine) {
        Ok(Some(ligne)) => fait.push(ligne),
        Ok(None) => {}
        Err(x) => fait.push(format!("AVERT    marque de restauration pas notée : {x}")),
    }
    fait.push("clé des accusés et clés d'hôte SSH restaurées : les clients reconnaissent le serveur".to_owned());
    Ok(fait)
}

/// Laisse la marque de restauration (#59) que le prochain `journal exporter --syslog` portera à la copie distante :
/// tête du journal restauré et heure de la restauration. Rien si la sauvegarde n'avait pas de journal.
fn noter_restauration(racine: &Path) -> Result<Option<String>, Erreur> {
    let chemin = racine.join("var/lib/plisur/journal/journal.txt");
    let texte = match std::fs::read_to_string(&chemin) {
        Ok(t) => t,
        Err(x) if x.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(x) => return Err(erreur_io(&chemin, &x)),
    };
    let (entier, _) = plisur_facteur::journal::separer_ligne_coupee(&texte);
    let lu = plisur_facteur::journal::lire(entier).map_err(|x| Erreur::new(format!("journal restauré altéré, {x}")))?;
    let (tete, empreinte) = lu.tete();
    let heure = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let marque = crate::copie_journal::Marque { tete, empreinte: empreinte.to_owned(), restauration: heure };
    let fichier = racine.join(crate::copie_journal::RESTAURATION.trim_start_matches('/'));
    std::fs::write(&fichier, crate::copie_journal::texte_marque(&marque)).map_err(|x| erreur_io(&fichier, &x))?;
    Ok(Some(format!(
        "marque de restauration notée (tête : maillon {tete}, heure {heure}) : le prochain envoi au syslog la porte à \
         la copie distante ; confirmez-la avec journal verifier --copie <fichier> --restauration {heure}"
    )))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn membres_hors_chemins_ou_liens_refuses() {
        let p = ["etc/plisur", "srv/plisur", "etc/ssh/ssh_host_ed25519_key"];
        let bon = "drwxr-xr-x r/r 0 d etc/plisur/\n-rw-r--r-- r/r 1 d etc/plisur/a\ndrwxrws--- c/f 0 d srv/plisur/b/\n\
                   -rw------- r/r 1 d etc/ssh/ssh_host_ed25519_key\n";
        let noms = "etc/plisur/\netc/plisur/a\nsrv/plisur/b/\netc/ssh/ssh_host_ed25519_key\n";
        assert!(membres_surs(bon, noms, &p).is_ok(), "{:?}", membres_surs(bon, noms, &p));
        for (v, n) in [
            ("lrwxrwxrwx x\n", "etc/plisur/lien\n"),
            ("hrw-r--r-- x\n", "etc/plisur/dur\n"),
            ("-rw-r--r-- x\n", "etc/passwd\n"),
            ("-rw-r--r-- x\n", "etc/plisur/../passwd\n"),
            ("-rw-r--r-- x\n", "/etc/plisur/a\n"),
            ("-rw-r--r-- x\n", "srv/plisurX/a\n"),
            // Relecture du 23/12, H1 : un parent, que l'extraction réécrirait ; des droits dangereux.
            ("drwxrwxrwx x\n", "etc/\n"),
            ("drwxr-xr-x x\n", "srv/\n"),
            ("-rwsr-xr-x x\n", "etc/plisur/outil\n"),
            ("-rwxr-sr-x x\n", "etc/plisur/outil\n"),
            ("drwxrwxrwt x\n", "srv/plisur/b/\n"),
            ("-rw-rw-rw- x\n", "etc/plisur/a\n"),
            ("-rw-r--r-- x\n", "etc/ssh/ssh_host_ed25519_key\n"),
            ("drwx x\n", "etc/plisur/\n"),
            ("", ""),
        ] {
            assert!(membres_surs(v, n, &p).is_err(), "{v} {n}");
        }
    }

    #[test]
    fn empreintes_strictes() {
        let h = "a".repeat(64);
        let bon = format!("{ENTETE}\n{h}  {DONNEES}\n{h}  {SECRETS}\n");
        assert!(lire_empreintes(&bon).is_ok());
        assert!(lire_empreintes(&bon.replace(DONNEES, "autre.tar")).is_err());
        assert!(lire_empreintes(&bon.replace(&h, &"A".repeat(64))).is_err());
        assert!(lire_empreintes(&format!("{bon}en trop\n")).is_err());
    }

    struct Faux(std::collections::BTreeMap<String, u32>);

    impl Systeme for Faux {
        fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
            Ok(self.0.get(nom).copied())
        }
        fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok([GROUPE_COMPTES, FACTEUR].contains(&groupe).then_some(999))
        }
        fn creer_utilisateur(&mut self, nom: &str, _shell: &str, _groupe: &str) -> Result<(), Erreur> {
            self.0.insert(nom.to_owned(), 1001);
            Ok(())
        }
        fn donner(&self, _chemin: &Path, _uid: u32, _gid: u32) -> Result<(), Erreur> {
            Ok(())
        }
    }

    fn ecrire(racine: &Path, chemin: &str, contenu: &str) {
        let p = racine.join(chemin);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, contenu).unwrap();
    }

    fn lire(racine: &Path, chemin: &str) -> String {
        std::fs::read_to_string(racine.join(chemin)).unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn sauvegarde_puis_restauration_sur_un_serveur_neuf() {
        use std::os::unix::fs::PermissionsExt as _;
        let ancien = tempfile::tempdir().unwrap();
        let a = ancien.path();
        let depot = "srv/plisur/comptes/dupont/sortie/cabinet/0123456789abcdef0123456789abcdef.age";
        for (c, t) in [
            ("etc/plisur/comptes/dupont.txt", "reception = non\n"),
            ("etc/plisur/comptes/cabinet.txt", "reception = oui\n"),
            ("etc/plisur/cles/dupont", "ssh-ed25519 AAAA plisur:dupont\n"),
            ("etc/plisur/facteur/cle_accuses", "CLE PRIVEE DES ACCUSES\n"),
            ("etc/plisur/facteur/cle_accuses.nouvelle", "CLE PRIVEE D'UNE ROTATION INTERROMPUE\n"),
            ("etc/plisur/facteur/cle_accuses.pub", "plisur-accuses-hybride:public\n"),
            (depot, "chiffré"),
            ("var/lib/plisur/journal/journal.txt", "maillon 1\n"),
            ("etc/ssh/ssh_host_ed25519_key", "ANCIENNE CLE D'HOTE\n"),
            ("etc/ssh/ssh_host_ed25519_key.pub", "ssh-ed25519 ANCIENNE\n"),
            ("etc/ssh/sshd_config", "réécrit par plisur-admin ssh installer\n"),
        ] {
            ecrire(a, c, t);
        }
        // Comme sur un vrai serveur : une clé privée n'est lisible que de son propriétaire (l'archive le vérifie).
        for (c, m) in [("etc/plisur/facteur/cle_accuses", 0o400), ("etc/ssh/ssh_host_ed25519_key", 0o600)] {
            std::fs::set_permissions(a.join(c), std::fs::Permissions::from_mode(m)).unwrap();
        }
        let travail = tempfile::tempdir().unwrap();
        let sauv = travail.path().join("sauvegarde");
        sauvegarder(&Emplacements { racine: a.to_owned() }, &sauv).unwrap();
        assert!(sauvegarder(&Emplacements { racine: a.to_owned() }, &sauv).is_err(), "jamais par-dessus");
        for f in [DONNEES, SECRETS, EMPREINTES] {
            assert_eq!(std::fs::metadata(sauv.join(f)).unwrap().permissions().mode() & 0o777, 0o600, "{f}");
        }
        let donnees = tar(&["--list", "--file", sauv.join(DONNEES).to_str().unwrap()]).unwrap();
        assert!(donnees.contains(depot) && donnees.contains("etc/plisur/facteur/cle_accuses.pub"));
        assert!(!donnees.contains("cle_accuses.nouvelle"), "clé d'une rotation interrompue : {donnees}");
        assert!(!donnees.lines().any(|l| l == CLE_ACCUSES) && !donnees.contains("ssh_host"), "{donnees}");
        let secrets = tar(&["--list", "--file", sauv.join(SECRETS).to_str().unwrap()]).unwrap();
        assert_eq!(
            secrets.lines().collect::<Vec<_>>(),
            [CLE_ACCUSES, "etc/ssh/ssh_host_ed25519_key", "etc/ssh/ssh_host_ed25519_key.pub"]
        );

        let neuf = tempfile::tempdir().unwrap();
        let b = neuf.path();
        ecrire(b, "etc/ssh/ssh_host_ed25519_key", "CLE D'HOTE DU SERVEUR NEUF\n");
        // Ce que le paquet vient de créer : la clé des accusés, jamais utilisée.
        ecrire(b, CLE_ACCUSES, "CLE NEUVE, JAMAIS UTILISEE\n");
        ecrire(b, CLE_ACCUSES_PUB, "plisur-accuses-hybride:neuve\n");
        let mut sys = Faux(std::collections::BTreeMap::new());
        let fait = restaurer(&Emplacements { racine: b.to_owned() }, &sauv, &mut sys, false).unwrap();
        assert!(fait.iter().any(|l| l.contains("jamais utilisée")), "{fait:?}");
        assert_eq!(lire(b, CLE_ACCUSES_PUB), "plisur-accuses-hybride:public\n");
        assert_eq!(sys.0.keys().collect::<Vec<_>>(), ["cabinet", "dupont"]);
        assert_eq!(lire(b, depot), "chiffré");
        assert_eq!(lire(b, CLE_ACCUSES), "CLE PRIVEE DES ACCUSES\n");
        assert_eq!(
            lire(b, "etc/ssh/ssh_host_ed25519_key"),
            "ANCIENNE CLE D'HOTE\n",
            "les clients reconnaissent le serveur"
        );
        assert_eq!(lire(b, "var/lib/plisur/journal/journal.txt"), "maillon 1\n");
        // ce « journal » n'en est pas un : la restauration se fait, sans marque, et le dit
        assert!(fait.iter().any(|l| l.starts_with("AVERT") && l.contains("marque de restauration")), "{fait:?}");
        assert!(!b.join(crate::copie_journal::RESTAURATION.trim_start_matches('/')).exists());
        assert!(
            !b.join("etc/ssh/sshd_config").exists(),
            "la configuration d'OpenSSH se régénère, elle ne se restaure pas"
        );

        // Une seconde fois : le serveur n'est plus neuf, rien ne change.
        let e = restaurer(&Emplacements { racine: b.to_owned() }, &sauv, &mut sys, false).unwrap_err();
        assert!(e.to_string().contains("pas neuf"), "{e}");

        // Une clé des accusés qui a déjà tourné (anciennes clés) n'est jamais remplacée.
        let tourne = tempfile::tempdir().unwrap();
        ecrire(tourne.path(), CLE_ACCUSES, "CLE EN SERVICE\n");
        ecrire(tourne.path(), &format!("{ANCIENNES}/1.pub"), "plisur-accuses-hybride:ancienne\n");
        let e =
            restaurer(&Emplacements { racine: tourne.path().to_owned() }, &sauv, &mut Faux(Default::default()), false)
                .unwrap_err();
        assert!(e.to_string().contains("anciennes"), "{e}");
        assert_eq!(lire(tourne.path(), CLE_ACCUSES), "CLE EN SERVICE\n");

        // Une machine dont la copie distante a déjà été alimentée n'est pas neuve (#59).
        let alimentee = tempfile::tempdir().unwrap();
        ecrire(alimentee.path(), "var/lib/plisur/journal_envoye", "4\n");
        let e = restaurer(
            &Emplacements { racine: alimentee.path().to_owned() },
            &sauv,
            &mut Faux(Default::default()),
            false,
        )
        .unwrap_err();
        assert!(e.to_string().contains("copie distante"), "{e}");

        // Une archive retouchée n'est jamais extraite.
        let autre = tempfile::tempdir().unwrap();
        let mut octets = std::fs::read(sauv.join(DONNEES)).unwrap();
        octets[600] ^= 1;
        std::fs::write(sauv.join(DONNEES), octets).unwrap();
        let e =
            restaurer(&Emplacements { racine: autre.path().to_owned() }, &sauv, &mut Faux(Default::default()), false)
                .unwrap_err();
        assert!(e.to_string().contains("empreinte"), "{e}");
        assert_eq!(std::fs::read_dir(autre.path()).unwrap().count(), 0, "rien extrait");
    }

    #[test]
    fn marque_de_restauration_notee_d_apres_le_journal_restaure() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(noter_restauration(d.path()).unwrap(), None, "pas de journal, pas de marque");
        let chemin = d.path().join("var/lib/plisur/journal/journal.txt");
        std::fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        let mut j = plisur_facteur::journal::Journal::ouvrir(&chemin).unwrap();
        for n in 1u8..=2 {
            let remise = plisur_facteur::journal::Remise {
                id: format!("{n:02x}").repeat(16),
                deposant: "dupont".into(),
                destinataire: "cabinet".into(),
                taille: 10,
                sha256: format!("{n:064x}"),
                sha256_manifeste: format!("{:064x}", u16::from(n).saturating_add(500)),
                classique: false,
            };
            j.ajouter(remise, 1_798_000_000).unwrap();
        }
        drop(j);
        let ligne = noter_restauration(d.path()).unwrap().unwrap();
        let fichier = d.path().join(crate::copie_journal::RESTAURATION.trim_start_matches('/'));
        let texte = std::fs::read_to_string(fichier).unwrap();
        let marque = crate::copie_journal::lire_marque(Some(&texte)).unwrap().unwrap();
        let lu = plisur_facteur::journal::lire(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
        assert_eq!((marque.tete, marque.empreinte.as_str()), lu.tete());
        assert!(ligne.contains(&format!("--restauration {}", marque.restauration)), "{ligne}");
    }

    /// Contre-relecture du 24/12, C5 : un dossier de Plisur mis sur un autre disque par un lien ne donne pas une
    /// sauvegarde vide qui se dirait réussie ; les dépôts en cours n'y entrent pas.
    #[cfg(unix)]
    #[test]
    fn sauvegarde_refusee_si_un_dossier_est_un_lien_et_sans_depots_en_cours() {
        use std::os::unix::fs::PermissionsExt as _;
        let fabriquer = |a: &Path| {
            for (c, t) in [
                ("etc/plisur/comptes/dupont.txt", "reception = non\n"),
                ("etc/plisur/facteur/cle_accuses", "CLE PRIVEE DES ACCUSES\n"),
                ("var/lib/plisur/journal/journal.txt", "maillon 1\n"),
                ("etc/ssh/ssh_host_ed25519_key", "CLE D'HOTE\n"),
            ] {
                ecrire(a, c, t);
            }
            for (c, m) in [("etc/plisur/facteur/cle_accuses", 0o400), ("etc/ssh/ssh_host_ed25519_key", 0o600)] {
                std::fs::set_permissions(a.join(c), std::fs::Permissions::from_mode(m)).unwrap();
            }
        };
        let ancien = tempfile::tempdir().unwrap();
        let a = ancien.path();
        fabriquer(a);
        ecrire(a, "autre_disque/dupont/sortie/cabinet/0123456789abcdef0123456789abcdef.age", "chiffré");
        std::fs::create_dir_all(a.join("srv/plisur")).unwrap();
        std::os::unix::fs::symlink(a.join("autre_disque"), a.join("srv/plisur/comptes")).unwrap();
        let travail = tempfile::tempdir().unwrap();
        let refus =
            sauvegarder(&Emplacements { racine: a.to_owned() }, &travail.path().join("s")).unwrap_err().to_string();
        assert!(refus.contains("ne se restaurerait pas"), "{refus}");

        let propre = tempfile::tempdir().unwrap();
        let b = propre.path();
        fabriquer(b);
        ecrire(b, "srv/plisur/comptes/dupont/sortie/cabinet/0123456789abcdef0123456789abcdef.age", "chiffré");
        ecrire(b, "srv/plisur/comptes/dupont/sortie/cabinet/fedcba9876543210fedcba9876543210.age.partiel", "en cours");
        let sauv = travail.path().join("s2");
        sauvegarder(&Emplacements { racine: b.to_owned() }, &sauv).unwrap();
        let liste = tar(&["--list", "--file", sauv.join(DONNEES).to_str().unwrap()]).unwrap();
        assert!(liste.contains("0123456789abcdef0123456789abcdef.age") && !liste.contains(".partiel"), "{liste}");
    }

    #[test]
    fn comptes_depuis_les_profils() {
        let n: Vec<String> = [
            "etc/plisur/comptes/",
            "etc/plisur/comptes/dupont.txt",
            "etc/plisur/comptes/cabinet.txt",
            "etc/plisur/cles/dupont",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        assert_eq!(comptes(&n).unwrap(), ["cabinet", "dupont"]);
        assert!(comptes(&["etc/plisur/comptes/Pas Bon.txt".to_owned()]).is_err());
    }
}
