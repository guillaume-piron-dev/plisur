//! Ce que `plisur serveur audit` et la sonde (EXG-27) lisent d'un serveur quelconque **avant tout échange de clés**,
//! donc sans authentification (#9, revue du 23/12) : la ligne de version, un paquet SSH non chiffré, la charge d'un
//! `KEXINIT`. La même entrée est lue des trois façons, comme le même flux venu du réseau. Aucune ne doit paniquer ; une
//! version acceptée commence par « SSH-2.0- », sans caractère de contrôle, bornée ; un paquet accepté rend une charge
//! non vide et bornée ; un `KEXINIT` accepté n'annonce que des noms non vides, en ASCII visible, sans virgule.
#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use plisur_client::audit;

fn noms_sains(noms: &[String]) -> bool {
    noms.iter().all(|n| !n.is_empty() && n.bytes().all(|o| o.is_ascii_graphic() && o != b','))
}

fuzz_target!(|donnees: &[u8]| {
    if let Ok(v) = audit::lire_version(&mut Cursor::new(donnees)) {
        assert!(v.starts_with("SSH-2.0-"), "version acceptée sans « SSH-2.0- »");
        assert!(!v.chars().any(char::is_control), "caractère de contrôle dans une version acceptée");
        assert!(v.chars().count() <= 255, "version acceptée plus longue qu'une ligne");
    }
    if let Ok(charge) = audit::lire_paquet(&mut Cursor::new(donnees)) {
        assert!(!charge.is_empty() && charge.len() < 35_000, "charge hors bornes acceptée");
        if let Ok(a) = audit::lire_kexinit(&charge) {
            assert!(noms_sains(&a.echanges) && noms_sains(&a.cles_d_hote), "nom refusé accepté");
        }
    }
    if let Ok(a) = audit::lire_kexinit(donnees) {
        for liste in
            [&a.echanges, &a.cles_d_hote, &a.chiffrements_aller, &a.chiffrements_retour, &a.integrite, &a.compression]
        {
            assert!(noms_sains(liste), "nom refusé accepté dans un KEXINIT");
        }
    }
});
