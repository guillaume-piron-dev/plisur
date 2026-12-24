//! Où le client range ses fichiers, et comment il les écrit.
//!
//! Dossier : `--dossier`, sinon `PLISUR_DOSSIER`, sinon le dossier de données de l'utilisateur (`%APPDATA%\Plisur`
//! sous Windows, `~/Library/Application Support/Plisur` sous macOS, `$XDG_DATA_HOME/plisur` ou
//! `~/.local/share/plisur` ailleurs). Chaque fichier est écrit à côté puis mis à sa place d'un coup : jamais à moitié
//! écrit. Sous Unix, dossiers en 0700 et fichiers en 0600 ; sous Windows, le profil de l'utilisateur, et les secrets
//! (identité, clé SSH) protégés en plus par DPAPI : ils ne s'ouvrent que dans la session Windows de l'utilisateur, sur
//! ce poste ([`ecrire_secret`]).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use zeroize::Zeroizing;

use crate::Erreur;

/// Dossier des données du client par défaut, s'il se détermine.
pub fn par_defaut() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("PLISUR_DOSSIER").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    du_compte()
}

/// Le dossier de données du compte (`%APPDATA%\Plisur`, `~/.local/share/plisur`…), sans tenir compte de
/// `PLISUR_DOSSIER` : l'écran s'en sert pour savoir si on l'a lancé sur un autre dossier.
pub fn du_compte() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Plisur"));
    }
    let maison = std::env::var_os("HOME").filter(|d| !d.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return maison.map(|m| m.join("Library").join("Application Support").join("Plisur"));
    }
    std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join("plisur"))
        .or_else(|| maison.map(|m| m.join(".local").join("share").join("plisur")))
}

fn erreur(chemin: &Path, e: &std::io::Error) -> Erreur {
    Erreur::new(format!("{} : {e}", chemin.display()))
}

/// Crée le dossier s'il manque (0700 sous Unix) ; refuse un lien symbolique.
pub fn preparer(dossier: &Path) -> Result<(), Erreur> {
    match std::fs::symlink_metadata(dossier) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(Erreur::new(format!("{} : un dossier est attendu", dossier.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut b = std::fs::DirBuilder::new();
            b.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                b.mode(0o700);
            }
            b.create(dossier).map_err(|e| erreur(dossier, &e))
        }
        Err(e) => Err(erreur(dossier, &e)),
    }
}

/// Écrit `contenu` dans `chemin`, réservé à l'utilisateur, d'un coup. Avec `nouveau`, refuse un fichier existant
/// (une identité n'est jamais écrasée).
pub fn ecrire_prive(chemin: &Path, contenu: &[u8], nouveau: bool) -> Result<(), Erreur> {
    if nouveau && std::fs::symlink_metadata(chemin).is_ok() {
        return Err(Erreur::new(format!("{} existe déjà : il n'est jamais écrasé", chemin.display())));
    }
    let nom = chemin.file_name().ok_or_else(|| Erreur::new(format!("{} : pas un fichier", chemin.display())))?;
    let mut voisin = std::ffi::OsString::from(".");
    voisin.push(nom);
    voisin.push(".nouveau");
    let temporaire = chemin.with_file_name(voisin);
    let _ = std::fs::remove_file(&temporaire);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut f = options.open(&temporaire).map_err(|e| erreur(&temporaire, &e))?;
    let ecrit = f.write_all(contenu).and_then(|()| f.sync_all()).map_err(|e| erreur(&temporaire, &e));
    drop(f);
    let pose = ecrit.and_then(|()| std::fs::rename(&temporaire, chemin).map_err(|e| erreur(chemin, &e)));
    if pose.is_err() {
        // Disque plein, renommage refusé : ne rien laisser à moitié écrit, un secret encore moins.
        let _ = std::fs::remove_file(&temporaire);
    }
    pose
}

