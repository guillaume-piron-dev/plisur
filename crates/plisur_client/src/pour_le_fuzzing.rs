//! Points d'entrée des cibles `lecteurs` et `agent_ia` (`fuzz/fuzz_targets/`), compilés seulement sous `cargo fuzz`
//! (`--cfg fuzzing`) : jamais dans le client livré. Chacun lit son entrée sans jamais paniquer ; s'il l'accepte, il
//! vérifie qu'elle était dans sa seule écriture (réécrite, puis relue, elle redonne la même chose) et panique sinon :
//! c'est ce que le fuzzing cherche.
#![allow(clippy::panic, missing_docs)]

use std::io::Cursor;
use std::path::{Component, Path};

use base64::Engine as _;

use crate::carte::Carte;
use crate::envoi::{ENTETE_MORCEAU, Etat, MORCEAUX_MAX};
use crate::historique::{self, Recu};
use crate::kit::Kit;
use crate::ouverture::{self, Lu, TAILLE_MAX_ENTETE, TAILLE_MAX_MORCEAU};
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
/// de même pour le fichier des reçus ouverts et pour celui des refus (#61), lus sur le même texte.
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
    // Le même texte lu comme `recus_ouverts.txt` (état « Nouveau / Ouvert » de l'écran Reçus, #13).
    let (ouverts, illisibles) = historique::ouverts_depuis_texte(texte);
    if ouverts.len().saturating_add(illisibles) != lignes {
        panic!("ligne des reçus ouverts perdue");
    }
    let refait: String = ouverts.iter().map(|e| historique::ligne_ouvert(e)).collect();
    if historique::ouverts_depuis_texte(&refait) != (ouverts, 0) {
        panic!("reçus ouverts réécrits relus autrement");
    }
    // Le même texte lu comme `refus_recus.txt` (refus à mettre de côté, #61).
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
