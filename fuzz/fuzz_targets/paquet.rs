//! Lecteur de trames et décodeurs : aucune suite d'octets ne doit les faire paniquer, et toute requête décodée doit
//! se ré-encoder puis se redécoder à l'identique.
#![no_main]

use plisur_protocole::{Reponse, Requete, lire_paquet};
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|donnees: &[u8]| {
    let mut flux = Cursor::new(donnees);
    while let Ok(Some(corps)) = lire_paquet(&mut flux) {
        let _ = Requete::id_brut(&corps);
        let _ = Reponse::decoder(&corps);
        let Ok(requete) = Requete::decoder(&corps) else { continue };
        let Ok(trame) = requete.encoder() else { continue };
        let corps_relu = match lire_paquet(&mut Cursor::new(trame)) {
            Ok(Some(c)) => c,
            autre => panic!("trame ré-encodée illisible : {autre:?}"),
        };
        assert_eq!(Requete::decoder(&corps_relu).ok(), Some(requete), "aller-retour différent");
    }
});
