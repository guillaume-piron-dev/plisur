//! Tests de la boucle de service, au niveau des octets : ce que voit sshd entre le client et `plisur-sftp`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    missing_docs
)]

mod commun;
use commun::*;

use plisur_protocole::drapeaux_ouverture::{CREATION, ECRITURE, TRONCATURE};
use plisur_protocole::{Attributs, CodeStatut, ErreurTrame, Reponse, Requete, lire_paquet};
use plisur_sftp::*;
use proptest::prelude::*;
use std::io::{self, Cursor, Write};

fn flux(requetes: &[Requete]) -> Vec<u8> {
    requetes.iter().flat_map(|r| r.encoder().unwrap()).collect()
}

fn reponses(octets: &[u8]) -> Vec<Reponse> {
    let mut c = Cursor::new(octets);
    let mut v = Vec::new();
    while let Some(corps) = lire_paquet(&mut c).unwrap() {
        v.push(Reponse::decoder(&corps).unwrap());
    }
    v
}

fn session() -> (Session<Memoire>, Memoire) {
    let m = Memoire::default();
    (Session::new(m.clone(), droits()), m)
}

fn init() -> Requete {
    Requete::Init { version: 3, extensions: vec![] }
}

fn ouvrir(id: u32, chemin: &str) -> Requete {
    Requete::Open { id, chemin: chemin.into(), drapeaux: ECRITURE | CREATION | TRONCATURE, attrs: Attributs::default() }
}

#[test]
fn depot_complet_de_bout_en_bout() {
    let (s, m) = session();
    let poignee = 0u32.to_be_bytes().to_vec();
    let entree = flux(&[
        init(),
        Requete::Realpath { id: 1, chemin: b".".to_vec() },
        ouvrir(2, "/envoyer/cabinet/bilan.pdf.filepart"),
        Requete::Write { id: 3, handle: poignee.clone(), decalage: 0, donnees: b"%PDF-1.7".to_vec() },
        Requete::Close { id: 4, handle: poignee },
        Requete::Rename {
            id: 5,
            ancien: b"/envoyer/cabinet/bilan.pdf.filepart".to_vec(),
            nouveau: b"/envoyer/cabinet/bilan.pdf".to_vec(),
        },
    ]);
    let mut sortie = Vec::new();
    let fin = servir(&mut Cursor::new(entree), &mut sortie, s);
    assert!(fin.arret.is_none(), "{:?}", fin.arret);
    assert_eq!(fin.bilan.remis, 1);
    let r = reponses(&sortie);
    assert_eq!(r.len(), 6);
    assert!(matches!(r[0], Reponse::Version { version: 3, .. }));
    assert!(matches!(&r[2], Reponse::Handle { id: 2, handle } if handle == &0u32.to_be_bytes()));
    for (i, id) in [(3, 3), (4, 4), (5, 5)] {
        assert!(matches!(r[i], Reponse::Status { id: x, code: CodeStatut::Ok, .. } if x == id), "{:?}", r[i]);
    }
    assert_eq!(m.0.borrow().remis[0].3.nom, "bilan.pdf");
}

#[test]
fn paquet_indecodable_avec_identifiant_recoit_une_erreur_et_la_session_continue() {
    let (s, _) = session();
    let mut entree = flux(&[init()]);
    // Paquet OPEN (type 3) d'identifiant 7, tronqué juste après l'identifiant.
    entree.extend_from_slice(&[0, 0, 0, 5, 3, 0, 0, 0, 7]);
    entree.extend(flux(&[Requete::Realpath { id: 8, chemin: b"/".to_vec() }]));
    let mut sortie = Vec::new();
    let fin = servir(&mut Cursor::new(entree), &mut sortie, s);
    assert!(fin.arret.is_none());
    let r = reponses(&sortie);
    assert!(matches!(r[1], Reponse::Status { id: 7, code: CodeStatut::BadMessage, .. }), "{:?}", r[1]);
    assert!(matches!(r[2], Reponse::Name { id: 8, .. }));
}

#[test]
fn rien_avant_init() {
    let (s, _) = session();
    let mut entree = vec![0, 0, 0, 5, 3, 0, 0, 0, 7];
    entree.extend(flux(&[init()]));
    let mut sortie = Vec::new();
    let fin = servir(&mut Cursor::new(entree), &mut sortie, s);
    assert!(matches!(fin.arret, Some(Arret::Protocole(_))));
    assert!(sortie.is_empty());
}

#[test]
fn paquet_geant_coupe_la_session_et_abandonne_le_depot_en_cours() {
    let (s, m) = session();
    let poignee = 0u32.to_be_bytes().to_vec();
    let mut entree = flux(&[
        init(),
        ouvrir(1, "/envoyer/cabinet/x"),
        Requete::Write { id: 2, handle: poignee, decalage: 0, donnees: b"debut".to_vec() },
    ]);
    entree.extend_from_slice(&u32::MAX.to_be_bytes());
    let mut sortie = Vec::new();
    let fin = servir(&mut Cursor::new(entree), &mut sortie, s);
    assert!(matches!(fin.arret, Some(Arret::Trame(ErreurTrame::TropGrand(_)))));
    assert_eq!(fin.bilan.abandonnes, 1);
    assert!(m.0.borrow().remis.is_empty());
}

#[test]
fn flux_coupe_au_milieu_d_un_paquet() {
    let (s, _) = session();
    let mut entree = flux(&[init(), ouvrir(1, "/envoyer/cabinet/x")]);
    let fin_complete = entree.len();
    entree.extend(flux(&[Requete::Write { id: 2, handle: vec![0, 0, 0, 0], decalage: 0, donnees: vec![1; 100] }]));
    entree.truncate(fin_complete + 20);
    let fin = servir(&mut Cursor::new(entree), &mut Vec::new(), s);
    assert!(matches!(fin.arret, Some(Arret::Trame(ErreurTrame::FinInattendue))));
    assert_eq!(fin.bilan.abandonnes, 1);
}

struct SortieCassee;

impl Write for SortieCassee {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "client parti"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn sortie_cassee_arrete_proprement() {
    let (s, _) = session();
    let entree = flux(&[init(), Requete::Realpath { id: 1, chemin: b"/".to_vec() }]);
    let fin = servir(&mut Cursor::new(entree), &mut SortieCassee, s);
    assert!(matches!(fin.arret, Some(Arret::Ecriture(_))));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Des octets quelconques après l'initialisation : jamais de panique, toujours une sortie bien formée, et
    /// chaque dépôt ouvert finit remis ou abandonné.
    #[test]
    fn octets_quelconques(bruit in proptest::collection::vec(any::<u8>(), 0..512)) {
        let (s, m) = session();
        let mut entree = flux(&[init()]);
        entree.extend(bruit);
        let mut sortie = Vec::new();
        let _fin = servir(&mut Cursor::new(entree), &mut sortie, s);
        let mut c = Cursor::new(sortie);
        while let Some(corps) = lire_paquet(&mut c).unwrap() {
            prop_assert!(Reponse::decoder(&corps).is_ok());
        }
        let j = m.0.borrow();
        prop_assert_eq!(j.ouverts, j.remis.len() + j.abandons);
    }
}
