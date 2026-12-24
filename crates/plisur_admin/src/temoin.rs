//! Contrôle 6 du doc 10 § 4 : aucun clair sur le disque. Un témoin éphémère dépose, par le vrai stockage de
//! `plisur-sftp` et sur le même disque que les comptes, un fichier au contenu unique ; le contrôle vérifie qu'il n'en
//! reste que du chiffré (`age`, enveloppe ML-KEM), puis que ce contenu n'apparaît dans aucun fichier écrit depuis le
//! début de l'essai, sous l'espace de Plisur et dans les dossiers temporaires. Le témoin vit dans un dossier caché à
//! côté des comptes (`.temoin-<hasard>`), que le facteur ne parcourt pas ; il est effacé à la fin, réussite ou non.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use plisur_sftp::{Depot as _, DepotTermine as _, Manifeste, Stockage as _, Zone};
use plisur_stockage::{Configuration, StockageDisque};
use sha2::{Digest as _, Sha256};

use crate::verifier::{Constat, Niveau};

const DEPOSANT: &str = "temoin";
const DESTINATAIRE: &str = "temoin-boite";
/// Taille du contenu déposé.
const TAILLE: usize = 256 * 1024;
/// Fichiers plus gros : lus par morceaux.
const MORCEAU: usize = 1 << 20;

fn constat(niveau: Niveau, detail: impl Into<String>) -> Constat {
    Constat { niveau, controle: "temoin", detail: detail.into() }
}

/// Efface le dossier du témoin quoi qu'il arrive.
struct Nettoyage(PathBuf);

impl Drop for Nettoyage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un contenu unique et ce qu'on y cherchera : une marque lisible en tête, et un extrait brut du milieu.
fn contenu(graine: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let marque: String = Sha256::digest(graine).iter().map(|o| format!("{o:02x}")).collect();
    let marque = format!("PLISUR-TEMOIN-{marque}");
    let mut c = marque.clone().into_bytes();
    let mut bloc = Sha256::digest(marque.as_bytes()).to_vec();
    while c.len() < TAILLE {
        bloc = Sha256::digest(&bloc).to_vec();
        c.extend_from_slice(&bloc);
    }
    c.truncate(TAILLE);
    let extrait = c.get(TAILLE / 2..TAILLE / 2 + 64).map(<[u8]>::to_vec).unwrap_or_default();
    (c, vec![marque.into_bytes(), extrait])
}

fn contient(f: &mut impl std::io::Read, aiguilles: &[Vec<u8>]) -> bool {
    let plus_longue = aiguilles.iter().map(Vec::len).max().unwrap_or(0);
    let mut reste: Vec<u8> = Vec::new();
    let mut tampon = vec![0u8; MORCEAU];
    loop {
        let n = match f.read(&mut tampon) {
            Ok(0) | Err(_) => return false,
            Ok(n) => n,
        };
        reste.extend_from_slice(tampon.get(..n).unwrap_or_default());
        if aiguilles.iter().any(|a| !a.is_empty() && reste.windows(a.len()).any(|w| w == a.as_slice())) {
            return true;
        }
        let garder = reste.len().saturating_sub(plus_longue);
        reste.drain(..garder);
    }
}

/// Fichiers ordinaires écrits depuis `depuis` sous `dossiers` (sans suivre de lien) qui contiennent une des aiguilles ;
/// et le nombre de fichiers examinés.
pub fn chercher(dossiers: &[&Path], depuis: SystemTime, aiguilles: &[Vec<u8>]) -> (Vec<PathBuf>, usize) {
    let mut trouves = Vec::new();
    let mut examines = 0usize;
    let mut a_voir: Vec<PathBuf> = dossiers.iter().map(|d| d.to_path_buf()).collect();
    while let Some(d) = a_voir.pop() {
        let Ok(entrees) = std::fs::read_dir(&d) else { continue };
        for e in entrees.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                a_voir.push(e.path());
            } else if t.is_file() {
                let recent = e.metadata().ok().and_then(|m| m.modified().ok()).is_some_and(|m| m >= depuis);
                if !recent {
                    continue;
                }
                examines = examines.saturating_add(1);
                if let Ok(mut f) = std::fs::File::open(e.path())
                    && contient(&mut f, aiguilles)
                {
                    trouves.push(e.path());
                }
            }
        }
    }
    trouves.sort();
    (trouves, examines)
}

