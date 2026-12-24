//! Points d'entrée des cibles `lecteurs`, `agent_ia` et `enveloppe_age` (`fuzz/fuzz_targets/`), compilés seulement
//! sous `cargo fuzz` (`--cfg fuzzing`) et dans les essais : jamais dans le client livré. Chacun lit son entrée sans
//! jamais paniquer ; s'il l'accepte, il vérifie qu'elle était dans sa seule écriture (réécrite, puis relue, elle
//! redonne la même chose) et panique sinon : c'est ce que le fuzzing cherche.
#![allow(clippy::panic, missing_docs)]

use std::cell::Cell;
use std::io::{Cursor, Read};
use std::path::{Component, Path};
use std::sync::OnceLock;

use base64::Engine as _;

use crate::carte::Carte;
use crate::envoi::{ENTETE_MORCEAU, Etat, MORCEAUX_MAX};
use crate::historique::{self, Recu};
use crate::kit::Kit;
use crate::ouverture::{
    self, EN_TETE_AGE_LIGNES_MAX, EN_TETE_AGE_MAX, Lu, MAGIE_AGE, TAILLE_MAX_ENTETE, TAILLE_MAX_MORCEAU,
};
use crate::ssh::Serveur;
use crate::{dossier, nom};

/// En-tête du clair d'un morceau, lu octet par octet.
pub fn entete(octets: &[u8]) {
    let mut lecteur = Cursor::new(octets);
    let Ok(Lu::Morceau(e)) = ouverture::lire_entete(&mut lecteur) else { return };
    let lu = usize::try_from(lecteur.position()).unwrap_or(usize::MAX);
    let refait = format!(
        "{ENTETE_MORCEAU}\nenvoi: {}\nnumero: {}\ntotal: {}\ntaille: {}\n\n",
        e.envoi, e.numero, e.total, e.taille
    );
    if octets.get(..lu) != Some(refait.as_bytes()) || lu > TAILLE_MAX_ENTETE {
        panic!("en-tête de morceau accepté sous une autre écriture");
    }
    if e.numero == 0 || e.numero > e.total || e.total > MORCEAUX_MAX || e.taille > TAILLE_MAX_MORCEAU {
        panic!("en-tête de morceau hors bornes accepté");
    }
}

/// Manifeste signé d'un envoi (la signature n'est pas vérifiée ici : seulement la forme).
pub fn manifeste(texte: &str) {
    let Ok((m, signature)) = ouverture::lire_manifeste(texte) else { return };
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let refait = format!(
        "{}signature-ed25519: {}\nsignature-mldsa65: {}\n",
        m.corps(),
        b64.encode(signature.ed25519),
        b64.encode(&signature.mldsa)
    );
    if refait != texte {
        panic!("manifeste accepté sous une autre écriture");
    }
    let n = u64::try_from(m.morceaux.len()).unwrap_or(u64::MAX);
    if n == 0 || n > MORCEAUX_MAX {
        panic!("manifeste au nombre de morceaux hors bornes accepté");
    }
}

/// Manifeste qu'écrit le serveur pour chaque dépôt.
pub fn manifeste_serveur(texte: &str) {
    let Ok(m) = ouverture::lire_manifeste_serveur(texte) else { return };
    if m.nom.is_empty() || m.deposant.is_empty() || m.sha256.len() != 64 {
        panic!("manifeste du serveur incomplet accepté");
    }
    if !texte.contains(&format!("\ntaille: {}\n", m.taille)) {
        panic!("taille du manifeste du serveur acceptée sous une autre écriture");
    }
}

/// Carte de contact : fins de ligne Windows et marque UTF-8 en tête acceptées, rien d'autre.
pub fn carte(texte: &str) {
    let Ok(c) = Carte::depuis_texte(texte) else { return };
    let normal = texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n");
    if c.texte() != normal {
        panic!("carte acceptée sous une autre écriture");
    }
    if Carte::depuis_texte(&c.texte()).ok().as_ref() != Some(&c) {
        panic!("carte réécrite relue autrement");
    }
}

