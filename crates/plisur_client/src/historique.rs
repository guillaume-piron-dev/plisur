//! Les fichiers reçus et ouverts sur ce poste, pour l'écran Reçus (`historique_recus.txt` dans le dossier du client).
//! Rien de secret : date, expéditeur, taille, chemin, et deux marques (déposé sans le client ; arrivé par la dérogation
//! D9). Le fichier est réécrit d'un coup à chaque ouverture, les 1 000 derniers seulement.
//!
//! Une ligne par fichier : `plisur-recu v2 <date> <A|B> <PQ|D9> <taille> <envoi> <expéditeur> <chemin> <envoyé le>`,
//! l'expéditeur et le chemin en base64 (URL, sans remplissage) : ni espace ni fin de ligne à échapper. Les lignes `v1`,
//! d'avant, n'ont pas le dernier champ ; elles se lisent toujours. Une ligne illisible est comptée et sautée, jamais
//! devinée.
//!
//! À côté, `recus_ouverts.txt` : les envois des reçus que l'utilisateur a déjà ouverts, affichés ou enregistrés depuis
//! la fenêtre (état « Ouvert » de l'écran Reçus ; les autres sont « Nouveau »), une ligne `plisur-ouvert v1 <envoi>`
//! chacun, les 1 000 derniers. Seule la fenêtre l'écrit : l'agent et `plisur recevoir`, qui ajoutent à l'historique,
//! n'y touchent pas.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::Erreur;
use crate::dossier;
use crate::ouverture::{Ouvert, Ouverture};

/// Nom du fichier, dans le dossier du client.
pub const FICHIER: &str = "historique_recus.txt";
/// Entrées gardées au plus.
pub const GARDEES: usize = 1000;
/// Historique lu au plus : 16 Mio, bien plus que [`GARDEES`] lignes aux chemins les plus longs (4 Kio, en base64).
const TAILLE_MAX: u64 = 1 << 24;
const ENTETE: &str = "plisur-recu v1";
const ENTETE_V2: &str = "plisur-recu v2";
/// Fichier des reçus déjà ouverts depuis la fenêtre, dans le dossier du client.
pub const FICHIER_OUVERTS: &str = "recus_ouverts.txt";
const ENTETE_OUVERT: &str = "plisur-ouvert v1";

/// Un identifiant d'envoi tel que l'historique le garde : 1 à 128 caractères ASCII visibles.
fn envoi_valide(envoi: &str) -> bool {
    !envoi.is_empty() && envoi.len() <= 128 && envoi.bytes().all(|b| b.is_ascii_graphic())
}

/// Un fichier reçu et ouvert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recu {
    /// Heure de l'ouverture (secondes depuis 1970, UTC).
    pub le: u64,
    /// Où il a été écrit.
    pub chemin: PathBuf,
    /// Expéditeur : contact (mode B) ou compte du déposant (mode A).
    pub de: String,
    /// Taille en octets.
    pub taille: u64,
    /// Identifiant de l'envoi.
    pub envoi: String,
    /// Déposé sans le client (mode A) : sans signature de l'expéditeur.
    pub mode_a: bool,
    /// Au moins une partie est arrivée par la dérogation D9, sans échange de clés post-quantique.
    pub classique: bool,
    /// Quand il a été envoyé ou déposé, si on le sait (secondes depuis 1970, UTC).
    pub envoye_le: Option<u64>,
}

impl Recu {
    /// Le reçu d'un fichier ouvert à l'heure `le`.
    pub fn de_l_ouvert(o: &Ouvert, le: u64) -> Recu {
        Recu {
            le,
            chemin: o.chemin.clone(),
            de: o.de.clone(),
            taille: o.taille,
            envoi: o.envoi.clone(),
            mode_a: o.mode_a,
            classique: o.classique,
            envoye_le: o.envoye_le,
        }
    }

