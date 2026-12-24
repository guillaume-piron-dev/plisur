//! Copie distante du journal des remises (EXG-17, doc 10 § 4 et § 5).
//!
//! **Envoyer** : chaque maillon pas encore envoyé part au syslog local (`/dev/log`), en une ligne `plisur-journal v1`
//! (celle de `journal exporter` : numéro, heure, empreinte du maillon, comptes, taille ; ni nom ni empreinte du
//! contenu). Le relais syslog ou l'agent du SIEM déjà en place la porte vers une autre machine : Plisur n'ouvre
//! rien sur le réseau. Le dernier numéro envoyé est noté dans [`ENVOYE`].
//!
//! **Comparer** : des lignes `plisur-journal v1` rendues par cette autre machine sont rapprochées du journal. Une
//! empreinte différente dit un journal réécrit à partir de ce maillon ; un numéro absent du journal, sans avoir été
//! retiré par la conservation, dit des maillons retirés ; une copie qui s'arrête avant le journal, un envoi en retard.
//!
//! **Restaurer** (#59) : `plisur-admin restaurer` note la tête du journal restauré dans [`RESTAURATION`] ; le
//! premier envoi qui suit porte cette marque à la copie, avant les maillons. La comparaison coupe alors la copie en
//! deux époques, mais seulement si l'administrateur confirme la restauration : une marque seule ne prouve rien, celui
//! qui réécrit le journal pourrait en envoyer une.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use plisur_facteur::journal::{Lu, Maillon};

/// Fichier où est noté le dernier numéro de maillon envoyé au syslog.
pub const ENVOYE: &str = "/var/lib/plisur/journal_envoye";

/// Fichier où `plisur-admin restaurer` note la marque de restauration à envoyer (#59). Renommé en
/// `….envoyee` une fois la marque partie au syslog.
pub const RESTAURATION: &str = "/var/lib/plisur/journal_restauration";

/// Une restauration déclarée : tête du journal restauré et heure de la restauration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marque {
    /// Numéro du dernier maillon du journal restauré (0 : journal vide).
    pub tete: u64,
    /// Son empreinte.
    pub empreinte: String,
    /// Heure de la restauration (secondes depuis 1970, UTC) : c'est elle que l'administrateur confirme.
    pub restauration: u64,
}

/// Le contenu du fichier [`RESTAURATION`].
pub fn texte_marque(m: &Marque) -> String {
    format!("tete {}\nmaillon {}\nrestauration {}\n", m.tete, m.empreinte, m.restauration)
}