/// Kit de récupération.
pub fn kit(texte: &str) {
    let Ok(k) = Kit::depuis_texte(texte) else { return };
    let normal = texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n");
    if *k.texte() != normal {
        panic!("kit accepté sous une autre écriture");
    }
    match Kit::depuis_texte(&k.texte()) {
        Ok(relu) if *relu.texte() == *k.texte() => {}
        _ => panic!("kit réécrit relu autrement"),
    }
}

/// État local d'un envoi.
pub fn etat_envoi(texte: &str) {
    let Ok(e) = Etat::depuis_texte(texte) else { return };
    match e.texte() {
        Ok(t) if t == texte => {}
        _ => panic!("état d'envoi accepté sous une autre écriture"),
    }
}

/// `serveur.txt`.
pub fn serveur(texte: &str) {
    let Ok(s) = Serveur::depuis_texte(texte) else { return };
    if s.texte() != texte {
        panic!("serveur accepté sous une autre écriture");
    }
}

/// Une ligne de l'historique des reçus.
pub fn ligne_historique(ligne: &str) {
    let Some(r) = Recu::depuis_ligne(ligne) else { return };
    if r.ligne() != format!("{ligne}\n") {
        panic!("ligne de l'historique acceptée sous une autre écriture");
    }
}

/// L'historique entier : chaque ligne non vide est un reçu ou une illisible, et les reçus réécrits se relisent tous ;
/// de même pour le fichier des reçus ouverts et pour celui des refus, lus sur le même texte.
pub fn historique(texte: &str) {
    let h = historique::depuis_texte(texte);
    let lignes = texte.lines().filter(|l| !l.is_empty()).count();
    if h.recus.len().saturating_add(h.illisibles) != lignes {
        panic!("ligne de l'historique perdue");
    }
    let refait: String = h.recus.iter().map(Recu::ligne).collect();
    let relu = historique::depuis_texte(&refait);
    if relu.illisibles != 0 || relu.recus != h.recus {
        panic!("historique réécrit relu autrement");
    }
    // Le même texte lu comme `recus_ouverts.txt` (état « Nouveau / Ouvert » de l'écran Reçus).
    let (ouverts, illisibles) = historique::ouverts_depuis_texte(texte);
    if ouverts.len().saturating_add(illisibles) != lignes {
        panic!("ligne des reçus ouverts perdue");
    }
    let refait: String = ouverts.iter().map(|e| historique::ligne_ouvert(e)).collect();
    if historique::ouverts_depuis_texte(&refait) != (ouverts, 0) {
        panic!("reçus ouverts réécrits relus autrement");
    }
    // Le même texte lu comme `refus_recus.txt` (refus à mettre de côté).
    let notes = crate::ecart::refus_depuis_texte(texte);
    if crate::ecart::refus_depuis_texte(&crate::ecart::texte_des_notes(&notes)) != notes {
        panic!("refus notés réécrits relus autrement");
    }
}

/// Texte d'un fichier de secret (identité, clé SSH) : protégé par DPAPI, en clair, ou refusé.
pub fn secret(texte: &str) {
    let Ok(Some(protege)) = dossier::protege_dans(texte) else { return };
    let refait = format!("{}\n{}\n", dossier::ENTETE_DPAPI, base64::engine::general_purpose::STANDARD.encode(&protege));
    if refait != texte {
        panic!("secret protégé accepté sous une autre écriture");
    }
}

/// Nom de fichier venu d'ailleurs : accepté, c'est un seul composant de chemin ordinaire, partout.
pub fn nom_de_fichier(n: &str) {
    if !nom::nom_de_fichier_valide(n) {
        return;
    }
    let mut composants = Path::new(n).components();
    match (composants.next(), composants.next()) {
        (Some(Component::Normal(c)), None) if c == n => {}
        _ => panic!("nom accepté qui n'est pas un simple nom : {n:?}"),
    }
    if n.contains(['/', '\\', ':']) {
        panic!("nom accepté avec un séparateur : {n:?}");
    }
}