    pub(crate) fn ligne(&self) -> String {
        format!(
            "{} {} {} {} {} {} {} {}{}\n",
            if self.envoye_le.is_some() { ENTETE_V2 } else { ENTETE },
            self.le,
            if self.mode_a { "A" } else { "B" },
            if self.classique { "D9" } else { "PQ" },
            self.taille,
            self.envoi,
            URL_SAFE_NO_PAD.encode(self.de.as_bytes()),
            URL_SAFE_NO_PAD.encode(self.chemin.to_string_lossy().as_bytes()),
            self.envoye_le.map(|e| format!(" {e}")).unwrap_or_default(),
        )
    }

    pub(crate) fn depuis_ligne(ligne: &str) -> Option<Recu> {
        let (reste, envoye_le) = match ligne.strip_prefix(ENTETE_V2) {
            Some(r) => {
                let (r, envoye) = r.strip_prefix(' ')?.rsplit_once(' ')?;
                (r, Some(chiffres(envoye)?))
            }
            None => (ligne.strip_prefix(ENTETE)?.strip_prefix(' ')?, None),
        };
        let champs: Vec<&str> = reste.split(' ').collect();
        let [le, mode, transport, taille, envoi, de, chemin] = champs.as_slice() else { return None };
        let texte = |b64: &str| String::from_utf8(URL_SAFE_NO_PAD.decode(b64).ok()?).ok();
        let recu = Recu {
            le: chiffres(le)?,
            mode_a: match *mode {
                "A" => true,
                "B" => false,
                _ => return None,
            },
            classique: match *transport {
                "D9" => true,
                "PQ" => false,
                _ => return None,
            },
            taille: chiffres(taille)?,
            envoi: envoi_valide(envoi).then(|| (*envoi).to_owned())?,
            de: texte(de).filter(|d| !d.is_empty() && !d.chars().any(char::is_control))?,
            chemin: PathBuf::from(texte(chemin).filter(|c| !c.is_empty() && !c.chars().any(char::is_control))?),
            envoye_le,
        };
        // Une seule écriture par contenu.
        (recu.ligne().strip_suffix('\n') == Some(ligne)).then_some(recu)
    }
}

fn chiffres(s: &str) -> Option<u64> {
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0')))
        .then(|| s.parse().ok())
        .flatten()
}

/// Ce que contient l'historique : les reçus, du plus ancien au plus récent, et le nombre de lignes illisibles sautées.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Historique {
    /// Les reçus.
    pub recus: Vec<Recu>,
    /// Lignes illisibles, sautées.
    pub illisibles: usize,
}

/// Lit l'historique (vide s'il n'existe pas encore).
pub fn lire(dossier_client: &Path) -> Result<Historique, Erreur> {
    let f = dossier_client.join(FICHIER);
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(Historique::default());
    }
    Ok(depuis_texte(&dossier::lire_au_plus(&f, TAILLE_MAX)?))
}

/// Relit le texte de l'historique : une ligne par reçu ; une ligne illisible est comptée et sautée, jamais devinée.
pub(crate) fn depuis_texte(texte: &str) -> Historique {
    let mut h = Historique::default();
    for ligne in texte.lines().filter(|l| !l.is_empty()) {
        match Recu::depuis_ligne(ligne) {
            Some(r) => h.recus.push(r),
            None => h.illisibles = h.illisibles.saturating_add(1),
        }
    }
    h
}

/// Ajoute des reçus à la fin de l'historique, en ne gardant que les [`GARDEES`] derniers.
pub fn noter(dossier_client: &Path, nouveaux: &[Recu]) -> Result<(), Erreur> {
    if nouveaux.is_empty() {
        return Ok(());
    }
    dossier::preparer(dossier_client)?;
    let mut recus = lire(dossier_client)?.recus;
    recus.extend_from_slice(nouveaux);
    let debut = recus.len().saturating_sub(GARDEES);
    let texte: String = recus.iter().skip(debut).map(Recu::ligne).collect();
    dossier::ecrire_prive(&dossier_client.join(FICHIER), texte.as_bytes(), false)
}