/// Donne à `source` le nom `cible`, sans jamais remplacer un fichier, même créé à l'instant par un autre programme :
/// `AlreadyExists` alors, et `source` reste. Les deux sont sur le même volume.
pub fn placer(source: &Path, cible: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(source, cible) {
        // Le fichier a ses deux noms ; il perd le premier. S'il ne peut pas (tenu ouvert), rien n'est fait.
        Ok(()) => std::fs::remove_file(source).inspect_err(|_| {
            let _ = std::fs::remove_file(cible);
        }),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        // Volume sans liens (FAT, exFAT, certains partages) : le nom est réservé par un fichier vide, à nous seuls, que
        // le renommage remplace.
        Err(_) => {
            drop(std::fs::OpenOptions::new().write(true).create_new(true).open(cible)?);
            std::fs::rename(source, cible).inspect_err(|_| {
                let _ = std::fs::remove_file(cible);
            })
        }
    }
}

/// Première ligne d'un secret protégé par Windows (DPAPI) ; la seconde est le contenu protégé, en base64.
pub const ENTETE_DPAPI: &str = "plisur-dpapi v1";

/// Écrit un secret : sous Windows, protégé par DPAPI (portée de l'utilisateur) ; ailleurs, réservé à l'utilisateur
/// (0600). Avec `nouveau`, refuse un fichier existant.
pub fn ecrire_secret(chemin: &Path, contenu: &[u8], nouveau: bool) -> Result<(), Erreur> {
    if !plisur_dpapi::DISPONIBLE {
        return ecrire_prive(chemin, contenu, nouveau);
    }
    let protege = plisur_dpapi::proteger(contenu).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    let texte = format!("{ENTETE_DPAPI}\n{}\n", base64::engine::general_purpose::STANDARD.encode(protege));
    ecrire_prive(chemin, texte.as_bytes(), nouveau)
}

/// Lit un secret écrit par [`ecrire_secret`]. Sous Windows, un secret encore en clair (écrit avant DPAPI) est rendu,
/// puis réécrit protégé.
pub fn lire_secret(chemin: &Path) -> Result<Zeroizing<String>, Erreur> {
    let (texte, protege) = ouvrir_secret(chemin)?;
    if plisur_dpapi::DISPONIBLE && !protege {
        ecrire_secret(chemin, texte.as_bytes(), false)?;
    }
    Ok(texte)
}

/// Lit un secret, protégé par Windows ou en clair, sans jamais le réécrire (une copie que l'utilisateur garde
/// ailleurs).
pub fn lire_secret_tel_quel(chemin: &Path) -> Result<Zeroizing<String>, Erreur> {
    ouvrir_secret(chemin).map(|(texte, _)| texte)
}

/// Le contenu d'un fichier de secret, et s'il était protégé.
fn ouvrir_secret(chemin: &Path) -> Result<(Zeroizing<String>, bool), Erreur> {
    let texte = Zeroizing::new(lire(chemin)?);
    let illisible = || Erreur::new(format!("{} : secret protégé illisible", chemin.display()));
    let Some(protege) = protege_dans(&texte).map_err(|()| illisible())? else { return Ok((texte, false)) };
    let clair = plisur_dpapi::ouvrir(&protege).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    let clair = std::str::from_utf8(&clair).map_err(|_| illisible())?;
    Ok((Zeroizing::new(clair.to_owned()), true))
}

/// Vrai si le fichier de secret `chemin` est protégé par Windows (DPAPI) ; faux s'il est en clair, illisible ou absent.
/// Pour le dire à l'écran (« Clé et récupération ») : rien n'est déchiffré.
pub fn protege_par_windows(chemin: &Path) -> bool {
    lire(chemin).map(Zeroizing::new).is_ok_and(|t| matches!(protege_dans(&t), Ok(Some(_))))
}

/// Ce que contient le texte d'un fichier de secret : `Some` (le contenu protégé) s'il est protégé par DPAPI, `None`
/// s'il est en clair ; refusé s'il commence par [`ENTETE_DPAPI`] sans avoir la forme écrite par [`ecrire_secret`].
pub(crate) fn protege_dans(texte: &str) -> Result<Option<Vec<u8>>, ()> {
    let Some(reste) = texte.strip_prefix(ENTETE_DPAPI) else { return Ok(None) };
    let b64 = reste.strip_prefix('\n').and_then(|r| r.strip_suffix('\n')).ok_or(())?;
    base64::engine::general_purpose::STANDARD.decode(b64).map(Some).map_err(|_| ())
}

