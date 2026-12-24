//! Ouvrir ce qu'on a reçu en mode B : déchiffrer, vérifier la signature du manifeste avec la clé d'un contact
//! **vérifié**, vérifier que l'envoi nous était destiné, puis chaque morceau (empreinte, ordre, taille) et le fichier
//! entier avant de l'écrire (doc 05 § 3 et § 4). Rien n'est écrit tant que tout n'est pas vérifié : le fichier est
//! assemblé à côté puis mis à sa place. Un nom déjà pris n'est jamais écrasé.
//!
//! Deux passages sur les fichiers reçus : le premier ne lit que l'en-tête de chaque morceau (quel envoi, quel numéro),
//! le second déchiffre les morceaux d'un envoi un par un : la mémoire ne tient jamais plus d'un morceau.
//!
//! Ce qui arrive du serveur par SFTP vient par paires : `<id>.age` (le dépôt) et `<id>.manifeste.age` (le manifeste
//! que le serveur écrit pour chaque dépôt, doc 05 § 3). Un dépôt **mode A** (déposé sans le client, par WinSCP ou
//! OpenSSH, chiffré par le serveur) s'ouvre d'après ce manifeste : nom, taille et empreinte du clair vérifiés ; il n'est
//! signé par personne, et c'est dit. Un dépôt arrivé par la **dérogation D9** (sans échange post-quantique) porte
//! `transport: classique` dans ce manifeste : l'ouverture le signale, en mode A comme en mode B.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use plisur_signature::SignatureHybride;
use sha2::{Digest as _, Sha256};

use crate::carnet::{Carnet, Etat};
use crate::envoi::{DOMAINE_MANIFESTE, ENTETE_MANIFESTE, ENTETE_MORCEAU, MORCEAUX_MAX, Manifeste, hex};
use crate::identite::Identite;
use crate::nom::affichable;
use crate::nom::nom_de_fichier_valide;
use crate::texte::nombre;
use crate::{Erreur, dossier};

/// Taille d'un morceau au plus (le client en envoie de 8 Mio).
pub const TAILLE_MAX_MORCEAU: u64 = 64 * 1024 * 1024;
/// Taille d'un manifeste au plus.
pub const TAILLE_MAX_MANIFESTE: u64 = 8 * 1024 * 1024;
/// En-tête d'un morceau, au plus.
pub(crate) const TAILLE_MAX_ENTETE: usize = 512;

/// Un fichier ouvert et écrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ouvert {
    /// Où il a été écrit.
    pub chemin: PathBuf,
    /// Nom du contact qui l'a envoyé.
    pub de: String,
    /// Taille.
    pub taille: u64,
    /// Identifiant de l'envoi.
    pub envoi: String,
    /// Les fichiers reçus dont il est fait (manifeste puis morceaux, et leurs manifestes du serveur), pour les ranger
    /// une fois ouvert.
    pub fichiers: Vec<PathBuf>,
    /// Déposé sans le client (mode A) : chiffré par le serveur, sans signature de l'expéditeur.
    pub mode_a: bool,
    /// Au moins une partie est arrivée par la dérogation D9, sans échange de clés post-quantique.
    pub classique: bool,
}

/// Le manifeste que le serveur écrit pour chaque dépôt (`plisur_stockage`), chiffré pour le destinataire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifesteServeur {
    /// `A` (chiffré par le serveur) ou `B` (chiffré par le client).
    pub mode: char,
    /// Nom donné au dépôt (mode A : le nom du fichier ; mode B : le nom du morceau ou du manifeste d'envoi).
    pub nom: String,
    /// Octets reçus par le serveur.
    pub taille: u64,
    /// SHA-256 de ce que le serveur a reçu (le clair en mode A).
    pub sha256: String,
    /// Compte qui a déposé.
    pub deposant: String,
    /// Arrivé par la dérogation D9.
    pub classique: bool,
}

/// Relit un manifeste du serveur, champ par champ, dans l'ordre où il les écrit.
pub fn lire_manifeste_serveur(texte: &str) -> Result<ManifesteServeur, Erreur> {
    let illisible = || Erreur::new("manifeste du serveur illisible");
    let mut l = texte.strip_suffix('\n').ok_or_else(illisible)?.split('\n');
    if l.next() != Some(MANIFESTE_SERVEUR) {
        return Err(illisible());
    }
    let mut champ = |cle: &str| {
        l.next()
            .and_then(|x| x.strip_prefix(cle))
            .and_then(|x| x.strip_prefix(": "))
            .map(str::to_owned)
            .ok_or_else(illisible)
    };
    let mode = match champ("mode")?.as_str() {
        "A" => 'A',
        "B" => 'B',
        _ => return Err(illisible()),
    };
    let nom = champ("nom")?;
    let taille = nombre(&champ("taille")?).ok_or_else(illisible)?;
    let sha256 = champ("sha256")?;
    let deposant = champ("deposant")?;
    let _destinataire = champ("destinataire")?;
    nombre(&champ("depose_le")?).ok_or_else(illisible)?;
    let mut classique = false;
    let mut date = false;
    for reste in l {
        match reste.split_once(": ") {
            Some(("modifie_le", v)) if nombre(v).is_some_and(|n| u32::try_from(n).is_ok()) && !classique && !date => {
                date = true;
            }
            Some(("transport", "classique")) if !classique => classique = true,
            _ => return Err(illisible()),
        }
    }
    if sha256.len() != 64
        || !sha256.bytes().all(|b| b.is_ascii_hexdigit())
        || nom.is_empty()
        || !crate::ssh::compte_valide(&deposant)
    {
        return Err(illisible());
    }
    Ok(ManifesteServeur { mode, nom, taille, sha256, deposant, classique })
}

/// Ce qu'a fait [`ouvrir_dossier`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ouverture {
    /// Fichiers vérifiés et écrits.
    pub ouverts: Vec<Ouvert>,
    /// Envois incomplets (manifeste ou morceaux encore absents) : à rouvrir plus tard.
    pub incomplets: Vec<String>,
    /// Envois, dépôts ou fichiers refusés, pourquoi, et les fichiers reçus qui les composent : rien n'en est écrit.
    pub refuses: Vec<Refus>,
    /// Manifestes écrits par le serveur (un par dépôt reçu par SFTP), lus.
    pub manifestes_serveur: u64,
}