/// Une session MCP entière de `plisur-mcp` (cible `agent_ia`), sur une entrée quelconque : jamais de panique, une
/// sortie faite seulement de messages JSON-RPC 2.0 (un par ligne), et aucun envoi qui n'ait suivi une question posée
/// à la personne et un « oui » coché.
pub fn mcp(octets: &[u8]) {
    use std::cell::Cell;
    use std::rc::Rc;

    use crate::mcp::{Actions, Preparation, Serveur};

    struct Faux(Rc<Cell<usize>>);
    impl Actions for Faux {
        fn contacts(&mut self) -> Result<String, crate::Erreur> {
            Ok("contact".into())
        }
        fn fichiers(&mut self) -> Result<String, crate::Erreur> {
            Ok("f.txt".into())
        }
        fn preparer(&mut self, contact: &str, fichier: &str, compte: &str) -> Result<Preparation, crate::Erreur> {
            Ok(Preparation {
                contact: contact.into(),
                empreinte: "0".into(),
                compte: compte.into(),
                compte_nouveau: false,
                nom: fichier.into(),
                taille: 0,
                sha256: String::new(),
                copie: std::path::PathBuf::new(),
            })
        }
        fn envoyer(&mut self, _p: &Preparation) -> Result<String, crate::Erreur> {
            self.0.set(self.0.get().saturating_add(1));
            Ok("envoyé".into())
        }
        fn abandonner(&mut self, _p: &Preparation) {}
        fn recevoir(&mut self) -> Result<String, crate::Erreur> {
            Ok("reçu".into())
        }
        fn accuses(&mut self) -> Result<String, crate::Erreur> {
            Ok("accusés".into())
        }
        fn noter(&mut self, ligne: &str) {
            if ligne.contains('\n') || ligne.matches('\t').count() != 2 {
                panic!("ligne de journal mal formée : {ligne:?}");
            }
        }
    }

    let envois = Rc::new(Cell::new(0usize));
    let mut sortie = Vec::new();
    let _ = Serveur::new(octets, &mut sortie, Faux(Rc::clone(&envois))).tourner();
    let Ok(texte) = std::str::from_utf8(&sortie) else { panic!("sortie qui n'est pas de l'UTF-8") };
    let mut questions = 0usize;
    for ligne in texte.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(ligne) else {
            panic!("sortie qui n'est pas du JSON : {ligne:?}")
        };
        if v.get("jsonrpc").and_then(serde_json::Value::as_str) != Some("2.0") {
            panic!("message sans jsonrpc 2.0 : {ligne:?}");
        }
        if v.get("method").and_then(serde_json::Value::as_str) == Some("elicitation/create") {
            questions = questions.saturating_add(1);
        }
    }
    if envois.get() > questions {
        panic!("{} envoi(s) pour {questions} question(s) posée(s)", envois.get());
    }
    if envois.get() > 0 && !octets.windows(16).any(|w| w == br#""confirmer":true"#) {
        panic!("envoi sans « oui » coché dans l'entrée");
    }
}

/// La réponse d'une IA locale (`plisur-agent --classer`) : jamais de panique ; un rangement rendu est toujours l'un
/// des rangements permis.
pub fn reponse_ia(octets: &[u8]) {
    use crate::classement::{choix, corps_http};

    let permis = ["factures".to_owned(), "commandes".to_owned(), "divers".to_owned()];
    for corps in [corps_http(octets).ok(), Some(octets.to_vec())].into_iter().flatten() {
        if let Some(r) = choix(&corps, &permis)
            && !permis.contains(&r)
        {
            panic!("rangement hors liste rendu : {r:?}");
        }
    }
}