/// Lit un fichier du client, sans suivre de lien symbolique, 64 Kio au plus.
pub fn lire(chemin: &Path) -> Result<String, Erreur> {
    lire_au_plus(chemin, 65_536)
}

/// Lit un fichier du client, sans suivre de lien symbolique, `max` octets au plus.
pub fn lire_au_plus(chemin: &Path, max: u64) -> Result<String, Erreur> {
    let m = std::fs::symlink_metadata(chemin).map_err(|e| erreur(chemin, &e))?;
    if !m.is_file() {
        return Err(Erreur::new(format!("{} : un fichier ordinaire est attendu", chemin.display())));
    }
    if m.len() > max {
        return Err(Erreur::new(format!("{} : trop long", chemin.display())));
    }
    std::fs::read_to_string(chemin).map_err(|e| erreur(chemin, &e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ecrit_d_un_coup_et_ne_reecrase_pas_une_identite() {
        let d = tempfile::tempdir().unwrap();
        let racine = d.path().join("plisur");
        preparer(&racine).unwrap();
        preparer(&racine).unwrap();
        let f = racine.join("a.txt");
        ecrire_prive(&f, b"un", true).unwrap();
        assert!(ecrire_prive(&f, b"deux", true).is_err());
        ecrire_prive(&f, b"deux", false).unwrap();
        assert_eq!(lire(&f).unwrap(), "deux");
        assert!(!racine.join(".a.txt.nouveau").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(&racine).unwrap().permissions().mode() & 0o777, 0o700);
        }
        assert!(preparer(&f).is_err(), "un fichier n'est pas un dossier");
    }

    #[test]
    fn placer_ne_remplace_jamais() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "neuf").unwrap();
        std::fs::write(&b, "ancien").unwrap();
        assert_eq!(placer(&a, &b).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!((std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap()), (b"neuf".to_vec(), b"ancien".to_vec()));
        std::fs::remove_file(&b).unwrap();
        placer(&a, &b).unwrap();
        assert!(!a.exists() && std::fs::read(&b).unwrap() == b"neuf");
        // Rien à placer : rien ne reste sous le nom demandé.
        assert!(placer(&a, &d.path().join("c")).is_err() && !d.path().join("c").exists());
    }

    #[test]
    fn secret_protege_sous_windows_et_ancien_clair_repris() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("secret.txt");
        ecrire_secret(&f, b"AGE-SECRET-KEY-PQ-1 essai\n", true).unwrap();
        assert!(ecrire_secret(&f, b"autre", true).is_err(), "jamais écrasé");
        assert_eq!(lire_secret(&f).unwrap().as_str(), "AGE-SECRET-KEY-PQ-1 essai\n");
        assert_eq!(protege_par_windows(&f), plisur_dpapi::DISPONIBLE);
        assert!(!protege_par_windows(&d.path().join("absent")));
        let disque = std::fs::read_to_string(&f).unwrap();
        assert_eq!(disque.starts_with(ENTETE_DPAPI), plisur_dpapi::DISPONIBLE);
        assert_eq!(disque.contains("AGE-SECRET-KEY"), !plisur_dpapi::DISPONIBLE, "le clair n'est pas sur le disque");
        // Un secret écrit en clair avant DPAPI : lu, puis réécrit protégé sous Windows.
        std::fs::write(&f, "ancien clair\n").unwrap();
        assert!(!protege_par_windows(&f), "en clair : dit tel quel");
        assert_eq!(lire_secret(&f).unwrap().as_str(), "ancien clair\n");
        assert_eq!(std::fs::read_to_string(&f).unwrap().starts_with(ENTETE_DPAPI), plisur_dpapi::DISPONIBLE);
        assert_eq!(lire_secret(&f).unwrap().as_str(), "ancien clair\n");
        // Protégé mais abîmé : refusé, jamais deviné.
        std::fs::write(&f, format!("{ENTETE_DPAPI}\nAAAA\n")).unwrap();
        assert!(lire_secret(&f).is_err());
    }
}