/// Un envoi, un dépôt ou un fichier refusé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refus {
    /// Ce qui est refusé : l'identifiant de l'envoi, `dépôt <id>`, `manifeste`, ou le chemin du fichier.
    pub quoi: String,
    /// Pourquoi.
    pub raison: String,
    /// Les fichiers reçus qui le composent, avec leurs manifestes du serveur : ce que `plisur ecarter` met de côté
    /// (#61, [`crate::ecart`]).
    pub fichiers: Vec<PathBuf>,
}

impl Refus {
    fn nouveau(quoi: impl Into<String>, raison: &dyn std::fmt::Display, fichiers: Vec<PathBuf>) -> Self {
        Self { quoi: quoi.into(), raison: raison.to_string(), fichiers }
    }
}

/// Les identités qui peuvent déchiffrer : celle du poste, et celle d'un kit de récupération s'il est donné.
type Cles<'a> = [&'a dyn age::Identity];

/// Taille la plus grande admise pour l'en-tête age d'un fichier reçu (#60). age 0.13 lit l'en-tête sans limite et
/// reprend son analyse depuis le début à chaque ligne (str4d/rage#572) : un expéditeur, ou un serveur compromis,
/// figerait sinon le client avec un en-tête énorme. Un bloc de destinataire post-quantique prend 1 556 octets :
/// 64 Kio en admettent 42 ; un compte en a au plus 32 côté serveur (`plisur_stockage::DESTINATAIRES_MAX`), un envoi
/// du mode B deux.
pub const EN_TETE_AGE_MAX: usize = 64 * 1024;

/// Nombre de lignes le plus grand admis pour cet en-tête (#60) : la borne de taille ne suffit pas, car age reprend son
/// analyse à chaque ligne et 64 Kio de lignes courtes coûtent encore quelques secondes (mesure du 24/12,
/// `revues/2026_12_24_age_pq.md`). Un en-tête de Plisur compte deux lignes par destinataire, plus deux.
pub const EN_TETE_AGE_LIGNES_MAX: usize = 256;

/// Début de tout fichier age.
pub(crate) const MAGIE_AGE: &[u8] = b"age-encryption.org/";

/// Où finit l'en-tête age qui ouvre `debut` (juste après la ligne du MAC, `--- …`), s'il y finit.
fn fin_en_tete_age(debut: &[u8]) -> Option<usize> {
    let ligne_mac = debut.windows(5).position(|w| w == b"\n--- ")?.checked_add(1)?;
    let fin = debut.get(ligne_mac..)?.iter().position(|&b| b == b'\n')?;
    ligne_mac.checked_add(fin)?.checked_add(1)
}

fn dechiffreur(cles: &Cles<'_>, chemin: &Path) -> Result<Box<dyn std::io::Read>, Erreur> {
    let f = std::fs::File::open(chemin).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
    dechiffreur_du_flux(cles, f, &chemin.display())
}

/// Le déchiffreur d'un flux quelconque ; `nom` désigne ce flux dans les messages d'erreur (le chemin du fichier lu).
/// Séparé de l'ouverture du fichier pour la cible de fuzzing `enveloppe_age`.
pub(crate) fn dechiffreur_du_flux<'f>(
    cles: &Cles<'_>,
    mut flux: impl std::io::Read + 'f,
    nom: &dyn std::fmt::Display,
) -> Result<Box<dyn std::io::Read + 'f>, Erreur> {
    // age n'est appelé que si l'en-tête tient entier dans les EN_TETE_AGE_MAX premiers octets (#60).
    let mut debut = Vec::new();
    (&mut flux)
        .take(u64::try_from(EN_TETE_AGE_MAX).unwrap_or(u64::MAX))
        .read_to_end(&mut debut)
        .map_err(|e| Erreur::new(format!("{nom} : {e}")))?;
    let en_tete = fin_en_tete_age(&debut)
        .and_then(|fin| debut.get(..fin))
        .filter(|e| e.iter().filter(|&&b| b == b'\n').count() <= EN_TETE_AGE_LIGNES_MAX);
    let Some(en_tete) = en_tete else {
        return Err(Erreur::new(if debut.starts_with(MAGIE_AGE) {
            format!("{nom} : en-tête age trop long (plus de 64 Kio ou de 256 lignes) : refusé")
        } else {
            format!("{nom} : pas un fichier age")
        }));
    };
    // L'en-tête seul d'abord, suivi de quoi lire les 16 octets du nonce : s'il lui manque quelque chose, age le refuse
    // ici. Sur le flux entier, il chercherait la fin de ligne qui manque dans tout le reste du fichier, en mémoire.
    age::Decryptor::new_buffered(en_tete.chain(&[0u8; 16][..]))
        .map_err(|_| Erreur::new(format!("{nom} : pas un fichier age")))?;
    // `new_buffered` lit l'en-tête ligne par ligne ; `new` le relisait à chaque octet demandé par l'analyseur.
    let entree = std::io::BufReader::new(std::io::Cursor::new(debut).chain(flux));
    let d = age::Decryptor::new_buffered(entree).map_err(|_| Erreur::new(format!("{nom} : pas un fichier age")))?;
    d.decrypt(cles.iter().copied())
        .map(|r| Box::new(r) as Box<dyn std::io::Read + 'f>)
        .map_err(|_| Erreur::new(format!("{nom} : pas chiffré pour vous")))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::panic)]
mod tests_en_tete_age {
    use super::{EN_TETE_AGE_LIGNES_MAX, EN_TETE_AGE_MAX, dechiffreur, fin_en_tete_age};
    use std::io::Read as _;