/// Un accusé du facteur et la clé publique des accusés, lus côté client : jamais de panique ; une clé acceptée se
/// réécrit et se relit à l'identique.
pub fn accuse(texte: &str) {
    use plisur_facteur::cle::{Cle, Publique};

    if let Ok(cle) = Cle::depuis_graines(&[7u8; 32], Some(&[9u8; 32])) {
        let _ = plisur_facteur::accuse::verifier(texte, &[cle.publique()]);
    }
    let Ok(p) = Publique::depuis_texte(texte) else { return };
    match Publique::depuis_texte(&p.texte()) {
        Ok(relue) if relue.texte() == p.texte() => {}
        _ => panic!("clé des accusés réécrite relue autrement"),
    }
}

/// Ce qu'on peut lire du flux au-delà de `EN_TETE_AGE_MAX` avant de rendre la main : le tampon de lecture (8 Kio), avec
/// de la marge. Au-delà, l'en-tête n'est plus borné.
const AVANCE_MAX: usize = 16 * 1024;

/// Clair de l'enveloppe altérée par [`enveloppe_alteree`].
const CLAIR_D_ESSAI: &[u8] = b"Plisur : clair d'essai de la cible enveloppe_age\n";

/// L'identité d'essai, créée une fois par processus : jamais écrite, ni dans le dépôt ni ailleurs.
fn identite_d_essai() -> &'static age::pq::Identity {
    static IDENTITE: OnceLock<age::pq::Identity> = OnceLock::new();
    IDENTITE.get_or_init(age::pq::Identity::generate)
}

fn chiffrer_pour_l_essai(clair: &[u8]) -> Vec<u8> {
    match crate::envoi::chiffrer_pour(&[identite_d_essai().to_public()], clair) {
        Ok(chiffre) => chiffre,
        Err(e) => panic!("chiffrement pour l'identité d'essai : {e}"),
    }
}

/// Un flux en mémoire qui compte les octets qu'on lui prend.
struct Compte<'a> {
    reste: &'a [u8],
    lus: &'a Cell<usize>,
}

impl Read for Compte<'_> {
    fn read(&mut self, tampon: &mut [u8]) -> std::io::Result<usize> {
        let n = self.reste.read(tampon)?;
        self.lus.set(self.lus.get().saturating_add(n));
        Ok(n)
    }
}

/// L'en-tête tient-il dans les bornes ? Écrit autrement que `ouverture::fin_en_tete_age`, pour comparer les deux : une
/// ligne « --- … » terminée, qui n'est pas la première, dans les premiers 64 Kio et les 256 premières lignes.
fn en_tete_dans_les_bornes(octets: &[u8]) -> bool {
    octets
        .get(..EN_TETE_AGE_MAX)
        .unwrap_or(octets)
        .split_inclusive(|&o| o == b'\n')
        .enumerate()
        .skip(1)
        .find(|(_, ligne)| ligne.starts_with(b"--- "))
        .is_some_and(|(rang, ligne)| ligne.ends_with(b"\n") && rang < EN_TETE_AGE_LIGNES_MAX)
}