fn empreinte_valide(e: &str) -> bool {
    e.len() == 64 && e.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Relit le fichier [`RESTAURATION`] (`None` : pas de marque à envoyer).
pub fn lire_marque(texte: Option<&str>) -> Result<Option<Marque>, String> {
    let Some(texte) = texte else { return Ok(None) };
    let erreur = || format!("{RESTAURATION} illisible : lignes « tete », « maillon », « restauration » attendues");
    let mut l = texte.lines();
    let mut champ = |cle: &str| l.next().and_then(|x| x.strip_prefix(cle)).and_then(|x| x.strip_prefix(' '));
    let tete = champ("tete").and_then(|v| v.parse().ok()).ok_or_else(erreur)?;
    let empreinte = champ("maillon").filter(|v| empreinte_valide(v)).ok_or_else(erreur)?.to_owned();
    let restauration = champ("restauration").and_then(|v| v.parse().ok()).ok_or_else(erreur)?;
    Ok(Some(Marque { tete, empreinte, restauration }))
}

/// Le message syslog d'une marque de restauration (même format que les maillons, `"evenement":"restauration"` ;
/// `heure` : celle de la restauration).
pub fn message_syslog_marque(m: &Marque) -> String {
    format!(
        "<30>plisur-journal: {{\"format\":{},\"evenement\":\"restauration\",\"tete\":{},\"maillon\":{},\
         \"heure\":{}}}",
        crate::siem::chaine(crate::siem::FORMAT_JOURNAL),
        m.tete,
        crate::siem::chaine(&m.empreinte),
        m.restauration
    )
}

/// Le message syslog d'un maillon (facilité `daemon`, gravité information : priorité 30), sans fin de ligne.
pub fn message_syslog(m: &Maillon) -> String {
    format!("<30>plisur-journal: {}", crate::siem::ligne_journal(m).trim_end())
}

/// Le dernier numéro envoyé, d'après le contenu du fichier [`ENVOYE`] (`None` : fichier absent, rien envoyé).
pub fn lire_envoye(texte: Option<&str>) -> Result<u64, String> {
    match texte.map(str::trim) {
        None | Some("") => Ok(0),
        Some(t) => t.parse().map_err(|_| format!("{ENVOYE} : un numéro de maillon attendu, pas « {t} »")),
    }
}

/// Plafond d'un passage (#58) : bien sous la limite par défaut de journald, qui écarte au-delà de 10 000 messages en
/// 30 s par service (journald.conf(5), `RateLimitBurst=`). Un gros retard (premier envoi après une mise à jour, relais
/// longtemps en panne) s'écoule en plusieurs passages du minuteur, sans rien perdre.
pub const LOT: usize = 5000;

/// Les maillons à envoyer d'après `envoye`, au plus `lot`, et combien en resteront pour les passages suivants. Un
/// journal dont la tête est derrière ce qui a déjà été envoyé a perdu des maillons : c'est une erreur, rien n'est
/// envoyé (la comparaison avec la copie dira lesquels).
pub fn a_envoyer(lu: &Lu, envoye: u64, lot: usize) -> Result<(Vec<&Maillon>, usize), String> {
    let (tete, _) = lu.tete();
    if tete < envoye {
        return Err(format!(
            "le journal s'arrête au maillon {tete}, mais le maillon {envoye} a déjà été envoyé : maillons retirés ou \
             journal réécrit (plisur-admin journal verifier --copie)"
        ));
    }
    let tous: Vec<&Maillon> = lu.maillons.iter().filter(|m| m.numero > envoye).collect();
    let reste = tous.len().saturating_sub(lot);
    Ok((tous.into_iter().take(lot).collect(), reste))
}

/// Un maillon vu dans la copie distante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entree {
    /// Numéro du maillon.
    pub numero: u64,
    /// Son empreinte.
    pub empreinte: String,
}

/// La valeur brute du champ `nom` d'un objet JSON plat : nombre ou chaîne sans échappement (les seules valeurs lues
/// ici). Tolère les espaces qu'un SIEM ajoute en reformatant.
fn champ<'a>(objet: &'a str, nom: &str) -> Option<&'a str> {
    let cle = format!("\"{nom}\"");
    let apres = objet.get(objet.find(&cle)?.checked_add(cle.len())?..)?.trim_start();
    let valeur = apres.strip_prefix(':')?.trim_start();
    if let Some(chaine) = valeur.strip_prefix('"') {
        chaine.get(..chaine.find('"')?)
    } else {
        let fin = valeur.find(|c: char| !c.is_ascii_digit()).unwrap_or(valeur.len());
        valeur.get(..fin).filter(|v| !v.is_empty())
    }
}

/// Une copie distante lue.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Copie {
    /// Maillons vus, dans l'ordre de la copie.
    pub vues: Vec<Entree>,
    /// Marques de restauration vues (une marque répétée à l'identique n'est gardée qu'une fois), avec le nombre de
    /// maillons lus avant chacune.
    pub marques: Vec<(Marque, usize)>,
    /// Lignes ignorées (autre chose, ou illisible).
    pub ignorees: u64,
}

/// Une ligne de la copie distante.
enum Ligne {
    Maillon(Entree),
    Marque(Marque),
}

fn lire_ligne(ligne: &str) -> Option<Ligne> {
    let objet = ligne.get(ligne.find('{')?..)?;
    (champ(objet, "format")? == crate::siem::FORMAT_JOURNAL).then_some(())?;
    let empreinte = champ(objet, "maillon").filter(|e| empreinte_valide(e))?.to_owned();
    if champ(objet, "evenement") == Some("restauration") {
        let tete = champ(objet, "tete")?.parse().ok()?;
        let restauration = champ(objet, "heure")?.parse().ok()?;
        return Some(Ligne::Marque(Marque { tete, empreinte, restauration }));
    }
    let numero = champ(objet, "numero")?.parse().ok()?;
    Some(Ligne::Maillon(Entree { numero, empreinte }))
}