fn deposer(base: &Path, clair: &[u8]) -> Result<(), String> {
    let config = base.join("config");
    let comptes = base.join("comptes");
    for d in ["comptes", "relations", "destinataires"] {
        std::fs::create_dir_all(config.join(d)).map_err(|e| format!("{} : {e}", config.display()))?;
    }
    std::fs::create_dir_all(comptes.join(DEPOSANT).join("sortie").join(DESTINATAIRE))
        .map_err(|e| format!("{} : {e}", comptes.display()))?;
    let identite = age::pq::Identity::generate();
    let ecrire = |chemin: PathBuf, texte: String| {
        std::fs::write(&chemin, texte).map_err(|e| format!("{} : {e}", chemin.display()))
    };
    ecrire(
        config.join("comptes").join(format!("{DEPOSANT}.txt")),
        format!("reception = non\nplisur = non\ntaille_max_depot = {TAILLE}\n"),
    )?;
    ecrire(
        config.join("comptes").join(format!("{DESTINATAIRE}.txt")),
        format!("reception = oui\nplisur = non\ntaille_max_depot = {TAILLE}\n"),
    )?;
    ecrire(config.join("relations").join(format!("{DEPOSANT}.txt")), format!("{DESTINATAIRE}\n"))?;
    ecrire(config.join("destinataires").join(format!("{DESTINATAIRE}.txt")), format!("{}\n", identite.to_public()))?;
    let mut s = StockageDisque::new(DEPOSANT, &comptes, Configuration::new(&config)).map_err(|e| e.message)?;
    let mut d = s.ouvrir_depot(Zone::Envoyer, DESTINATAIRE).map_err(|e| e.message)?;
    for morceau in clair.chunks(32 * 1024) {
        d.ecrire(morceau).map_err(|e| e.message)?;
    }
    let t = d.terminer().map_err(|e| e.message)?;
    let taille = u64::try_from(clair.len()).map_err(|_| "taille".to_owned())?;
    t.remettre(&Manifeste { nom: "temoin.bin".into(), taille, date_modification: None }).map_err(|e| e.message)
}

/// Ce que le dépôt a laissé dans la boîte : exactement un contenu `<id>.age` chiffré pour un destinataire ML-KEM et son
/// manifeste chiffré.
fn verifier_boite(boite: &Path) -> Result<(), String> {
    let mut noms: Vec<String> = std::fs::read_dir(boite)
        .map_err(|e| format!("{} : {e}", boite.display()))?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .collect();
    noms.sort();
    let manifestes: Vec<&String> = noms.iter().filter(|n| n.ends_with(".manifeste.age")).collect();
    let contenus: Vec<&String> =
        noms.iter().filter(|n| n.ends_with(".age") && !n.ends_with(".manifeste.age")).collect();
    let ([manifeste], [contenu], 2) = (manifestes.as_slice(), contenus.as_slice(), noms.len()) else {
        return Err(format!(
            "{} fichier(s) dans la boîte au lieu d'un contenu et de son manifeste : {}",
            noms.len(),
            noms.join(", ")
        ));
    };
    for n in [manifeste, contenu] {
        let mut debut = vec![0u8; 4096];
        let lu = std::fs::File::open(boite.join(n))
            .and_then(|mut f| f.read(&mut debut))
            .map_err(|e| format!("{n} : {e}"))?;
        let debut = debut.get(..lu).unwrap_or_default();
        let age = debut.starts_with(b"age-encryption.org/v1\n");
        let pq = debut.windows(b"-> mlkem768x25519 ".len()).any(|w| w == b"-> mlkem768x25519 ");
        if !age || !pq {
            return Err(format!("{n} n'est pas chiffré pour un destinataire post-quantique (age, ML-KEM)"));
        }
    }
    Ok(())
}

