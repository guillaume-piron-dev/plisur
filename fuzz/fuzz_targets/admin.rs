//! Ce que `plisur-admin` lit de fichiers écrits à la main ou exportés d'ailleurs (#9) : l'export d'un annuaire
//! (`compte importer`), `derogation.txt`, `revoques.txt`, la configuration d'OpenSSH qu'il relit, la liste des
//! destinataires d'un compte ; et l'anonymisation du diagnostic, qui ne doit laisser passer aucun nom de compte. Le
//! premier octet choisit le lecteur ; le reste est l'entrée. Linux seulement, comme `plisur-admin`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use plisur_admin::{annuaire, compte, derogation, diagnostic, ssh, valider_nom};

fn car_de_nom(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
}

/// `nom` apparaît-il comme mot entier dans `texte` ?
fn mot_entier(texte: &str, nom: &str) -> bool {
    texte.match_indices(nom).any(|(i, _)| {
        let avant = texte.get(..i).and_then(|a| a.chars().next_back());
        let apres = texte.get(i + nom.len()..).and_then(|a| a.chars().next());
        !avant.is_some_and(car_de_nom) && !apres.is_some_and(car_de_nom)
    })
}

fuzz_target!(|donnees: &[u8]| {
    let Some((&choix, reste)) = donnees.split_first() else { return };
    let Ok(texte) = std::str::from_utf8(reste) else { return };
    match choix % 6 {
        0 => {
            if let Ok(lignes) = annuaire::lire(texte) {
                for l in lignes {
                    assert!(l.numero >= 1, "numéro de ligne à partir de 1");
                }
            }
        }
        1 => {
            // Un port accepté se réécrit et se relit à l'identique.
            if let Some(p) = derogation::lire_texte(texte) {
                assert!(p != 0);
                assert_eq!(derogation::lire_texte(&format!("port {p}\n")), Some(p));
            }
        }
        2 => {
            let _ = ssh::lire_reglages(texte);
        }
        3 => {
            if let Ok(noms) = ssh::lire_revoques(Some(texte)) {
                for n in &noms {
                    assert!(valider_nom(n).is_ok(), "nom révoqué accepté sans être valide : {n:?}");
                }
            }
        }
        4 => {
            let _ = compte::texte_destinataires(texte);
        }
        _ => {
            // Première ligne : des noms de compte ; le reste : le texte du rapport. Aucun nom valide ne doit rester comme
            // mot entier (sauf un nom qui a la forme même du remplacement, « compte-N »).
            let (tete, corps) = texte.split_once('\n').unwrap_or((texte, ""));
            let noms: Vec<String> = tete
                .split(' ')
                .filter(|n| valider_nom(n).is_ok())
                .filter(|n| !n.strip_prefix("compte-").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())))
                .map(str::to_owned)
                .collect();
            let sortie = diagnostic::anonymiser(corps, &noms);
            for n in &noms {
                assert!(!mot_entier(&sortie, n), "nom resté dans le diagnostic : {n:?}");
            }
        }
    }
});
