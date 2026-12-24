//! Ce qui touche au système : utilisateurs, propriétaires, écriture des fichiers.

use std::io::{self, Write as _};
use std::path::Path;

use crate::Erreur;

/// Opérations du système dont `plisur-admin` a besoin.
pub trait Systeme {
    /// UID de l'utilisateur `nom`, s'il existe.
    fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur>;
    /// GID du groupe `groupe`, s'il existe.
    fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur>;
    /// Crée l'utilisateur : sans dossier personnel, mot de passe `*` (aucun mot de passe possible, compte actif :
    /// constat C5), `shell` en shell de connexion, `groupe` en groupe principal.
    fn creer_utilisateur(&mut self, nom: &str, shell: &str, groupe: &str) -> Result<(), Erreur>;
    /// Recrée l'utilisateur `nom` avec l'UID `uid`, celui que gardent son espace et ses dépôts, et pour le reste comme
    /// [`Systeme::creer_utilisateur`]. Pour un conteneur relancé depuis une image neuve : `/etc/passwd` est dans
    /// l'image, pas dans un volume, et les comptes y manquent (guide de l'administrateur, § 11).
    fn recreer_utilisateur(&mut self, _nom: &str, _shell: &str, _groupe: &str, _uid: u32) -> Result<(), Erreur> {
        Err(Erreur::new("recréer un utilisateur avec son UID : impossible sur ce système"))
    }
    /// Donne `chemin` à `uid:gid`.
    fn donner(&self, chemin: &Path, uid: u32, gid: u32) -> Result<(), Erreur>;
    /// Propriétaire de `chemin` (sans suivre un lien) : `(uid, gid)`.
    fn proprietaire(&self, chemin: &Path) -> Result<(u32, u32), Erreur> {
        proprietaire_reel(chemin)
    }
    /// Crée le groupe système `groupe`.
    fn creer_groupe(&mut self, groupe: &str) -> Result<(), Erreur> {
        lancer_outil("/usr/sbin/groupadd", &["--system", groupe])
    }
    /// Membres secondaires de `groupe` (quatrième champ de `/etc/group`).
    fn membres(&self, groupe: &str) -> Result<Vec<String>, Erreur> {
        let group = std::fs::read_to_string("/etc/group").map_err(|e| Erreur::new(format!("/etc/group : {e}")))?;
        Ok(membres_de(&group, groupe))
    }
    /// Ajoute `nom` au groupe `groupe` (groupe secondaire) ou l'en retire ; rien si c'est déjà le cas.
    fn appartenance(&mut self, nom: &str, groupe: &str, membre: bool) -> Result<bool, Erreur> {
        if self.membres(groupe)?.iter().any(|m| m == nom) == membre {
            return Ok(false);
        }
        let action = if membre { "--add" } else { "--delete" };
        lancer_outil("/usr/bin/gpasswd", &[action, nom, groupe])?;
        Ok(true)
    }
}

/// Membres secondaires de `groupe` dans un texte au format de `/etc/group`.
pub fn membres_de(fichier: &str, groupe: &str) -> Vec<String> {
    fichier
        .lines()
        .find_map(|ligne| {
            let mut champs = ligne.split(':');
            (champs.next() == Some(groupe)).then_some(())?;
            champs.nth(2).map(|m| m.split(',').filter(|n| !n.is_empty()).map(str::to_owned).collect())
        })
        .unwrap_or_default()
}

/// Lance un outil du système (chemin absolu, environnement vidé) ; sa sortie d'erreur fait le message d'échec.
fn lancer_outil(programme: &str, args: &[&str]) -> Result<(), Erreur> {
    let sortie = std::process::Command::new(programme)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
        .map_err(|e| Erreur::new(format!("{programme} : {e}")))?;
    if sortie.status.success() {
        Ok(())
    } else {
        Err(Erreur::new(format!("{programme} a échoué : {}", String::from_utf8_lossy(&sortie.stderr).trim())))
    }
}