/// Lit une copie distante : chaque ligne qui porte un objet `plisur-journal v1` (un préfixe syslog ou d'horodatage
/// devant est toléré) : maillons et marques de restauration.
pub fn lire_copie_entiere(texte: &str) -> Copie {
    let mut c = Copie::default();
    for ligne in texte.lines().filter(|l| !l.trim().is_empty()) {
        match lire_ligne(ligne) {
            Some(Ligne::Maillon(e)) => c.vues.push(e),
            Some(Ligne::Marque(m)) => {
                if !c.marques.iter().any(|(deja, _)| *deja == m) {
                    c.marques.push((m, c.vues.len()));
                }
            }
            None => c.ignorees = c.ignorees.saturating_add(1),
        }
    }
    c
}

/// Lit une copie distante : les maillons vus et le nombre de lignes ignorées (les marques de restauration ne sont
/// ni rendues ni comptées : voir [`lire_copie_entiere`]).
pub fn lire_copie(texte: &str) -> (Vec<Entree>, u64) {
    let c = lire_copie_entiere(texte);
    (c.vues, c.ignorees)
}

/// Ce que donne la comparaison du journal à sa copie distante.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bilan {
    /// Écarts : journal réécrit ou tronqué, copie incohérente.
    pub fautes: Vec<String>,
    /// Maillons comparés et trouvés identiques.
    pub identiques: u64,
    /// Maillons de la copie retirés depuis du journal par la conservation : plus comparables.
    pub retires: u64,
    /// Dernier maillon de la copie et tête du journal, si la copie est en retard.
    pub retard: Option<(u64, u64)>,
    /// Numéros absents de la copie entre son premier et son dernier maillon (hors maillons retirés par la
    /// conservation), par plages : messages perdus en route, par exemple écartés par un syslog saturé (#58).
    pub manquants: Vec<(u64, u64)>,
    /// Restauration déclarée dans la copie (#59) : la marque, et si l'administrateur l'a confirmée.
    pub restauration: Option<(Marque, bool)>,
    /// Restauration confirmée : maillons que la copie avait reçus après la tête de la sauvegarde, perdus avec la
    /// restauration (premier, dernier, nombre).
    pub perdus: Option<(u64, u64, u64)>,
}

/// Rapproche le journal relu (`lu`) de sa copie distante.
pub fn comparer(lu: &Lu, copie: &[Entree]) -> Bilan {
    let mut b = Bilan::default();
    let mut vus: BTreeMap<u64, &str> = BTreeMap::new();
    for e in copie {
        match vus.entry(e.numero) {
            Entry::Occupied(deja) => {
                if *deja.get() != e.empreinte {
                    b.fautes.push(format!(
                        "copie distante incohérente : le maillon {} y figure deux fois, avec deux empreintes",
                        e.numero
                    ));
                }
            }
            Entry::Vacant(place) => {
                place.insert(&e.empreinte);
            }
        }
    }
    // Plages absentes de la copie, à partir de l'ancre de la conservation (ce qui est avant n'est plus comparable).
    let plancher = lu.ancre.as_ref().map_or(0, |a| a.numero);
    let mut precedent: Option<u64> = None;
    for &n in vus.keys() {
        if let Some(p) = precedent {
            let debut = p.saturating_add(1).max(plancher);
            if debut < n {
                b.manquants.push((debut, n.saturating_sub(1)));
            }
        }
        precedent = Some(n);
    }
    let (tete, _) = lu.tete();
    let mut reecrit = None;
    let mut absents = Vec::new();
    for (&numero, &empreinte) in &vus {
        let locale = match (&lu.ancre, lu.maillon(numero)) {
            (_, Some(m)) => Some(m.empreinte.as_str()),
            (Some(a), None) if a.numero == numero => Some(a.empreinte.as_str()),
            (Some(a), None) if numero < a.numero => {
                b.retires = b.retires.saturating_add(1);
                continue;
            }
            _ => None,
        };
        match locale {
            Some(h) if h == empreinte => b.identiques = b.identiques.saturating_add(1),
            Some(_) => {
                reecrit.get_or_insert(numero);
            }
            None => absents.push(numero),
        }
    }
    if let Some(n) = reecrit {
        b.fautes.push(format!(
            "maillon {n} : son empreinte diffère de celle de la copie distante : journal réécrit à partir de ce maillon"
        ));
    }
    if let (Some(premier), Some(dernier)) = (absents.first(), absents.last()) {
        b.fautes.push(format!(
            "{} maillon(s) de la copie distante absent(s) du journal (n° {premier} à {dernier} ; le journal s'arrête au \
             n° {tete}) : maillons retirés",
            absents.len()
        ));
    }
    if let Some((&dernier, _)) = vus.last_key_value()
        && dernier < tete
    {
        b.retard = Some((dernier, tete));
    }
    b
}