    fn erreur(r: Result<Box<dyn std::io::Read>, crate::Erreur>) -> String {
        match r {
            Ok(_) => panic!("refus attendu"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn en_tete_age_enorme_refuse_sans_appeler_age() {
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("enorme.age");
        // 200 000 blocs de destinataire vides : 2 Mo d'en-tête, que age 0.13 lirait en entier, en reprenant son analyse
        // à chaque ligne.
        let mut contenu = b"age-encryption.org/v1\n".to_vec();
        for _ in 0..200_000 {
            contenu.extend_from_slice(b"-> x\nAAAA\n");
        }
        contenu.extend_from_slice(b"--- AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n");
        std::fs::write(&chemin, &contenu).unwrap();
        let id = age::pq::Identity::generate();
        let cles: [&dyn age::Identity; 1] = [&id];
        let debut = std::time::Instant::now();
        let e = erreur(dechiffreur(&cles, &chemin));
        assert!(e.contains("en-tête age trop long"), "{e}");
        assert!(debut.elapsed() < std::time::Duration::from_secs(5), "{:?}", debut.elapsed());
    }

    #[test]
    fn en_tete_age_de_trop_de_lignes_refuse() {
        // Petit (3 Ko), mais fait de 300 blocs : sous la borne de taille, au-dessus de celle des lignes.
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("lignes.age");
        let mut contenu = b"age-encryption.org/v1\n".to_vec();
        for _ in 0..300 {
            contenu.extend_from_slice(b"-> x\nAAAA\n");
        }
        contenu.extend_from_slice(b"--- AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n");
        assert!(contenu.len() < EN_TETE_AGE_MAX);
        std::fs::write(&chemin, &contenu).unwrap();
        let id = age::pq::Identity::generate();
        let cles: [&dyn age::Identity; 1] = [&id];
        let e = erreur(dechiffreur(&cles, &chemin));
        assert!(e.contains("256 lignes"), "{e}");
    }

    #[test]
    fn pas_un_fichier_age() {
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("texte.age");
        std::fs::write(&chemin, b"bonjour\n--- pas age\n").unwrap();
        let id = age::pq::Identity::generate();
        let cles: [&dyn age::Identity; 1] = [&id];
        let e = erreur(dechiffreur(&cles, &chemin));
        assert!(e.contains("pas un fichier age"), "{e}");
    }

    #[test]
    fn quarante_destinataires_tiennent_dans_la_borne() {
        let ids: Vec<_> = (0..40).map(|_| age::pq::Identity::generate()).collect();
        let pour: Vec<_> = ids.iter().map(age::pq::Identity::to_public).collect();
        let chiffre = crate::envoi::chiffrer_pour(&pour, b"clair").unwrap();
        let fin = fin_en_tete_age(&chiffre).unwrap();
        assert!(fin < EN_TETE_AGE_MAX, "{fin}");
        let lignes = chiffre[..fin].iter().filter(|&&b| b == b'\n').count();
        assert!(lignes <= EN_TETE_AGE_LIGNES_MAX, "{lignes}");
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("quarante.age");
        std::fs::write(&chemin, &chiffre).unwrap();
        let mut clair = Vec::new();
        let cles: [&dyn age::Identity; 1] = [&ids[39]];
        dechiffreur(&cles, &chemin).unwrap().read_to_end(&mut clair).unwrap();
        assert_eq!(clair, b"clair");
    }

    /// Mesure pour #60, lancée à la main :
    /// `cargo test -p plisur_client --lib mesure_en_tete_age_sans_borne -- --ignored --nocapture`.
    /// Temps que met age seul, sans la borne, à lire des en-têtes de taille croissante : s'il double quand la taille
    /// double, la lecture est linéaire ; s'il quadruple, elle est quadratique.
    #[test]
    #[ignore = "mesure, lancée à la main"]
    fn mesure_en_tete_age_sans_borne() {
        for blocs in [1_000usize, 2_000, 4_000] {
            let mut contenu = b"age-encryption.org/v1\n".to_vec();
            for _ in 0..blocs {
                contenu.extend_from_slice(b"-> x\nAAAA\n");
            }
            contenu.extend_from_slice(b"--- AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n");
            let debut = std::time::Instant::now();
            let lu = age::Decryptor::new(&contenu[..]).is_ok();
            let new = debut.elapsed();
            let debut = std::time::Instant::now();
            let lu_tampon = age::Decryptor::new_buffered(&contenu[..]).is_ok();
            let new_buffered = debut.elapsed();
            println!(
                "MESURE {blocs} blocs, {} octets : new {new:?} ({lu}), new_buffered {new_buffered:?} ({lu_tampon})",
                contenu.len()
            );
        }
    }

    #[test]
    fn octets_apres_le_contenu_chiffre_refuses() {
        // age 0.13 lit le dernier bloc avec ce qui le suit : son étiquette ne correspond plus ; après un dernier bloc
        // plein (64 Kio), ce qui suit forme un bloc de trop (revues/2026_12_24_age_pq.md, corrigé le 24/12).
        let id = age::pq::Identity::generate();
        let cles: [&dyn age::Identity; 1] = [&id];
        let d = tempfile::tempdir().unwrap();
        for (n, clair) in [b"clair".to_vec(), vec![7u8; 64 * 1024]].into_iter().enumerate() {
            let mut chiffre = crate::envoi::chiffrer_pour(&[id.to_public()], &clair).unwrap();
            chiffre.extend_from_slice(b"queue ajoutee");
            let chemin = d.path().join(format!("queue{n}.age"));
            std::fs::write(&chemin, &chiffre).unwrap();
            let mut lu = Vec::new();
            assert!(
                dechiffreur(&cles, &chemin).unwrap().read_to_end(&mut lu).is_err(),
                "clair de {} octets",
                clair.len()
            );
        }
    }
}

/// Ce que dit l'en-tête d'un morceau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnteteMorceau {
    pub(crate) envoi: String,
    pub(crate) numero: u64,
    pub(crate) total: u64,
    pub(crate) taille: u64,
}

/// Un identifiant d'envoi ou de dépôt tel que l'expéditeur et le serveur le créent : 32 chiffres hexadécimaux
/// minuscules (128 bits), rien d'autre. Il sert à nommer des fichiers du poste (marques, temporaires) : choisi par un
/// expéditeur ou un serveur malveillant (`/…`, `..`, `C:\…`), il deviendrait sinon un chemin hors de la boîte.
pub fn identifiant_valide(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn entete_morceau(texte: &str) -> Result<EnteteMorceau, Erreur> {
    let illisible = || Erreur::new("morceau illisible");
    let mut l = texte.split('\n');
    if l.next() != Some(ENTETE_MORCEAU) {
        return Err(illisible());
    }
    let mut champ =
        |cle: &str| l.next().and_then(|x| x.strip_prefix(cle)).and_then(|x| x.strip_prefix(": ")).ok_or_else(illisible);
    let envoi = champ("envoi")?.to_owned();
    let nombre = |v: &str| v.parse::<u64>().map_err(|_| illisible());
    let e = EnteteMorceau {
        envoi,
        numero: nombre(champ("numero")?)?,
        total: nombre(champ("total")?)?,
        taille: nombre(champ("taille")?)?,
    };
    let refait =
        format!("{ENTETE_MORCEAU}\nenvoi: {}\nnumero: {}\ntotal: {}\ntaille: {}", e.envoi, e.numero, e.total, e.taille);
    if refait != texte
        || !identifiant_valide(&e.envoi)
        || e.numero == 0
        || e.numero > e.total
        || e.total > MORCEAUX_MAX
        || e.taille > TAILLE_MAX_MORCEAU
    {
        return Err(illisible());
    }
    Ok(e)
}

/// Lit le début du clair d'un morceau : son en-tête (jusqu'à la ligne vide) ; le lecteur reste au début des données.
/// Ce qu'un fichier reçu contient, d'après son début une fois déchiffré.
pub(crate) enum Lu {
    /// Un morceau d'envoi.
    Morceau(EnteteMorceau),
    /// Le manifeste signé d'un envoi (la suite reste à lire).
    Manifeste,
    /// Le manifeste que le serveur écrit pour chaque dépôt (doc 05) : nom, taille, empreinte, transport.
    ManifesteServeur,
    /// Ni l'un ni l'autre : le contenu d'un dépôt mode A, qui s'ouvre d'après son manifeste du serveur.
    Autre,
}

/// Première ligne du manifeste écrit par le serveur pour chaque dépôt (`plisur_stockage`).
const MANIFESTE_SERVEUR: &str = "plisur-manifeste v1";
/// Taille d'un manifeste du serveur, au plus.
const TAILLE_MAX_MANIFESTE_SERVEUR: u64 = 64 * 1024;
/// Suffixe des manifestes du serveur, et des dépôts.
const SUFFIXE_MANIFESTE_SERVEUR: &str = ".manifeste.age";
const SUFFIXE_DEPOT: &str = ".age";

pub(crate) fn lire_entete(lecteur: &mut dyn std::io::Read) -> Result<Lu, Erreur> {
    let morceau = format!("{ENTETE_MORCEAU}\n");
    let manifeste = format!("{ENTETE_MANIFESTE}\n");
    let serveur = format!("{MANIFESTE_SERVEUR}\n");
    let mut debut = Vec::new();
    let mut octet = [0u8; 1];
    while debut.len() < TAILLE_MAX_ENTETE {
        if lecteur.read(&mut octet).map_err(|_| Erreur::new("déchiffrement impossible"))? == 0 {
            break;
        }
        debut.extend_from_slice(&octet);
        if debut == manifeste.as_bytes() {
            return Ok(Lu::Manifeste);
        }
        if debut == serveur.as_bytes() {
            return Ok(Lu::ManifesteServeur);
        }
        if debut.starts_with(morceau.as_bytes()) {
            if debut.ends_with(b"\n\n") {
                let texte = std::str::from_utf8(debut.get(..debut.len().saturating_sub(2)).unwrap_or_default())
                    .map_err(|_| Erreur::new("morceau illisible"))?;
                return entete_morceau(texte).map(Lu::Morceau);
            }
        } else if ![&morceau, &manifeste, &serveur].iter().any(|e| e.as_bytes().starts_with(&debut)) {
            // Un fichier ordinaire, déchiffré : ce n'est pas un en-tête de Plisur.
            return Ok(Lu::Autre);
        }
    }
    if debut.starts_with(morceau.as_bytes()) { Err(Erreur::new("morceau illisible")) } else { Ok(Lu::Autre) }
}

/// Relit un manifeste signé ; toute autre écriture que celle de l'expéditeur est refusée.
pub fn lire_manifeste(texte: &str) -> Result<(Manifeste, SignatureHybride), Erreur> {
    let illisible = || Erreur::new("manifeste illisible");
    let mut l = texte.strip_suffix('\n').ok_or_else(illisible)?.split('\n');
    if l.next() != Some(ENTETE_MANIFESTE) {
        return Err(illisible());
    }
    let mut champ =
        |cle: &str| l.next().and_then(|x| x.strip_prefix(cle)).and_then(|x| x.strip_prefix(": ")).ok_or_else(illisible);
    let nombre = |v: &str| v.parse::<u64>().map_err(|_| illisible());
    let (envoi, de, pour, nom) = (champ("envoi")?, champ("de")?, champ("pour")?, champ("nom")?);
    let (taille, sha256, taille_morceau) =
        (nombre(champ("taille")?)?, champ("sha256")?, nombre(champ("taille_morceau")?)?);
    let n = nombre(champ("morceaux")?)?;
    if n == 0 || n > MORCEAUX_MAX {
        return Err(illisible());
    }
    let mut morceaux = Vec::new();
    for _ in 0..n {
        morceaux.push(champ("morceau")?.to_owned());
    }
    let cree_le = nombre(champ("cree_le")?)?;
    let ed = URL_SAFE_NO_PAD.decode(champ("signature-ed25519")?).map_err(|_| illisible())?;
    let mldsa = URL_SAFE_NO_PAD.decode(champ("signature-mldsa65")?).map_err(|_| illisible())?;
    if l.next().is_some() {
        return Err(illisible());
    }
    let m = Manifeste {
        envoi: envoi.to_owned(),
        de: de.to_owned(),
        pour: pour.to_owned(),
        nom: nom.to_owned(),
        taille,
        sha256: sha256.to_owned(),
        taille_morceau,
        morceaux,
        cree_le,
    };
    let signature = SignatureHybride { ed25519: ed.as_slice().try_into().map_err(|_| illisible())?, mldsa };
    let refait = format!(
        "{}signature-ed25519: {}\nsignature-mldsa65: {}\n",
        m.corps(),
        URL_SAFE_NO_PAD.encode(signature.ed25519),
        URL_SAFE_NO_PAD.encode(&signature.mldsa)
    );
    if refait != texte || !identifiant_valide(&m.envoi) {
        return Err(illisible());
    }
    Ok((m, signature))
}

/// Un nom libre dans `vers` : `nom`, sinon `nom (2)`, `nom (3)`… avant l'extension. Jamais un fichier existant.
pub fn nom_libre(vers: &Path, nom: &str) -> Result<PathBuf, Erreur> {
    let (base, ext) = match nom.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b, format!(".{e}")),
        _ => (nom, String::new()),
    };
    for i in 1..10_000u32 {
        let candidat = if i == 1 { vers.join(nom) } else { vers.join(format!("{base} ({i}){ext}")) };
        if std::fs::symlink_metadata(&candidat).is_err() {
            return Ok(candidat);
        }
    }
    Err(Erreur::new("trop de fichiers du même nom"))
}

/// Pour un fichier reçu dont une partie est arrivée par la dérogation D9 (`classique`) : ce que ça veut dire et quoi
/// faire, selon qu'il a été déposé sans le client (`mode_a`) ou par le client. `None` s'il n'est pas concerné.
pub fn avertissement_classique(mode_a: bool, classique: bool) -> Option<&'static str> {
    match (classique, mode_a) {
        (false, _) => None,
        (true, true) => Some(
            "arrivé par une connexion SANS protection post-quantique (dérogation D9 du serveur) : le fichier y \
             passait en clair dans le tunnel SSH, un enregistrement du trafic pourrait être déchiffré un jour ; \
             demandez à l'expéditeur un client à jour",
        ),
        (true, false) => Some(
            "une partie est arrivée par une connexion SANS protection post-quantique (dérogation D9) ; le fichier, \
             lui, restait chiffré post-quantique de bout en bout : seuls les échanges autour (comptes, tailles, \
             heures) étaient exposés",
        ),
    }
}