/// Note les fichiers d'une ouverture, par le serveur ou depuis un dossier (clé USB, partage), datés de maintenant :
/// l'écran Reçus les montre de la même façon, bandeau D9 compris.
pub fn noter_ouverture(dossier_client: &Path, ouverture: &Ouverture) -> Result<(), Erreur> {
    let le = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let recus: Vec<Recu> = ouverture.ouverts.iter().map(|o| Recu::de_l_ouvert(o, le)).collect();
    noter(dossier_client, &recus)
}

/// La ligne de `recus_ouverts.txt` pour l'envoi `envoi`.
pub(crate) fn ligne_ouvert(envoi: &str) -> String {
    format!("{ENTETE_OUVERT} {envoi}\n")
}

/// Relit `recus_ouverts.txt` : les envois, dans l'ordre, et le nombre de lignes illisibles (sautées, jamais devinées).
pub(crate) fn ouverts_depuis_texte(texte: &str) -> (Vec<String>, usize) {
    let (mut envois, mut illisibles) = (Vec::new(), 0usize);
    for ligne in texte.lines().filter(|l| !l.is_empty()) {
        match ligne.strip_prefix(ENTETE_OUVERT).and_then(|r| r.strip_prefix(' ')).filter(|e| envoi_valide(e)) {
            Some(e) => envois.push(e.to_owned()),
            None => illisibles = illisibles.saturating_add(1),
        }
    }
    (envois, illisibles)
}

fn lire_ouverts(dossier_client: &Path) -> Result<Vec<String>, Erreur> {
    let f = dossier_client.join(FICHIER_OUVERTS);
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(Vec::new());
    }
    Ok(ouverts_depuis_texte(&dossier::lire_au_plus(&f, 1 << 20)?).0)
}

/// Les envois des reçus déjà ouverts depuis la fenêtre (vide si aucun).
pub fn ouverts(dossier_client: &Path) -> Result<BTreeSet<String>, Erreur> {
    Ok(lire_ouverts(dossier_client)?.into_iter().collect())
}