#[cfg(unix)]
fn proprietaire_reel(chemin: &Path) -> Result<(u32, u32), Erreur> {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::symlink_metadata(chemin).map(|m| (m.uid(), m.gid())).map_err(|e| erreur_io(chemin, &e))
}

#[cfg(not(unix))]
fn proprietaire_reel(chemin: &Path) -> Result<(u32, u32), Erreur> {
    Err(Erreur::new(format!("{} : propriétaire illisible hors Unix", chemin.display())))
}

/// Le vrai système : `/etc/passwd`, `/etc/group`, `useradd`.
#[derive(Debug, Default)]
pub struct SystemeReel;

/// Champ 3 (identifiant) de la ligne de `fichier` dont le champ 1 vaut `nom` (format de `/etc/passwd` et `/etc/group`).
pub fn identifiant(fichier: &str, nom: &str) -> Option<u32> {
    fichier.lines().find_map(|ligne| {
        let mut champs = ligne.split(':');
        (champs.next() == Some(nom)).then_some(())?;
        champs.nth(1)?.parse().ok()
    })
}

impl Systeme for SystemeReel {
    fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
        let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| Erreur::new(format!("/etc/passwd : {e}")))?;
        Ok(identifiant(&passwd, nom))
    }

    fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
        let group = std::fs::read_to_string("/etc/group").map_err(|e| Erreur::new(format!("/etc/group : {e}")))?;
        Ok(identifiant(&group, groupe))
    }

    fn creer_utilisateur(&mut self, nom: &str, shell: &str, groupe: &str) -> Result<(), Erreur> {
        let sortie = std::process::Command::new("/usr/sbin/useradd")
            .args(["--no-create-home", "--home-dir", "/nonexistent", "--shell", shell, "--gid", groupe])
            .args(["--password", "*", nom])
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .output()
            .map_err(|e| Erreur::new(format!("useradd : {e}")))?;
        if sortie.status.success() {
            Ok(())
        } else {
            Err(Erreur::new(format!("useradd a échoué : {}", String::from_utf8_lossy(&sortie.stderr).trim())))
        }
    }

    fn recreer_utilisateur(&mut self, nom: &str, shell: &str, groupe: &str, uid: u32) -> Result<(), Erreur> {
        let uid = uid.to_string();
        // Sans --non-unique : useradd refuse un UID déjà pris par un autre utilisateur.
        let options = ["--no-create-home", "--home-dir", "/nonexistent", "--shell", shell, "--gid", groupe];
        let mut args = options.to_vec();
        args.extend(["--uid", uid.as_str(), "--password", "*", nom]);
        lancer_outil("/usr/sbin/useradd", &args)
    }

    #[cfg(unix)]
    fn donner(&self, chemin: &Path, uid: u32, gid: u32) -> Result<(), Erreur> {
        SansLien::ouvrir(chemin)?.donner(uid, gid).map_err(|e| erreur_io(chemin, &e))
    }

    #[cfg(not(unix))]
    fn donner(&self, chemin: &Path, _uid: u32, _gid: u32) -> Result<(), Erreur> {
        Err(Erreur::new(format!("{} : propriétaire non réglable hors Unix", chemin.display())))
    }
}

fn erreur_io(chemin: &Path, e: &io::Error) -> Erreur {
    Erreur::new(format!("{} : {e}", chemin.display()))
}

/// Un fichier ou un dossier ouvert sans suivre aucun lien symbolique, à aucun niveau du chemin (relecture du 23/12,
/// M2). Les espaces et les boîtes appartiennent aux comptes : un lien qu'un compte y aurait posé ne doit pas faire régler
/// par root les droits ou le propriétaire d'un fichier du système. Les droits et le propriétaire se règlent ensuite sur
/// ce qui a été ouvert, pas sur un chemin qui aurait pu changer entre-temps. Ni FIFO, ni socket, ni périphérique.
#[cfg(unix)]
struct SansLien {
    fichier: std::fs::File,
    /// Ouvert en `O_PATH`, qui ne demande aucun droit de lecture (root sans CAP_DAC_OVERRIDE : constat C7) : les droits
    /// et le propriétaire se règlent alors par `/proc/self/fd`, qui désigne ce même fichier.
    chemin_seul: bool,
}