/// Le compte rendu d'une ouverture, une ligne par fichier (OUVERT, ATTENTION, ATTENTE, REFUSÉ).
pub fn texte(r: &Ouverture) -> String {
    let mut t = String::new();
    for o in &r.ouverts {
        if o.mode_a {
            t.push_str(&format!(
                "OUVERT   {} ({} octets), déposé par le {} sans le client Plisur : chiffré par le serveur, sans \
                 signature de l'expéditeur ; taille et empreinte vérifiées\n",
                affichable(&o.chemin.display().to_string()),
                o.taille,
                affichable(&o.de)
            ));
        } else {
            t.push_str(&format!(
                "OUVERT   {} ({} octets), de {}, signature vérifiée\n",
                affichable(&o.chemin.display().to_string()),
                o.taille,
                affichable(&o.de)
            ));
        }
        if let Some(a) = avertissement_classique(o.mode_a, o.classique) {
            t.push_str(&format!("ATTENTION {} : {a}\n", affichable(&o.chemin.display().to_string())));
        }
    }
    for e in &r.incomplets {
        let quoi = if e.starts_with("dépôt ") { e.clone() } else { format!("envoi {e}") };
        t.push_str(&format!("ATTENTE  {} incomplet : rouvrez quand tout sera arrivé\n", affichable(&quoi)));
    }
    for f in &r.refuses {
        t.push_str(&format!("REFUSÉ   {} : {}\n", affichable(&f.quoi), affichable(&f.raison)));
    }
    t
}