/// Une enveloppe age quelconque, ouverte avec l'identité d'essai comme un fichier reçu (cible `enveloppe_age`) : jamais
/// de panique ; un en-tête hors des bornes est refusé avant d'appeler age, sans rien lire au-delà de 64 Kio ; dans les
/// bornes, l'en-tête ne fait pas lire plus loin non plus (à un tampon près) ; le clair n'est jamais plus long que
/// l'entrée. Rend le clair, si l'enveloppe s'ouvre jusqu'au bout.
pub fn enveloppe(octets: &[u8]) -> Option<Vec<u8>> {
    let lus = Cell::new(0usize);
    let flux = Compte { reste: octets, lus: &lus };
    let ouverte = ouverture::dechiffreur_du_flux(&[identite_d_essai()], flux, &"essai");
    if !en_tete_dans_les_bornes(octets) {
        let attendu = if octets.starts_with(MAGIE_AGE) {
            "essai : en-tête age trop long (plus de 64 Kio ou de 256 lignes) : refusé"
        } else {
            "essai : pas un fichier age"
        };
        match ouverte {
            Err(e) if e.to_string() == attendu => {}
            Err(e) => panic!("en-tête hors bornes refusé pour une autre raison : {e}"),
            Ok(_) => panic!("en-tête hors bornes accepté"),
        }
        if lus.get() > EN_TETE_AGE_MAX {
            panic!("en-tête hors bornes : {} octets lus avant le refus", lus.get());
        }
        return None;
    }
    if lus.get() > EN_TETE_AGE_MAX.saturating_add(AVANCE_MAX) {
        panic!("en-tête dans les bornes, mais {} octets lus avant de rendre la main", lus.get());
    }
    let lecteur = match ouverte {
        Ok(l) => l,
        Err(e) if e.to_string().contains("trop long") => panic!("en-tête dans les bornes refusé : {e}"),
        Err(_) => return None,
    };
    let mut clair = Vec::new();
    let max = u64::try_from(octets.len()).unwrap_or(u64::MAX);
    let fini = lecteur.take(max).read_to_end(&mut clair).is_ok();
    if clair.len() >= octets.len() {
        panic!("clair aussi long que l'enveloppe");
    }
    fini.then_some(clair)
}

/// Un clair quelconque, vraiment chiffré pour l'identité d'essai : il s'ouvre à l'identique. Premier octet impair : le
/// reste est répété jusqu'à dépasser un bloc de 64 Kio, pour que l'enveloppe en compte deux.
pub fn enveloppe_valide(octets: &[u8]) {
    let Some((&choix, reste)) = octets.split_first() else { return };
    let clair: Vec<u8> = if choix % 2 == 1 {
        reste.iter().copied().cycle().take(reste.len().saturating_add(64 * 1024)).collect()
    } else {
        reste.to_vec()
    };
    if enveloppe(&chiffrer_pour_l_essai(&clair)).as_ref() != Some(&clair) {
        panic!("enveloppe valide mal ouverte (clair de {} octets)", clair.len());
    }
}

/// Une enveloppe vraiment chiffrée pour l'identité d'essai, puis altérée : deux octets de position, un octet qui
/// choisit (remplacer, insérer, couper là et finir par autre chose), et les octets à y mettre. Altérée, elle ne s'ouvre
/// jamais jusqu'au bout. L'enveloppe est faite une fois par processus : une entrée trouvée ici se rejoue avec une autre
/// identité, pas à l'octet près.
pub fn enveloppe_alteree(octets: &[u8]) {
    static ENVELOPPE: OnceLock<Vec<u8>> = OnceLock::new();
    let vraie = ENVELOPPE.get_or_init(|| chiffrer_pour_l_essai(CLAIR_D_ESSAI));
    let [p0, p1, choix, reste @ ..] = octets else { return };
    let position = usize::from(u16::from_le_bytes([*p0, *p1])).min(vraie.len());
    let (avant, apres) = vraie.split_at(position);
    let suite = match choix % 3 {
        0 => apres.get(reste.len()..).unwrap_or_default(),
        1 => apres,
        _ => &[],
    };
    let alteree = [avant, reste, suite].concat();
    let ouverte = enveloppe(&alteree);
    if alteree == *vraie {
        if ouverte.as_deref() != Some(CLAIR_D_ESSAI) {
            panic!("enveloppe intacte mal ouverte");
        }
    } else if ouverte.is_some() {
        panic!("enveloppe altérée à l'octet {position} ouverte jusqu'au bout");
    }
}