#[cfg(unix)]
impl SansLien {
    fn ouvrir(chemin: &Path) -> Result<Self, Erreur> {
        use rustix::fs::{AtFlags, CWD, FileType, Mode, OFlags, fstat, openat, statat};
        use rustix::io::Errno;
        use std::ffi::OsStr;
        use std::os::fd::OwnedFd;
        use std::path::Component;
        let erreur = |e: Errno| {
            let detail = if e == Errno::LOOP || e == Errno::NOTDIR {
                "lien symbolique, ou fichier là où un dossier était attendu : refusé".to_owned()
            } else {
                io::Error::from(e).to_string()
            };
            Erreur::new(format!("{} : {detail}", chemin.display()))
        };
        let (mut absolu, mut noms) = (false, Vec::new());
        for partie in chemin.components() {
            match partie {
                Component::RootDir => absolu = true,
                Component::CurDir => {}
                Component::Normal(nom) => noms.push(nom),
                Component::ParentDir | Component::Prefix(_) => {
                    return Err(Erreur::new(format!("{} : « .. » refusé", chemin.display())));
                }
            }
        }
        let Some((dernier, parents)) = noms.split_last() else {
            return Err(Erreur::new(format!("{} : chemin vide", chemin.display())));
        };
        // Un lien posé par root dans un dossier que seul root peut modifier (`/srv` mis sur un autre disque, par
        // exemple) est suivi ; tout autre lien est refusé.
        let lien_de_root = |dossier: &OwnedFd, nom: &OsStr| {
            let (Ok(lien), Ok(parent)) = (statat(dossier, nom, AtFlags::SYMLINK_NOFOLLOW), fstat(dossier)) else {
                return false;
            };
            FileType::from_raw_mode(lien.st_mode) == FileType::Symlink
                && lien.st_uid == 0
                && parent.st_uid == 0
                && parent.st_mode & 0o022 == 0
        };
        let ouvrir_dans = |dossier: &OwnedFd, nom: &OsStr, drapeaux: OFlags| match openat(
            dossier,
            nom,
            drapeaux | OFlags::NOFOLLOW,
            Mode::empty(),
        ) {
            Err(e) if (e == Errno::LOOP || e == Errno::NOTDIR) && lien_de_root(dossier, nom) => {
                openat(dossier, nom, drapeaux, Mode::empty())
            }
            autre => autre,
        };
        let traverser = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let mut dossier = openat(CWD, if absolu { "/" } else { "." }, traverser, Mode::empty()).map_err(erreur)?;
        for nom in parents {
            let suivant = ouvrir_dans(&dossier, nom, traverser).map_err(erreur)?;
            dossier = suivant;
        }
        let lecture = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
        let (fd, chemin_seul) = match ouvrir_dans(&dossier, dernier, lecture) {
            Ok(fd) => (fd, false),
            Err(e) if e == Errno::ACCESS => {
                let seul = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
                (openat(&dossier, *dernier, seul, Mode::empty()).map_err(erreur)?, true)
            }
            Err(e) => return Err(erreur(e)),
        };
        let fichier = std::fs::File::from(fd);
        let sorte = fichier.metadata().map_err(|e| erreur_io(chemin, &e))?.file_type();
        if !(sorte.is_dir() || sorte.is_file()) {
            return Err(Erreur::new(format!(
                "{} : ni fichier ni dossier (lien symbolique, FIFO, socket…) : refusé",
                chemin.display()
            )));
        }
        Ok(Self { fichier, chemin_seul })
    }

    fn par_proc(&self) -> String {
        use std::os::fd::AsRawFd as _;
        format!("/proc/self/fd/{}", self.fichier.as_raw_fd())
    }