/// Ouvre les envois complets trouvés dans `depuis` (fichiers reçus, encore chiffrés) et écrit les fichiers vérifiés
/// dans `vers`. Un envoi refusé ou incomplet n'écrit rien ; les fichiers reçus ne sont jamais modifiés ni effacés.
pub fn ouvrir_dossier(identite: &Identite, carnet: &Carnet, depuis: &Path, vers: &Path) -> Result<Ouverture, Erreur> {
    ouvrir_dossier_avec_kit(identite, carnet, depuis, vers, None)
}

/// Comme [`ouvrir_dossier`], avec en plus un kit de récupération : après la perte d'un poste, l'identité neuve rouvre
/// ce qui était envoyé à l'ancienne (chiffré aussi pour le kit, destiné à la carte du kit).
pub fn ouvrir_dossier_avec_kit(
    identite: &Identite,
    carnet: &Carnet,
    depuis: &Path,
    vers: &Path,
    kit: Option<&crate::kit::Kit>,
) -> Result<Ouverture, Erreur> {
    let mut moi = vec![hex(&identite.carte()?.empreinte())];
    let mut cles: Vec<&dyn age::Identity> = vec![identite.age()];
    if let Some(k) = kit {
        moi.push(k.carte().to_owned());
        cles.push(k.age());
    }
    let identite = cles.as_slice();
    let entrees = std::fs::read_dir(depuis).map_err(|e| Erreur::new(format!("{} : {e}", depuis.display())))?;
    // Les fichiers cachés sont des écritures en cours (`.nom.nouveau`) qu'une coupure a pu laisser : jamais lus.
    let mut chemins: Vec<PathBuf> = entrees
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && !nom_du_chemin(p).is_some_and(|n| n.starts_with('.')))
        .collect();
    chemins.sort();
    // Premier passage : de quoi est fait chaque fichier.
    let mut morceaux: BTreeMap<String, BTreeMap<u64, PathBuf>> = BTreeMap::new();
    // Copies d'un morceau déjà vu : une reprise renvoie le morceau dont l'arrivée n'avait pas été notée avant la
    // coupure, et le facteur remet les deux (constat C17). Jamais lues : elles partent avec leur envoi ouvert.
    let mut doublons: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut manifestes = Vec::new();
    let mut serveur: BTreeMap<String, (PathBuf, ManifesteServeur)> = BTreeMap::new();
    let mut autres: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut resultat = Ouverture::default();
    for chemin in chemins {
        let entete = dechiffreur(identite, &chemin).and_then(|mut r| {
            let e = lire_entete(&mut r)?;
            let suite = |r: &mut dyn std::io::Read, entete: &str, max: u64| {
                let mut texte = format!("{entete}\n").into_bytes();
                r.take(max).read_to_end(&mut texte).map_err(|_| Erreur::new("déchiffrement impossible"))?;
                String::from_utf8(texte).map_err(|_| Erreur::new("manifeste illisible"))
            };
            match e {
                Lu::Manifeste => {
                    manifestes.push((chemin.clone(), suite(&mut r, ENTETE_MANIFESTE, TAILLE_MAX_MANIFESTE)?));
                }
                Lu::ManifesteServeur => {
                    let texte = suite(&mut r, MANIFESTE_SERVEUR, TAILLE_MAX_MANIFESTE_SERVEUR)?;
                    let id = nom_du_chemin(&chemin).and_then(|n| n.strip_suffix(SUFFIXE_MANIFESTE_SERVEUR));
                    let id = id.filter(|i| identifiant_valide(i));
                    let id = id.ok_or_else(|| Erreur::new("manifeste du serveur mal nommé"))?;
                    serveur.insert(id.to_owned(), (chemin.clone(), lire_manifeste_serveur(&texte)?));
                }
                Lu::Morceau(_) | Lu::Autre => {}
            }
            Ok(e)
        });
        match entete {
            Ok(Lu::Morceau(e)) => {
                let rangs = morceaux.entry(e.envoi.clone()).or_default();
                if let std::collections::btree_map::Entry::Vacant(place) = rangs.entry(e.numero) {
                    place.insert(chemin);
                } else {
                    doublons.entry(e.envoi).or_default().push(chemin);
                }
            }
            Ok(Lu::Manifeste) => {}
            Ok(Lu::ManifesteServeur) => resultat.manifestes_serveur = resultat.manifestes_serveur.saturating_add(1),
            Ok(Lu::Autre) => {
                if let Some(id) =
                    nom_du_chemin(&chemin).and_then(|n| n.strip_suffix(SUFFIXE_DEPOT)).filter(|i| identifiant_valide(i))
                {
                    autres.insert(id.to_owned(), chemin);
                } else {
                    resultat.refuses.push(Refus::nouveau(
                        chemin.display().to_string(),
                        &"ni envoi ni dépôt de Plisur",
                        vec![chemin.clone()],
                    ));
                }
            }
            Err(e) => resultat.refuses.push(Refus::nouveau(chemin.display().to_string(), &e, vec![chemin.clone()])),
        }
    }
    // Les envois dont une partie est arrivée par la dérogation D9 (manifestes du serveur, mode B).
    let classiques: Vec<String> = serveur
        .values()
        .filter(|(_, m)| m.mode == 'B' && m.classique)
        .filter_map(|(_, m)| m.nom.split('.').next().map(str::to_owned))
        .collect();
    let manifeste_de = |chemin: &Path| {
        nom_du_chemin(chemin)
            .and_then(|n| n.strip_suffix(SUFFIXE_DEPOT))
            .and_then(|id| serveur.get(id))
            .map(|(p, _)| p.clone())
    };
    // Un fichier refusé au premier passage part avec son manifeste du serveur, s'il en a un (#61).
    for r in &mut resultat.refuses {
        let du_serveur: Vec<PathBuf> = r.fichiers.iter().filter_map(|f| manifeste_de(f)).collect();
        r.fichiers.extend(du_serveur);
    }
    let contacts = carnet.lister()?;
    let mut avec_manifeste = Vec::new();
    // Le texte du manifeste de chaque envoi ouvert dans ce passage : une copie n'est reconnue que si elle est identique.
    let mut textes_ouverts: BTreeMap<String, String> = BTreeMap::new();
    for (chemin_manifeste, texte) in manifestes {
        let (m, signature) = match lire_manifeste(&texte) {
            Ok(x) => x,
            Err(e) => {
                let mut fichiers = vec![chemin_manifeste.clone()];
                fichiers.extend(manifeste_de(&chemin_manifeste));
                resultat.refuses.push(Refus::nouveau("manifeste", &e, fichiers));
                continue;
            }
        };
        avec_manifeste.push(m.envoi.clone());
        // Le même manifeste arrivé deux fois (renvoyé par une reprise, constat C17) : la copie, identique octet pour
        // octet, part avec l'envoi déjà ouvert, sans seconde ouverture ni seconde ligne au bilan. Un autre manifeste
        // pour le même envoi suit le chemin ordinaire (signature vérifiée).
        if textes_ouverts.get(&m.envoi) == Some(&texte)
            && let Some(o) = resultat.ouverts.iter_mut().find(|o| !o.mode_a && o.envoi == m.envoi)
        {
            o.fichiers.extend(manifeste_de(&chemin_manifeste));
            o.fichiers.push(chemin_manifeste);
            continue;
        }
        match ouvrir_envoi(identite, &moi, &contacts, &m, &signature, morceaux.get(&m.envoi), (depuis, vers)) {
            Ok(Some(mut o)) => {
                o.fichiers.push(chemin_manifeste);
                o.fichiers.extend(morceaux.get(&m.envoi).into_iter().flat_map(|x| x.values().cloned()));
                o.fichiers.extend(doublons.remove(&m.envoi).unwrap_or_default());
                textes_ouverts.insert(m.envoi.clone(), texte.clone());
                let du_serveur: Vec<PathBuf> = o.fichiers.iter().filter_map(|f| manifeste_de(f)).collect();
                o.fichiers.extend(du_serveur);
                o.classique = classiques.contains(&m.envoi);
                resultat.ouverts.push(o);
            }
            Ok(None) => resultat.incomplets.push(m.envoi.clone()),
            Err(e) => {
                // Le manifeste, les morceaux et leurs copies, avec leurs manifestes du serveur : tout ce que
                // `plisur ecarter` rangera si l'utilisateur le met de côté (#61).
                let mut fichiers = vec![chemin_manifeste];
                fichiers.extend(morceaux.get(&m.envoi).into_iter().flat_map(|x| x.values().cloned()));
                fichiers.extend(doublons.remove(&m.envoi).unwrap_or_default());
                let du_serveur: Vec<PathBuf> = fichiers.iter().filter_map(|f| manifeste_de(f)).collect();
                fichiers.extend(du_serveur);
                resultat.refuses.push(Refus::nouveau(m.envoi.clone(), &e, fichiers));
            }
        }
    }
    resultat.incomplets.extend(morceaux.keys().filter(|e| !avec_manifeste.contains(e)).cloned());
    // Les dépôts mode A, d'après leur manifeste du serveur.
    for (id, (chemin_manifeste, m)) in serveur.iter().filter(|(_, (_, m))| m.mode == 'A') {
        let Some(contenu) = autres.remove(id) else {
            resultat.incomplets.push(format!("dépôt {id}"));
            continue;
        };
        match ouvrir_depot_a(identite, &contenu, id, m, depuis, vers) {
            Ok(chemin) => resultat.ouverts.push(Ouvert {
                chemin,
                de: format!("compte {}", m.deposant),
                taille: m.taille,
                envoi: id.clone(),
                fichiers: vec![contenu, chemin_manifeste.clone()],
                mode_a: true,
                classique: m.classique,
            }),
            Err(e) => {
                resultat.refuses.push(Refus::nouveau(
                    format!("dépôt {id}"),
                    &e,
                    vec![contenu, chemin_manifeste.clone()],
                ));
            }
        }
    }
    // Un contenu sans manifeste du serveur (pas encore arrivé) : on attend, rien n'est écrit.
    resultat.incomplets.extend(autres.keys().map(|id| format!("dépôt {id}")));
    resultat.incomplets.sort();
    resultat.incomplets.dedup();
    Ok(resultat)
}