/// Note que le reçu de l'envoi `envoi` a été ouvert (ou affiché, ou enregistré ailleurs) : il n'est plus « Nouveau ».
pub fn marquer_ouvert(dossier_client: &Path, envoi: &str) -> Result<(), Erreur> {
    if !envoi_valide(envoi) {
        return Err(Erreur::new("identifiant d'envoi invalide"));
    }
    let mut envois = lire_ouverts(dossier_client)?;
    if envois.iter().any(|e| e == envoi) {
        return Ok(());
    }
    envois.push(envoi.to_owned());
    let debut = envois.len().saturating_sub(GARDEES);
    let texte: String = envois.iter().skip(debut).map(|e| ligne_ouvert(e)).collect();
    dossier::preparer(dossier_client)?;
    dossier::ecrire_prive(&dossier_client.join(FICHIER_OUVERTS), texte.as_bytes(), false)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    fn recu(i: u64, classique: bool) -> Recu {
        Recu {
            le: 1_766_000_000 + i,
            chemin: PathBuf::from(format!("/tmp/reçus/bilan {i}.pdf")),
            de: "Cabinet Martin".into(),
            taille: 1234 + i,
            envoi: format!("{i:032x}"),
            mode_a: i.is_multiple_of(2),
            classique,
            envoye_le: i.is_multiple_of(3).then_some(1_765_000_000 + i),
        }
    }

    #[test]
    fn une_ouverture_est_notee_telle_quelle() {
        let d = tempfile::tempdir().unwrap();
        let ouvert = Ouvert {
            chemin: PathBuf::from("/tmp/reçus/devis.pdf"),
            de: "Atelier".into(),
            taille: 4096,
            envoi: format!("{:032x}", 7),
            fichiers: Vec::new(),
            mode_a: false,
            classique: true,
            envoye_le: Some(1_765_000_000),
            origine: crate::ouverture::Origine::Serveur,
            deja_ouvert_le: None,
        };
        noter_ouverture(d.path(), &Ouverture::default()).unwrap();
        assert!(!d.path().join(FICHIER).exists(), "rien d'ouvert : rien d'écrit");
        noter_ouverture(d.path(), &Ouverture { ouverts: vec![ouvert.clone()], ..Ouverture::default() }).unwrap();
        let h = lire(d.path()).unwrap();
        assert_eq!(h.recus.len(), 1);
        let r = &h.recus[0];
        assert_eq!(
            (&r.chemin, &r.de, r.taille, &r.envoi, r.mode_a, r.classique),
            (&ouvert.chemin, &ouvert.de, ouvert.taille, &ouvert.envoi, false, true)
        );
        assert!(r.le > 1_766_000_000, "daté de maintenant");
    }

    #[test]
    fn ouverts_notes_une_fois_bornes_et_illisibles_sautes() {
        let d = tempfile::tempdir().unwrap();
        assert!(ouverts(d.path()).unwrap().is_empty());
        let (a, b) = (format!("{:032x}", 1), format!("{:032x}", 2));
        marquer_ouvert(d.path(), &a).unwrap();
        marquer_ouvert(d.path(), &a).unwrap();
        marquer_ouvert(d.path(), &b).unwrap();
        assert_eq!(ouverts(d.path()).unwrap(), BTreeSet::from([a.clone(), b.clone()]));
        let texte = std::fs::read_to_string(d.path().join(FICHIER_OUVERTS)).unwrap();
        assert_eq!(texte, format!("{}{}", ligne_ouvert(&a), ligne_ouvert(&b)), "une ligne par envoi");
        for mauvais in ["", "a b", "é", &"x".repeat(129)] {
            assert!(marquer_ouvert(d.path(), mauvais).is_err(), "{mauvais}");
        }
        let (e, illisibles) = ouverts_depuis_texte(&format!(
            "{}plisur-ouvert v2 x\nplisur-ouvert v1 \nplisur-ouvert v1 a b\n",
            ligne_ouvert(&a)
        ));
        assert_eq!((e, illisibles), (vec![a], 3));
        let beaucoup: String = (2..1100).map(|i| ligne_ouvert(&format!("{i:032x}"))).collect();
        std::fs::write(d.path().join(FICHIER_OUVERTS), beaucoup).unwrap();
        marquer_ouvert(d.path(), &format!("{:032x}", 1100)).unwrap();
        let o = ouverts(d.path()).unwrap();
        assert_eq!(o.len(), GARDEES);
        assert!(o.contains(&format!("{:032x}", 1100)) && !o.contains(&b), "les plus anciens partent");
    }

    #[test]
    fn relu_a_l_identique_et_borne() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(lire(d.path()).unwrap(), Historique::default());
        noter(d.path(), &[recu(1, false), recu(2, true)]).unwrap();
        let h = lire(d.path()).unwrap();
        assert_eq!(h.recus, vec![recu(1, false), recu(2, true)]);
        assert_eq!(h.illisibles, 0);
        let beaucoup: Vec<Recu> = (3..1100).map(|i| recu(i, false)).collect();
        noter(d.path(), &beaucoup).unwrap();
        let h = lire(d.path()).unwrap();
        assert_eq!(h.recus.len(), GARDEES);
        assert_eq!(h.recus.last().unwrap(), &recu(1099, false));
    }

    #[test]
    fn ligne_illisible_sautee_jamais_devinee() {
        let r = recu(7, true);
        let l = r.ligne();
        let l = l.strip_suffix('\n').unwrap();
        assert_eq!(Recu::depuis_ligne(l), Some(r));
        for mauvaise in [
            l.replacen("D9", "d9", 1),
            l.replacen(" B ", " C ", 1),
            l.replacen("plisur-recu v1", "plisur-recu v2", 1),
            format!("{l} en_trop"),
            l.replacen(" 1766000007 ", " 01766000007 ", 1),
            l.replacen(" 1766000007 ", " -1 ", 1),
            format!("{l}="),
            String::new(),
        ] {
            assert_eq!(Recu::depuis_ligne(&mauvaise), None, "{mauvaise}");
        }
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(FICHIER), format!("{l}\nn'importe quoi\n{l}\n")).unwrap();
        let h = lire(d.path()).unwrap();
        assert_eq!((h.recus.len(), h.illisibles), (2, 1));
    }
}