    fn mode(&self) -> io::Result<u32> {
        use std::os::unix::fs::PermissionsExt as _;
        Ok(self.fichier.metadata()?.permissions().mode() & 0o7777)
    }

    fn regler(&self, mode: u32) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let droits = std::fs::Permissions::from_mode(mode);
        if self.chemin_seul {
            std::fs::set_permissions(self.par_proc(), droits)
        } else {
            self.fichier.set_permissions(droits)
        }
    }

    fn donner(&self, uid: u32, gid: u32) -> io::Result<()> {
        if self.chemin_seul {
            std::os::unix::fs::chown(self.par_proc(), Some(uid), Some(gid))
        } else {
            std::os::unix::fs::fchown(&self.fichier, Some(uid), Some(gid))
        }
    }
}

/// Écrit un fichier qui ne doit pas exister (droits `mode`), synchronisé sur le disque.
pub fn ecrire_nouveau(chemin: &Path, contenu: &str, mode: u32) -> Result<(), Erreur> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let mut f = options.open(chemin).map_err(|e| erreur_io(chemin, &e))?;
    let ecrit = f.write_all(contenu.as_bytes()).and_then(|()| f.sync_all());
    // Le masque de création (umask) a pu retirer des droits : on pose exactement ceux voulus, sur le fichier ouvert.
    #[cfg(unix)]
    let ecrit = ecrit.and_then(|()| {
        use std::os::unix::fs::PermissionsExt as _;
        f.set_permissions(std::fs::Permissions::from_mode(mode))
    });
    ecrit.map_err(|e| {
        // Ce fichier vient d'être créé ici : à moitié écrit, il ne ferait que gêner la tentative suivante.
        let _ = std::fs::remove_file(chemin);
        erreur_io(chemin, &e)
    })
}

/// Met un dossier sur le disque : un fichier créé ou renommé dedans survit alors à une coupure. Sans effet hors Unix.
pub fn synchroniser_dossier(chemin: &Path) -> Result<(), Erreur> {
    #[cfg(unix)]
    std::fs::File::open(chemin).and_then(|d| d.sync_all()).map_err(|e| erreur_io(chemin, &e))?;
    #[cfg(not(unix))]
    let _ = chemin;
    Ok(())
}

/// Remplace un fichier d'un coup : écriture d'un fichier voisin, puis renommage (jamais de fichier à moitié écrit). Un
/// voisin laissé par une coupure est effacé d'abord : il bloquerait toutes les écritures suivantes, fermeture du service
/// et révocations comprises.
pub fn ecrire_remplacer(chemin: &Path, contenu: &str, mode: u32) -> Result<(), Erreur> {
    let nom = chemin.file_name().ok_or_else(|| Erreur::new(format!("{} : pas un fichier", chemin.display())))?;
    let mut voisin = std::ffi::OsString::from(".");
    voisin.push(nom);
    voisin.push(".nouveau");
    let temporaire = chemin.with_file_name(voisin);
    match std::fs::remove_file(&temporaire) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(erreur_io(&temporaire, &e)),
    }
    ecrire_nouveau(&temporaire, contenu, mode)?;
    std::fs::rename(&temporaire, chemin).map_err(|e| {
        let _ = std::fs::remove_file(&temporaire);
        erreur_io(chemin, &e)
    })?;
    match chemin.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(dossier) => synchroniser_dossier(dossier),
        None => Ok(()),
    }
}

/// Crée un dossier s'il manque, avec ces droits ; refuse un lien symbolique ou un fichier à sa place.
pub fn dossier(chemin: &Path, mode: u32) -> Result<(), Erreur> {
    match std::fs::symlink_metadata(chemin) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(Erreur::new(format!("{} existe et n'est pas un dossier", chemin.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::create_dir(chemin).map_err(|e| erreur_io(chemin, &e))?;
            regler_droits(chemin, mode)
        }
        Err(e) => Err(erreur_io(chemin, &e)),
    }
}

/// Comme [`dossier`], en créant d'abord les dossiers parents qui manquent (`/srv/plisur` au premier compte).
pub fn dossier_et_parents(chemin: &Path, mode: u32) -> Result<(), Erreur> {
    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent).map_err(|e| erreur_io(parent, &e))?;
    }
    dossier(chemin, mode)
}