/// Le contrôle : dépôt témoin sous `comptes/../.temoin-…`, puis recherche du clair dans `ou` (l'espace de Plisur, les
/// dossiers temporaires).
pub fn controler(comptes: &Path, ou: &[&Path]) -> Constat {
    let Some(espace) = comptes.parent() else {
        return constat(Niveau::Avertissement, "espace des comptes sans parent");
    };
    let identite = age::pq::Identity::generate();
    let graine = identite.to_public().to_string();
    let hasard: String = Sha256::digest(graine.as_bytes()).iter().take(6).map(|o| format!("{o:02x}")).collect();
    let base = espace.join(format!(".temoin-{hasard}"));
    if let Err(e) = std::fs::create_dir(&base) {
        return constat(Niveau::Avertissement, format!("dépôt témoin impossible : {} : {e}", base.display()));
    }
    let _nettoyage = Nettoyage(base.clone());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700));
    }
    let debut = SystemTime::now().checked_sub(Duration::from_secs(2)).unwrap_or(SystemTime::UNIX_EPOCH);
    let (clair, aiguilles) = contenu(graine.as_bytes());
    if let Err(e) = deposer(&base, &clair) {
        return constat(Niveau::Avertissement, format!("dépôt témoin impossible : {e}"));
    }
    if let Err(e) = verifier_boite(&base.join("comptes").join(DEPOSANT).join("sortie").join(DESTINATAIRE)) {
        return constat(Niveau::Critique, format!("dépôt témoin : {e}"));
    }
    let mut dossiers = vec![espace];
    dossiers.extend_from_slice(ou);
    let (trouves, examines) = chercher(&dossiers, debut, &aiguilles);
    if trouves.is_empty() {
        constat(
            Niveau::Ok,
            format!(
                "dépôt témoin : seul du chiffré (age, ML-KEM) ; aucun clair dans {examines} fichier(s) écrit(s) pendant l'essai"
            ),
        )
    } else {
        constat(
            Niveau::Critique,
            format!(
                "CLAIR SUR LE DISQUE : le contenu du témoin est dans {}",
                trouves.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
            ),
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn temoin_chiffre_sans_clair_et_rien_ne_reste() {
        let d = tempfile::tempdir().unwrap();
        let comptes = d.path().join("srv/plisur/comptes");
        std::fs::create_dir_all(&comptes).unwrap();
        let tmp = d.path().join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        let c = controler(&comptes, &[&tmp]);
        assert_eq!(c.niveau, Niveau::Ok, "{}", c.detail);
        assert!(c.detail.contains("aucun clair"), "{}", c.detail);
        let restes: Vec<_> =
            std::fs::read_dir(d.path().join("srv/plisur")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(restes, ["comptes"], "le témoin est effacé");
    }

    #[test]
    fn clair_ecrit_ailleurs_trouve() {
        let d = tempfile::tempdir().unwrap();
        let (clair, aiguilles) = contenu(b"graine");
        let debut = SystemTime::now().checked_sub(Duration::from_secs(2)).unwrap();
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        std::fs::write(d.path().join("a/b/fuite.bin"), [b"avant".as_slice(), &clair[1000..TAILLE - 1000]].concat())
            .unwrap();
        std::fs::write(d.path().join("a/sain.bin"), b"rien").unwrap();
        let (trouves, examines) = chercher(&[d.path()], debut, &aiguilles);
        assert_eq!(trouves, [d.path().join("a/b/fuite.bin")]);
        assert_eq!(examines, 2);
        // Un fichier plus ancien que l'essai n'est pas lu.
        let (trouves, _) = chercher(&[d.path()], SystemTime::now() + Duration::from_secs(60), &aiguilles);
        assert!(trouves.is_empty());
    }

    #[test]
    fn marque_coupee_entre_deux_morceaux_trouvee() {
        let aiguille = b"PLISUR-TEMOIN-abc".to_vec();
        let mut donnees = vec![b'x'; MORCEAU - 5];
        donnees.extend_from_slice(&aiguille);
        donnees.extend_from_slice(b"fin");
        assert!(contient(&mut donnees.as_slice(), &[aiguille]));
    }
}