/// L'empreinte du maillon `numero` d'après le journal relu : gardé, ancre, ou origine d'un journal vide.
fn empreinte_locale(lu: &Lu, numero: u64) -> Option<&str> {
    match (lu.maillon(numero), &lu.ancre) {
        (Some(m), _) => Some(m.empreinte.as_str()),
        (None, Some(a)) if a.numero == numero => Some(a.empreinte.as_str()),
        (None, None) if numero == 0 => Some(plisur_facteur::journal::ORIGINE),
        _ => None,
    }
}

/// Rapproche le journal de sa copie distante en tenant compte d'une restauration déclarée (#59). `confirmation` :
/// l'heure de restauration que l'administrateur confirme (`journal verifier --copie … --restauration <heure>`).
///
/// Sans marque, c'est [`comparer`]. Avec une marque non confirmée, c'est encore [`comparer`] sur toute la copie (ses
/// fautes restent), plus une faute qui dit la restauration déclarée et comment la confirmer. Confirmée : la copie est
/// coupée à la marque ; avant elle, seuls les maillons jusqu'à la tête restaurée sont comparés, les suivants sont
/// « perdus à la restauration » ; après elle, tout est comparé. La marque doit décrire le journal, et la tête
/// restaurée doit être celle que la copie avait reçue : sinon, faute.
pub fn comparer_copie(lu: &Lu, copie: &Copie, confirmation: Option<u64>) -> Bilan {
    let [(m, position)] = copie.marques.as_slice() else {
        let mut b = comparer(lu, &copie.vues);
        if copie.marques.len() > 1 {
            b.fautes.push(format!(
                "{} restaurations déclarées dans la copie distante : une seule est prise en charge ; ouvrez une \
                 nouvelle copie après chaque restauration",
                copie.marques.len()
            ));
        }
        return b;
    };
    if confirmation != Some(m.restauration) {
        let mut b = comparer(lu, &copie.vues);
        b.fautes.push(format!(
            "restauration déclarée le {} (tête restaurée : maillon {}) : si vous l'avez faite, relancez avec \
             --restauration {} ; sinon, quelqu'un a réécrit le journal",
            crate::horloge::date_utc(m.restauration),
            m.tete,
            m.restauration
        ));
        b.restauration = Some((m.clone(), false));
        return b;
    }
    let (avant, apres) = copie.vues.split_at((*position).min(copie.vues.len()));
    let gardes: Vec<Entree> = avant.iter().filter(|e| e.numero <= m.tete).chain(apres).cloned().collect();
    let mut b = comparer(lu, &gardes);
    let mut perdus: Vec<u64> = avant.iter().map(|e| e.numero).filter(|&n| n > m.tete).collect();
    perdus.sort_unstable();
    perdus.dedup();
    if let (Some(&premier), Some(&dernier)) = (perdus.first(), perdus.last()) {
        b.perdus = Some((premier, dernier, u64::try_from(perdus.len()).unwrap_or(u64::MAX)));
    }
    if empreinte_locale(lu, m.tete) != Some(m.empreinte.as_str()) {
        b.fautes.push(format!(
            "la marque de restauration (tête : maillon {}) ne correspond pas au journal : marque fausse ou journal \
             réécrit depuis",
            m.tete
        ));
    }
    if avant.iter().any(|e| e.numero == m.tete && e.empreinte != m.empreinte) {
        b.fautes.push(format!(
            "le maillon {} restauré n'est pas celui que la copie distante avait reçu : la sauvegarde a été modifiée",
            m.tete
        ));
    }
    b.restauration = Some((m.clone(), true));
    b
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use plisur_facteur::journal::{Journal, Remise, lire};

    fn remise(n: u8) -> Remise {
        Remise {
            id: format!("{n:02x}").repeat(16),
            deposant: "dupont".into(),
            destinataire: "cabinet".into(),
            taille: u64::from(n).saturating_mul(1000),
            sha256: format!("{n:064x}"),
            sha256_manifeste: format!("{:064x}", u16::from(n).saturating_add(500)),
            classique: false,
        }
    }

    /// Un journal des remises `numeros`, dans un fichier temporaire ; rend son texte.
    fn journal(numeros: &[u8]) -> String {
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("journal.txt");
        let mut j = Journal::ouvrir(&chemin).unwrap();
        for (i, n) in numeros.iter().enumerate() {
            j.ajouter(remise(*n), 1_798_000_000u64.saturating_add(u64::try_from(i).unwrap())).unwrap();
        }
        std::fs::read_to_string(&chemin).unwrap_or_default()
    }

    /// La copie distante, telle que le syslog l'aurait gardée (préfixe d'horodatage et d'hôte compris).
    fn copie_de(texte: &str) -> String {
        lire(texte)
            .unwrap()
            .maillons
            .iter()
            .map(|m| format!("Dec 23 19:00:00 serveur {}\n", message_syslog(m).trim_start_matches("<30>")))
            .collect()
    }

    #[test]
    fn message_syslog_une_ligne_lisible_par_la_comparaison() {
        let t = journal(&[1, 2]);
        let lu = lire(&t).unwrap();
        let m = message_syslog(&lu.maillons[0]);
        assert!(m.starts_with("<30>plisur-journal: {\"format\":\"plisur-journal v1\""));
        assert!(!m.contains('\n'));
        let (vues, ignorees) = lire_copie(&copie_de(&t));
        assert_eq!(ignorees, 0);
        assert_eq!(vues.iter().map(|e| e.numero).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(vues[1].empreinte, lu.maillons[1].empreinte);
    }

    #[test]
    fn copie_conforme_et_copie_reformatee() {
        let t = journal(&[1, 2, 3]);
        let lu = lire(&t).unwrap();
        let (vues, _) = lire_copie(&copie_de(&t));
        let b = comparer(&lu, &vues);
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.identiques, b.retard), (3, None));
        // un SIEM qui remet des espaces dans l'objet
        let reformatee = copie_de(&t).replace("\":", "\" : ").replace(',', ", ");
        let (vues, ignorees) = lire_copie(&reformatee);
        assert_eq!((ignorees, comparer(&lu, &vues).identiques), (0, 3));
    }

    #[test]
    fn journal_reecrit_en_entier_vu_par_la_copie() {
        // root retire la remise 3 et recalcule toute la chaîne : le journal se vérifie, mais plus contre sa copie
        let avant = journal(&[1, 2, 3, 4, 5]);
        let apres = journal(&[1, 2, 4, 5]);
        assert!(lire(&apres).is_ok(), "la chaîne réécrite est cohérente en elle-même");
        let (vues, _) = lire_copie(&copie_de(&avant));
        let b = comparer(&lire(&apres).unwrap(), &vues);
        assert_eq!(b.identiques, 2);
        assert!(b.fautes.iter().any(|f| f.starts_with("maillon 3 : son empreinte diffère")), "{:?}", b.fautes);
        assert!(b.fautes.iter().any(|f| f.contains("1 maillon(s)") && f.contains("n° 5 à 5")), "{:?}", b.fautes);
    }

    #[test]
    fn retard_retrait_par_la_conservation_et_copie_incoherente() {
        let t = journal(&[1, 2, 3, 4]);
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("journal.txt");
        std::fs::write(&chemin, &t).unwrap();
        let copie_complete = copie_de(&t);
        // la conservation retire les maillons 1 et 2 : 1 n'est plus comparable, 2 est l'ancre
        Journal::ouvrir(&chemin).unwrap().retirer_jusqu_a(2).unwrap();
        let lu = lire(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
        let (vues, _) = lire_copie(&copie_complete);
        let b = comparer(&lu, &vues);
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.retires, b.identiques), (1, 3));
        // une copie qui s'arrête au maillon 2
        let courte: Vec<Entree> = vues.iter().filter(|e| e.numero <= 2).cloned().collect();
        assert_eq!(comparer(&lu, &courte).retard, Some((2, 4)));
        // le même maillon deux fois, avec deux empreintes
        let mut double = vues.clone();
        double.push(Entree { numero: 3, empreinte: "0".repeat(64) });
        assert!(comparer(&lu, &double).fautes.iter().any(|f| f.contains("deux empreintes")));
    }

    #[test]
    fn envoi_reprend_apres_le_dernier_envoye() {
        let lu = lire(&journal(&[1, 2, 3])).unwrap();
        assert_eq!(lire_envoye(None).unwrap(), 0);
        assert_eq!(lire_envoye(Some("2\n")).unwrap(), 2);
        assert!(lire_envoye(Some("deux")).is_err());
        let numeros = |(l, reste): (Vec<&Maillon>, usize)| (l.iter().map(|m| m.numero).collect::<Vec<_>>(), reste);
        assert_eq!(numeros(a_envoyer(&lu, 2, LOT).unwrap()), (vec![3], 0));
        assert!(a_envoyer(&lu, 3, LOT).unwrap().0.is_empty());
        assert!(a_envoyer(&lu, 7, LOT).is_err(), "journal derrière ce qui a été envoyé");
    }

    #[test]
    fn envoi_par_lots_sans_rien_perdre() {
        // #58 : un gros retard part en plusieurs passages, chacun sous la limite du syslog local
        let lu = lire(&journal(&[1, 2, 3, 4, 5])).unwrap();
        let numeros = |(l, reste): (Vec<&Maillon>, usize)| (l.iter().map(|m| m.numero).collect::<Vec<_>>(), reste);
        assert_eq!(numeros(a_envoyer(&lu, 0, 2).unwrap()), (vec![1, 2], 3));
        assert_eq!(numeros(a_envoyer(&lu, 2, 2).unwrap()), (vec![3, 4], 1));
        assert_eq!(numeros(a_envoyer(&lu, 4, 2).unwrap()), (vec![5], 0));
        assert_eq!(numeros(a_envoyer(&lu, 5, 2).unwrap()), (vec![], 0));
        const { assert!(LOT < 10_000, "sous la limite par défaut de journald") };
    }

    #[test]
    fn trous_de_la_copie_signales() {
        // #58 : des lignes perdues en route ; la copie reste juste pour ce qu'elle a, mais incomplète
        let t = journal(&[1, 2, 3, 4, 5, 6]);
        let lu = lire(&t).unwrap();
        let (vues, _) = lire_copie(&copie_de(&t));
        let trouee: Vec<Entree> = vues.into_iter().filter(|e| ![3, 4].contains(&e.numero)).collect();
        let b = comparer(&lu, &trouee);
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.identiques, b.manquants.clone()), (4, vec![(3, 4)]));
        // ce qui est avant l'ancre de la conservation ne compte pas comme un trou
        let d = tempfile::tempdir().unwrap();
        let chemin = d.path().join("journal.txt");
        std::fs::write(&chemin, &t).unwrap();
        Journal::ouvrir(&chemin).unwrap().retirer_jusqu_a(3).unwrap();
        let lu = lire(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
        let (vues, _) = lire_copie(&copie_de(&t));
        let trouee: Vec<Entree> = vues.into_iter().filter(|e| [1, 5, 6].contains(&e.numero)).collect();
        assert_eq!(comparer(&lu, &trouee).manquants, vec![(3, 4)]);
    }

    #[test]
    fn lignes_etrangeres_ignorees() {
        let (vues, ignorees) = lire_copie(
            "Dec 23 sshd[1]: Accepted publickey\n{\"format\":\"autre v1\",\"numero\":1,\"maillon\":\"00\"}\n\
             {\"format\":\"plisur-journal v1\",\"numero\":2,\"maillon\":\"zz\"}\n",
        );
        assert_eq!((vues.len(), ignorees), (0, 3));
    }

    /// La copie d'une restauration (#59) : la copie avait reçu les remises 1 à 4 ; la sauvegarde restaurée s'arrêtait à
    /// la 2 ; la restauration (heure `heure`) est marquée ; l'envoi repart du premier maillon et les remises 7 et 8 de
    /// l'après-restauration reprennent les numéros 3 et 4. Rend la copie et le journal d'après la restauration.
    fn copie_avec_restauration(sauvegarde: &[u8], heure: u64) -> (String, Lu) {
        let avant = journal(&[1, 2, 3, 4]);
        let restaure = lire(&journal(sauvegarde)).unwrap();
        let (tete, empreinte) = restaure.tete();
        let marque = Marque { tete, empreinte: empreinte.to_owned(), restauration: heure };
        let mut apres_numeros = sauvegarde.to_vec();
        apres_numeros.extend_from_slice(&[7, 8]);
        let apres = journal(&apres_numeros);
        let ligne_marque =
            format!("Dec 24 06:00:00 serveur {}\n", message_syslog_marque(&marque).trim_start_matches("<30>"));
        (format!("{}{ligne_marque}{}", copie_de(&avant), copie_de(&apres)), lire(&apres).unwrap())
    }

    #[test]
    fn marque_de_restauration_ecrite_relue_et_vue_dans_la_copie() {
        let m = Marque { tete: 2, empreinte: "ab".repeat(32), restauration: 1_798_100_000 };
        assert_eq!(lire_marque(Some(&texte_marque(&m))).unwrap(), Some(m.clone()));
        assert_eq!(lire_marque(None).unwrap(), None);
        for faux in ["", "tete 2\n", "tete x\nmaillon 00\nrestauration 1\n", "maillon ab\ntete 2\nrestauration 1\n"] {
            assert!(lire_marque(Some(faux)).is_err(), "{faux:?}");
        }
        let syslog = message_syslog_marque(&m);
        assert!(!syslog.contains('\n'));
        // répétée à l'identique (envoi recommencé après une coupure) : une seule marque
        let copie = format!("{syslog}\n{syslog}\n");
        let c = lire_copie_entiere(&copie);
        assert_eq!((c.vues.len(), c.marques.len(), c.ignorees), (0, 1, 0));
        assert_eq!(c.marques[0], (m, 0));
        // l'ancienne lecture ne voit pas la marque et ne la compte pas comme ignorée
        assert_eq!(lire_copie(&copie), (vec![], 0));
    }

    #[test]
    fn restauration_non_confirmee_reste_en_faute() {
        let (copie, lu) = copie_avec_restauration(&[1, 2], 1_798_100_000);
        let c = lire_copie_entiere(&copie);
        for confirmation in [None, Some(1_798_100_001)] {
            let b = comparer_copie(&lu, &c, confirmation);
            assert!(b.fautes.iter().any(|f| f.contains("--restauration 1798100000")), "{:?}", b.fautes);
            assert!(b.fautes.len() > 1, "les fautes de la comparaison simple restent : {:?}", b.fautes);
            assert_eq!(b.restauration.as_ref().map(|(m, ok)| (m.tete, *ok)), Some((2, false)));
            assert_eq!(b.perdus, None);
        }
    }

    #[test]
    fn restauration_confirmee_coupe_la_copie_en_deux_epoques() {
        let (copie, lu) = copie_avec_restauration(&[1, 2], 1_798_100_000);
        let b = comparer_copie(&lu, &lire_copie_entiere(&copie), Some(1_798_100_000));
        assert!(b.fautes.is_empty(), "{:?}", b.fautes);
        assert_eq!((b.identiques, b.perdus, b.retard), (4, Some((3, 4, 2)), None));
        assert!(b.manquants.is_empty(), "{:?}", b.manquants);
        assert_eq!(b.restauration.map(|(m, ok)| (m.tete, ok)), Some((2, true)));
    }

    #[test]
    fn restauration_d_une_sauvegarde_modifiee_vue() {
        // la « sauvegarde » restaurée n'est pas un début du journal d'avant : sa remise 2 est une autre
        let (copie, lu) = copie_avec_restauration(&[1, 5], 1_798_100_000);
        let b = comparer_copie(&lu, &lire_copie_entiere(&copie), Some(1_798_100_000));
        assert!(b.fautes.iter().any(|f| f.contains("la sauvegarde a été modifiée")), "{:?}", b.fautes);
    }

    #[test]
    fn marque_qui_ne_decrit_pas_le_journal_et_marques_multiples() {
        let (copie, _) = copie_avec_restauration(&[1, 2], 1_798_100_000);
        // journal sans rapport avec la marque
        let autre = lire(&journal(&[9, 10, 11])).unwrap();
        let b = comparer_copie(&autre, &lire_copie_entiere(&copie), Some(1_798_100_000));
        assert!(b.fautes.iter().any(|f| f.contains("ne correspond pas au journal")), "{:?}", b.fautes);
        // deux restaurations différentes : refus de couper
        let (seconde, lu) = copie_avec_restauration(&[1, 2], 1_798_200_000);
        let deux = lire_copie_entiere(&format!("{copie}{seconde}"));
        assert_eq!(deux.marques.len(), 2);
        let b = comparer_copie(&lu, &deux, Some(1_798_200_000));
        assert!(b.fautes.iter().any(|f| f.starts_with("2 restaurations déclarées")), "{:?}", b.fautes);
    }
}