fn ouvrir_envoi(
    identite: &Cles<'_>,
    moi: &[String],
    contacts: &[crate::carnet::Contact],
    m: &Manifeste,
    signature: &SignatureHybride,
    morceaux: Option<&BTreeMap<u64, PathBuf>>,
    (depuis, vers): (&Path, &Path),
) -> Result<Option<Ouvert>, Erreur> {
    // L'expéditeur : un contact vérifié, dont la clé signe ce manifeste.
    let contact = contacts.iter().find(|c| hex(&c.carte.empreinte()) == m.de).ok_or_else(|| {
        Erreur::new("expéditeur inconnu : ajoutez sa carte et vérifiez-la, puis rouvrez ; rien n'est écrit")
    })?;
    if !matches!(contact.etat, Etat::Verifie { .. }) {
        return Err(Erreur::new(format!(
            "expéditeur « {} » pas vérifié (ou sa clé a changé) : vérifiez-le, puis rouvrez ; rien n'est écrit",
            contact.carte.nom
        )));
    }
    let mut message = DOMAINE_MANIFESTE.to_vec();
    message.extend_from_slice(m.corps().as_bytes());
    contact
        .carte
        .signature
        .verifier(&message, signature)
        .map_err(|_| Erreur::new("signature fausse : envoi refusé"))?;
    if !moi.contains(&m.pour) {
        return Err(Erreur::new("envoi destiné à quelqu'un d'autre, puis transmis : refusé"));
    }
    if !nom_de_fichier_valide(&m.nom) {
        return Err(Erreur::new("nom de fichier dangereux : refusé"));
    }
    let n = u64::try_from(m.morceaux.len()).unwrap_or(u64::MAX);
    let Some(morceaux) = morceaux.filter(|x| u64::try_from(x.len()).ok() == Some(n)) else { return Ok(None) };
    let ouvert = |chemin| Ouvert {
        chemin,
        de: contact.carte.nom.clone(),
        taille: m.taille,
        envoi: m.envoi.clone(),
        fichiers: Vec::new(),
        mode_a: false,
        classique: false,
    };
    // Déjà ouvert par une ouverture coupée avant le rangement : pas une seconde copie.
    if let Some(final_) = deja_pose(depuis, vers, &m.envoi)? {
        return Ok(Some(ouvert(final_)));
    }
    // Second passage : chaque morceau, dans l'ordre, vérifié puis ajouté au fichier assemblé à côté.
    dossier::preparer(vers)?;
    let final_ = nom_libre(vers, &m.nom)?;
    let temporaire = vers.join(format!(".{}.ouverture", m.envoi));
    // Laissé par une ouverture coupée : on recommence (le nom est à nous seuls).
    let _ = std::fs::remove_file(&temporaire);
    let resultat =
        assembler(identite, m, morceaux, &temporaire).and_then(|()| poser(depuis, &m.envoi, &temporaire, &final_));
    if let Err(e) = resultat {
        let _ = std::fs::remove_file(&temporaire);
        return Err(e);
    }
    Ok(Some(ouvert(final_)))
}