/// Crée un dossier qui ne doit pas exister.
pub fn dossier_nouveau(chemin: &Path, mode: u32) -> Result<(), Erreur> {
    std::fs::create_dir(chemin).map_err(|e| erreur_io(chemin, &e))?;
    regler_droits(chemin, mode)
}

/// Exige que `chemin` ait exactement `mode`, en le reposant au besoin. Une boîte doit garder 2770 : sans le bit setgid,
/// les fichiers déposés prennent le groupe du déposant et le facteur ne peut plus les lire. Root le perd sans bruit
/// quand il n'est pas membre du groupe du dossier et n'a pas la capacité CAP_FSETID (conteneur lancé avec trop peu de
/// capacités) : constat du 22/12, trouvé par l'essai de l'image du serveur.
#[cfg(unix)]
pub fn exiger_mode(chemin: &Path, mode: u32) -> Result<(), Erreur> {
    let ouvert = SansLien::ouvrir(chemin)?;
    let lire = || ouvert.mode().map_err(|e| erreur_io(chemin, &e));
    if lire()? != mode {
        ouvert.regler(mode).map_err(|e| erreur_io(chemin, &e))?;
    }
    let obtenu = lire()?;
    if obtenu == mode {
        Ok(())
    } else {
        Err(Erreur::new(format!(
            "{} en {obtenu:04o} au lieu de {mode:04o} : le noyau a retiré le bit setgid, probablement faute de la \
             capacité CAP_FSETID (conteneur lancé avec trop peu de capacités ?) ; sans lui, le facteur ne pourrait pas \
             lire les dépôts",
            chemin.display()
        )))
    }
}

/// Hors Unix : rien à exiger (Plisur côté serveur n'existe que sous Linux).
#[cfg(not(unix))]
pub fn exiger_mode(_chemin: &Path, _mode: u32) -> Result<(), Erreur> {
    Ok(())
}

/// Règle les droits de `chemin`, sans vérifier (pour un dossier à bit setgid : [`exiger_mode`]). Aucun lien suivi, à
/// aucun niveau du chemin (M2).
#[cfg(unix)]
pub fn regler_droits(chemin: &Path, mode: u32) -> Result<(), Erreur> {
    SansLien::ouvrir(chemin)?.regler(mode).map_err(|e| erreur_io(chemin, &e))
}