/// Une grande enveloppe tirée d'une petite entrée : le premier octet dit combien des derniers octets forment un motif,
/// répété jusqu'à trois fois la borne de l'en-tête. libFuzzer s'en tient à de petites entrées : sans cela, il
/// n'atteindrait jamais les 64 Kio.
pub fn enveloppe_longue(octets: &[u8]) {
    let Some((&n, reste)) = octets.split_first() else { return };
    let (debut, motif) = reste.split_at(reste.len().saturating_sub(usize::from(n)));
    let mut longue = debut.to_vec();
    longue.extend(motif.iter().copied().cycle().take(EN_TETE_AGE_MAX.saturating_mul(3)));
    enveloppe(&longue);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    #[test]
    fn enveloppe_age_exposee_au_fuzzing() {
        // Vraiment chiffrée pour l'identité d'essai : ouverte à l'identique, avec un bloc puis deux.
        assert_eq!(enveloppe(&chiffrer_pour_l_essai(b"bonjour")).unwrap(), b"bonjour");
        enveloppe_valide(b"\0bonjour");
        enveloppe_valide(b"\x01bonjour");
        // Intacte (rien d'inséré), puis altérée dans l'en-tête, insérée, coupée : `enveloppe_alteree` panique si elle
        // s'ouvre.
        enveloppe_alteree(&[0, 0, 1]);
        enveloppe_alteree(b"\x30\0\0A!");
        enveloppe_alteree(b"\xff\xff\x01queue");
        enveloppe_alteree(b"\x40\0\x02");
        // Pas pour nous, pas du age, trop de lignes, trop long.
        let autre = age::pq::Identity::generate().to_public();
        assert_eq!(enveloppe(&crate::envoi::chiffrer_pour(&[autre], b"x").unwrap()), None);
        assert_eq!(enveloppe(b"bonjour\n--- pas age\n"), None);
        enveloppe_longue(b"\x0aage-encryption.org/v1\n-> x\nAAAA\n");
        enveloppe_longue(b"\x01age-encryption.org/v1\n-> xA");
    }

    /// Un en-tête auquel il manque quelque chose, puis un grand reste sans fin de ligne : refusé sans lire ce reste
    /// (`enveloppe` compte les octets lus et panique au-delà d'un tampon après les 64 Kio).
    #[test]
    fn en_tete_incomplet_ne_fait_pas_lire_tout_le_fichier() {
        let court = "A".repeat(42);
        let long = "A".repeat(44);
        for mac in ["", "x", court.as_str(), long.as_str()] {
            for destinataire in ["-> x\n\n", "-> x\nAAAA\n", "-> x\n", ""] {
                let mut entree = format!("age-encryption.org/v1\n{destinataire}--- {mac}\n").into_bytes();
                entree.resize(1024 * 1024, b'A');
                assert_eq!(enveloppe(&entree), None, "{destinataire:?} {mac:?}");
            }
        }
    }

    #[test]
    fn bornes_de_l_en_tete_au_plus_juste() {
        // 256 lignes admises, pas 257 ; un en-tête qui finit au 65 536e octet admis, pas au suivant.
        let lignes = |n: usize| format!("age-encryption.org/v1\n{}--- x\n", "\n".repeat(n)).into_bytes();
        assert!(en_tete_dans_les_bornes(&lignes(254)));
        assert!(!en_tete_dans_les_bornes(&lignes(255)));
        let taille = |n: usize| format!("{}\n--- x\n", "a".repeat(n)).into_bytes();
        assert_eq!(taille(EN_TETE_AGE_MAX - 7).len(), EN_TETE_AGE_MAX);
        assert!(en_tete_dans_les_bornes(&taille(EN_TETE_AGE_MAX - 7)));
        assert!(!en_tete_dans_les_bornes(&taille(EN_TETE_AGE_MAX - 6)));
        for entree in [lignes(254), lignes(255), taille(EN_TETE_AGE_MAX - 7), taille(EN_TETE_AGE_MAX - 6)] {
            assert_eq!(enveloppe(&entree), None);
        }
    }
}