/// Les ouvertures en cours, notées avant le renommage final (`<boîte>/.en_cours/<identifiant>` : chemin final, puis
/// temporaire). Une ouverture coupée entre le renommage et le rangement des fichiers reçus serait sinon refaite, en
/// seconde copie.
const DOSSIER_EN_COURS: &str = ".en_cours";

fn marque(depuis: &Path, id: &str) -> Result<PathBuf, Erreur> {
    if !identifiant_valide(id) {
        return Err(Erreur::new("identifiant d'envoi refusé : 32 chiffres hexadécimaux attendus"));
    }
    Ok(depuis.join(DOSSIER_EN_COURS).join(id))
}

/// Une ouverture déjà faite, ou qu'il ne restait qu'à renommer, d'après sa marque. La marque n'est crue que si elle
/// désigne nos propres noms : le fichier final dans `vers`, le temporaire `vers/.<id>.ouverture`. Une marque posée par
/// quelqu'un d'autre (dossier partagé, clé USB) ne fait donc rien déplacer ailleurs.
fn deja_pose(depuis: &Path, vers: &Path, id: &str) -> Result<Option<PathBuf>, Erreur> {
    let m = marque(depuis, id)?;
    let Ok(texte) = std::fs::read_to_string(&m) else { return Ok(None) };
    let mut l = texte.lines();
    let (Some(final_), Some(temporaire)) = (l.next().map(PathBuf::from), l.next().map(PathBuf::from)) else {
        let _ = std::fs::remove_file(&m);
        return Ok(None);
    };
    if final_.parent() != Some(vers) || temporaire != vers.join(format!(".{id}.ouverture")) {
        let _ = std::fs::remove_file(&m);
        return Ok(None);
    }
    if std::fs::symlink_metadata(&final_).is_ok() {
        return Ok(Some(final_));
    }
    if std::fs::symlink_metadata(&temporaire).is_ok() {
        std::fs::rename(&temporaire, &final_).map_err(|e| Erreur::new(format!("{} : {e}", final_.display())))?;
        return Ok(Some(final_));
    }
    let _ = std::fs::remove_file(&m);
    Ok(None)
}

/// Met le fichier ouvert à sa place : la marque d'abord (écrite sur le disque), puis le renommage.
fn poser(depuis: &Path, id: &str, temporaire: &Path, final_: &Path) -> Result<(), Erreur> {
    let (Some(f), Some(t)) = (final_.to_str(), temporaire.to_str()) else {
        return Err(Erreur::new("dossier de destination au nom illisible (pas en UTF-8)"));
    };
    dossier::preparer(&depuis.join(DOSSIER_EN_COURS))?;
    dossier::ecrire_prive(&marque(depuis, id)?, format!("{f}\n{t}\n").as_bytes(), false)?;
    marquer_venu_d_internet(temporaire);
    std::fs::rename(temporaire, final_).map_err(|e| Erreur::new(format!("{} : {e}", final_.display())))
}