/// Hors Unix : rien à régler.
#[cfg(not(unix))]
pub fn regler_droits(_chemin: &Path, _mode: u32) -> Result<(), Erreur> {
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn identifiants() {
        let passwd =
            "root:x:0:0:root:/root:/bin/bash\ndupont:x:1001:999::/nonexistent:/usr/libexec/plisur/plisur-sftp\n";
        assert_eq!(identifiant(passwd, "dupont"), Some(1001));
        assert_eq!(identifiant(passwd, "root"), Some(0));
        assert_eq!(identifiant(passwd, "dupon"), None);
        assert_eq!(identifiant("plisur-comptes:x:999:\n", "plisur-comptes"), Some(999));
        assert_eq!(identifiant("casse:x:abc:\n", "casse"), None);
    }

    use std::os::unix::fs::PermissionsExt as _;

    fn mode(p: &Path) -> u32 {
        std::fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
    }

    /// Relecture du 24/12 : un voisin laissé par une coupure bloquait toute écriture suivante (fermeture, révocation).
    #[test]
    fn voisin_laisse_par_une_coupure_ne_bloque_rien() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("revoques.txt");
        std::fs::write(d.path().join(".revoques.txt.nouveau"), b"dup").unwrap();
        ecrire_remplacer(&f, "dupont\n", 0o644).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "dupont\n");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1, "aucun reste");
        // Un renommage impossible ne laisse rien non plus.
        let dossier = d.path().join("occupe");
        std::fs::create_dir_all(dossier.join("x")).unwrap();
        assert!(ecrire_remplacer(&dossier, "x", 0o644).is_err());
        assert!(!d.path().join(".occupe.nouveau").exists());
    }

    /// Un lien posé par un compte : à son UID quand l'essai tourne en root (dans le conteneur de construction).
    fn lien_d_un_compte(cible: &Path, lien: &Path) {
        std::os::unix::fs::symlink(cible, lien).unwrap();
        let _ = std::os::unix::fs::lchown(lien, Some(1000), Some(1000));
    }

    /// Relecture du 23/12, M2 : les droits et le propriétaire ne se règlent jamais à travers un lien d'un compte, ni
    /// au bout du chemin ni au milieu ; ni sur une socket.
    #[test]
    fn aucun_lien_d_un_compte_suivi() {
        let d = tempfile::tempdir().unwrap();
        let systeme = d.path().join("shadow");
        std::fs::write(&systeme, b"secret").unwrap();
        std::fs::set_permissions(&systeme, std::fs::Permissions::from_mode(0o600)).unwrap();
        let dossier_du_systeme = d.path().join("etc");
        std::fs::create_dir(&dossier_du_systeme).unwrap();
        std::fs::set_permissions(&dossier_du_systeme, std::fs::Permissions::from_mode(0o700)).unwrap();
        let boite = d.path().join("sortie");
        std::fs::create_dir(&boite).unwrap();
        lien_d_un_compte(&systeme, &boite.join("cabinet"));
        lien_d_un_compte(&dossier_du_systeme, &boite.join("vers_etc"));

        for chemin in [boite.join("cabinet"), boite.join("vers_etc"), boite.join("vers_etc/.")] {
            assert!(regler_droits(&chemin, 0o2770).is_err(), "{}", chemin.display());
            assert!(exiger_mode(&chemin, 0o2770).is_err(), "{}", chemin.display());
            assert!(SystemeReel.donner(&chemin, 1000, 1000).is_err(), "{}", chemin.display());
        }
        std::fs::write(dossier_du_systeme.join("passwd"), b"root").unwrap();
        assert!(regler_droits(&boite.join("vers_etc/passwd"), 0o666).is_err(), "lien au milieu du chemin");
        assert_eq!(mode(&systeme), 0o600);
        assert_eq!(mode(&dossier_du_systeme), 0o700);
        assert_eq!(mode(&dossier_du_systeme.join("passwd")) & 0o002, 0);

        let _socket = std::os::unix::net::UnixListener::bind(boite.join("s")).unwrap();
        assert!(regler_droits(&boite.join("s"), 0o777).is_err(), "socket");
        assert!(regler_droits(&d.path().join("sortie/../shadow"), 0o777).is_err(), "« .. »");

        // Le travail ordinaire continue : un dossier et un fichier, au bout d'un chemin sans lien.
        exiger_mode(&boite, 0o2770).unwrap();
        assert_eq!(mode(&boite), 0o2770);
        regler_droits(&systeme, 0o640).unwrap();
        assert_eq!(mode(&systeme), 0o640);
    }

    /// Un lien posé par root dans un dossier que seul root modifie (`/srv` sur un autre disque) est suivi. Essayé
    /// seulement en root, le seul cas où un tel lien existe.
    #[test]
    fn lien_de_root_suivi() {
        use std::os::unix::fs::MetadataExt as _;
        let d = tempfile::tempdir().unwrap();
        if std::fs::metadata(d.path()).unwrap().uid() != 0 {
            return;
        }
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        let disque = d.path().join("disque");
        std::fs::create_dir(&disque).unwrap();
        std::fs::create_dir(disque.join("comptes")).unwrap();
        std::os::unix::fs::symlink(&disque, d.path().join("srv")).unwrap();
        exiger_mode(&d.path().join("srv/comptes"), 0o2770).unwrap();
        assert_eq!(mode(&disque.join("comptes")), 0o2770);
    }
}
