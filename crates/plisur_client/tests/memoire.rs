//! La mémoire que prend l'ouverture ne dépend pas du nombre de fichiers laissés par un déposant (relecture du 24/12,
//! point 7). Seul dans son programme : la mesure est celle de tout le processus.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, missing_docs)]

use plisur_client::carnet::Carnet;
use plisur_client::envoi::chiffrer;
use plisur_client::identite::Identite;
use plisur_client::ouverture::{TAILLE_MAX_MANIFESTE, ouvrir_dossier};

/// Le plus de mémoire que ce processus ait occupé, en Mio.
fn pic() -> u64 {
    let etat = std::fs::read_to_string("/proc/self/status").unwrap();
    let ligne = etat.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    ligne.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
}

#[test]
fn faux_manifestes_lus_un_a_la_fois() {
    let t = tempfile::tempdir().unwrap();
    let bureau = Identite::creer(&t.path().join("bureau"), "bureau").unwrap();
    let carnet = Carnet::ouvrir(&t.path().join("bureau")).unwrap();
    let boite = t.path().join("boite");
    std::fs::create_dir(&boite).unwrap();
    let mut clair = b"plisur-envoi v1\n".to_vec();
    clair.resize(usize::try_from(TAILLE_MAX_MANIFESTE).unwrap(), b'a');
    let chiffre = chiffrer(&bureau.carte().unwrap().destinataire().unwrap(), &clair).unwrap();
    let ouvrir = |jusqu_a: u32| {
        for i in 0..jusqu_a {
            std::fs::write(boite.join(format!("{i:032x}.age")), &chiffre).unwrap();
        }
        let o = ouvrir_dossier(&bureau, &carnet, &boite, &t.path().join("vers")).unwrap();
        assert_eq!(o.refuses.len(), usize::try_from(jusqu_a).unwrap());
        pic()
    };
    let (un, six) = (ouvrir(1), ouvrir(6));
    assert!(six < un + 24, "un manifeste : {un} Mio ; six : {six} Mio");
}