/// Sous Windows, la marque « venu d'Internet » (Mark-of-the-Web, zone 3), posée avant que le fichier prenne sa place :
/// Office l'ouvre en mode protégé, SmartScreen vérifie un programme avant de le lancer, comme pour un fichier
/// téléchargé. Sans objet ailleurs ; si le volume ne la prend pas (FAT, certains partages), le fichier reste reçu.
pub fn marquer_venu_d_internet(chemin: &Path) {
    #[cfg(windows)]
    {
        let mut flux = chemin.as_os_str().to_owned();
        flux.push(":Zone.Identifier");
        let _ = std::fs::write(PathBuf::from(flux), b"[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = chemin;
}

#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used)]
mod tests_windows {
    #[test]
    fn fichier_ouvert_marque_venu_d_internet() {
        let d = tempfile::tempdir().unwrap();
        let (depuis, temporaire, final_) = (d.path().join("boite"), d.path().join(".t"), d.path().join("bilan.pdf"));
        std::fs::write(&temporaire, b"contenu").unwrap();
        super::poser(&depuis, "0123456789abcdef0123456789abcdef", &temporaire, &final_).unwrap();
        let mut flux = final_.as_os_str().to_owned();
        flux.push(":Zone.Identifier");
        let marque = std::fs::read_to_string(std::path::PathBuf::from(flux)).unwrap();
        assert!(marque.contains("ZoneId=3"), "{marque}");
        assert_eq!(std::fs::read(&final_).unwrap(), b"contenu");
    }
}

/// Oublie la marque d'une ouverture dont les fichiers reçus sont rangés.
pub fn effacer_marque(depuis: &Path, id: &str) {
    if let Ok(m) = marque(depuis, id) {
        let _ = std::fs::remove_file(m);
    }
}

/// Le nom d'un chemin, s'il est en UTF-8.
fn nom_du_chemin(chemin: &Path) -> Option<&str> {
    chemin.file_name().and_then(|n| n.to_str())
}

/// Ouvre un dépôt mode A : déchiffré à côté, taille et empreinte comparées au manifeste du serveur, puis mis à sa
/// place sous son nom d'origine (s'il est sûr), sans jamais écraser.
fn ouvrir_depot_a(
    identite: &Cles<'_>,
    contenu: &Path,
    id: &str,
    m: &ManifesteServeur,
    depuis: &Path,
    vers: &Path,
) -> Result<PathBuf, Erreur> {
    if !nom_de_fichier_valide(&m.nom) {
        return Err(Erreur::new(format!("nom refusé : {:?} (pas un nom sûr sous Windows, Linux et macOS)", m.nom)));
    }
    if let Some(final_) = deja_pose(depuis, vers, id)? {
        return Ok(final_);
    }
    dossier::preparer(vers)?;
    let final_ = nom_libre(vers, &m.nom)?;
    let temporaire = vers.join(format!(".{id}.ouverture"));
    let _ = std::fs::remove_file(&temporaire);
    let resultat = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut f = options.open(&temporaire).map_err(|e| Erreur::new(format!("{} : {e}", temporaire.display())))?;
        let mut r = dechiffreur(identite, contenu)?;
        let mut h = Sha256::new();
        let mut taille = 0u64;
        let mut tampon = vec![0u8; 64 * 1024];
        loop {
            let n = r.read(&mut tampon).map_err(|_| Erreur::new("déchiffrement impossible"))?;
            if n == 0 {
                break;
            }
            let bloc = tampon.get(..n).unwrap_or_default();
            h.update(bloc);
            taille = taille.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
            if taille > m.taille {
                return Err(Erreur::new("plus long que le manifeste du serveur : refusé"));
            }
            f.write_all(bloc).map_err(|e| Erreur::new(format!("{} : {e}", temporaire.display())))?;
        }
        if taille != m.taille || hex(&h.finalize()) != m.sha256 {
            return Err(Erreur::new("différent de ce que le serveur a reçu : refusé"));
        }
        f.sync_all().map_err(|e| Erreur::new(format!("{} : {e}", temporaire.display())))?;
        drop(f);
        poser(depuis, id, &temporaire, &final_)
    })();
    if let Err(e) = resultat {
        let _ = std::fs::remove_file(&temporaire);
        return Err(e);
    }
    Ok(final_)
}

fn assembler(
    identite: &Cles<'_>,
    m: &Manifeste,
    morceaux: &BTreeMap<u64, PathBuf>,
    sortie: &Path,
) -> Result<(), Erreur> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut f = options.open(sortie).map_err(|e| Erreur::new(format!("{} : {e}", sortie.display())))?;
    let mut total = Sha256::new();
    let mut taille = 0u64;
    let n = u64::try_from(m.morceaux.len()).unwrap_or(u64::MAX);
    for (numero, attendu) in (1..=n).zip(&m.morceaux) {
        let chemin = morceaux.get(&numero).ok_or_else(|| Erreur::new("morceau absent"))?;
        let mut r = dechiffreur(identite, chemin)?;
        let Lu::Morceau(e) = lire_entete(&mut r)? else { return Err(Erreur::new("morceau illisible")) };
        if e.envoi != m.envoi || e.numero != numero || e.total != n || e.taille > m.taille_morceau {
            return Err(Erreur::new("morceau d'un autre envoi, ou déplacé : refusé"));
        }
        let mut donnees = Vec::new();
        (&mut r)
            .take(e.taille.saturating_add(1))
            .read_to_end(&mut donnees)
            .map_err(|_| Erreur::new("déchiffrement impossible"))?;
        if u64::try_from(donnees.len()).ok() != Some(e.taille) || hex(&Sha256::digest(&donnees)) != *attendu {
            return Err(Erreur::new("morceau modifié : refusé"));
        }
        if numero < n && e.taille != m.taille_morceau {
            return Err(Erreur::new("morceau tronqué : refusé"));
        }
        total.update(&donnees);
        taille = taille.saturating_add(e.taille);
        f.write_all(&donnees).map_err(|e| Erreur::new(format!("{} : {e}", sortie.display())))?;
    }
    if taille != m.taille || hex(&total.finalize()) != m.sha256 {
        return Err(Erreur::new("fichier assemblé différent de celui annoncé : refusé"));
    }
    f.sync_all().map_err(|e| Erreur::new(format!("{} : {e}", sortie.display())))
}
