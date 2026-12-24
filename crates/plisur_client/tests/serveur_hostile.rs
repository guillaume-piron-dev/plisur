//! Le client face à un serveur compromis ou en panne (menace A3) : rien de ce qu'il dit ne trompe l'utilisateur, ni
//! n'empêche de recevoir le reste.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    missing_docs
)]

mod commun;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use commun::{Annonce, Contenu, Scenario, connecter, honnete, lancer};
use plisur_client::accuses;
use plisur_client::carnet::Carnet;
use plisur_client::envoi::{DepotDossier, Envoi};
use plisur_client::identite::Identite;
use plisur_client::ssh::{DOSSIER_BOITE, DOSSIER_OUVERTS, effacer_ouverts, recevoir_et_ouvrir};

/// Un envoi d'Alice à Bureau, tel que le serveur le présente dans `/recus`, et le poste de Bureau, qui a vérifié Alice.
fn envoi_pour_bureau(racine: &Path) -> (PathBuf, Vec<Annonce>) {
    let (a, b) = (racine.join("alice"), racine.join("bureau"));
    let (alice, bureau) = (Identite::creer(&a, "alice").unwrap(), Identite::creer(&b, "bureau").unwrap());
    let (ca, cb) = (Carnet::ouvrir(&a).unwrap(), Carnet::ouvrir(&b).unwrap());
    for (carnet, moi, autre) in [(&ca, &alice, &bureau), (&cb, &bureau, &alice)] {
        carnet.ajouter(autre.carte().unwrap()).unwrap();
        let numero = carnet.numero(autre.nom(), &moi.carte().unwrap()).unwrap();
        carnet.verifier(autre.nom(), &numero, &moi.carte().unwrap(), 1).unwrap();
    }
    let source = racine.join("contrat.pdf");
    std::fs::write(&source, b"CONTRAT").unwrap();
    let depot = racine.join("depot");
    let mut e = Envoi::nouveau(&a, &ca, "bureau", &source, 1).unwrap();
    e.poursuivre(&alice, &ca, &mut DepotDossier::new(&depot).unwrap()).unwrap();
    let mut chemins: Vec<PathBuf> = std::fs::read_dir(&depot).unwrap().map(|f| f.unwrap().path()).collect();
    chemins.sort();
    let annonces = chemins
        .iter()
        .map(|c| honnete(&c.file_name().unwrap().to_string_lossy(), &std::fs::read(c).unwrap()))
        .collect();
    (b, annonces)
}

/// Des fichiers fautifs (nom dangereux, nom d'un dossier du client, taille fausse, erreur de lecture) avant un bon
/// envoi : ils sont sautés et signalés, l'envoi s'ouvre et s'efface du serveur ; rien hors de la boîte n'est touché.
#[test]
fn un_fichier_fautif_n_arrete_pas_la_reception() {
    let t = tempfile::tempdir().unwrap();
    let (bureau, bons) = envoi_pour_bureau(t.path());
    let voisin = bureau.join("identite.txt");
    let menteur = |nom: &str, taille, contenu| Annonce { nom: nom.to_owned(), taille, contenu };
    let mut recus = vec![
        honnete("../../identite.txt", b"x"),
        honnete(".cache", b"x"),
        honnete("Ouverts", b"x"),
        honnete(&format!("{}.age", "a".repeat(200)), b"x"),
        menteur("000_long.age", 2, Contenu::Octets(b"trop long".to_vec())),
        menteur("000_court.age", 20, Contenu::Octets(b"court".to_vec())),
        menteur("000_panne.age", 5, Contenu::Erreur("disque du serveur en panne".to_owned())),
        menteur("000_enorme.age", u64::MAX, Contenu::Octets(Vec::new())),
    ];
    recus.extend(bons.clone());
    let (serveur, vu) =
        lancer(Scenario { dossiers: BTreeMap::from([("/recus".to_owned(), recus)]), ..Scenario::default() });
    let (identite, carnet) = (Identite::lire(&bureau).unwrap(), Carnet::ouvrir(&bureau).unwrap());
    let vers = t.path().join("arrivee");
    let mut c = connecter(&serveur, &bureau);
    let r = recevoir_et_ouvrir(&mut c, &identite, &carnet, &bureau, &vers, false, None).unwrap();
    c.fermer();
    assert_eq!(r.reception.interrompue, None);
    assert_eq!((r.reception.sautes.len(), r.avis.len()), (8, 8), "{:?}", r.avis);
    assert!(r.avis.iter().any(|a| a.contains("disque du serveur en panne")), "{:?}", r.avis);
    assert_eq!(std::fs::read(vers.join("contrat.pdf")).unwrap(), b"CONTRAT");
    assert_eq!((r.reception.telecharges, r.effaces), (2, 2));
    let effaces = vu.effaces.lock().unwrap().clone();
    assert_eq!(effaces, bons.iter().map(|a| format!("/recus/{}", a.nom)).collect::<Vec<_>>());
    assert!(std::fs::metadata(&voisin).unwrap().len() > 100, "un nom « ../../ » ne touche à rien");
    let restes: Vec<_> = std::fs::read_dir(bureau.join(DOSSIER_BOITE)).unwrap().map(|e| e.unwrap()).collect();
    assert!(restes.iter().all(|e| e.path().is_dir()), "aucun téléchargement à moitié fait : {restes:?}");
}

/// La liaison tombe après un envoi entier : ce qui est arrivé s'ouvre, et la coupure est dite.
#[test]
fn liaison_coupee_ce_qui_est_arrive_s_ouvre() {
    let t = tempfile::tempdir().unwrap();
    let (bureau, mut recus) = envoi_pour_bureau(t.path());
    recus.push(Annonce { nom: "zzz.age".to_owned(), taille: 5, contenu: Contenu::Coupure });
    recus.push(honnete("zzzz.age", b"jamais atteint"));
    let (serveur, vu) =
        lancer(Scenario { dossiers: BTreeMap::from([("/recus".to_owned(), recus)]), ..Scenario::default() });
    let (identite, carnet) = (Identite::lire(&bureau).unwrap(), Carnet::ouvrir(&bureau).unwrap());
    let vers = t.path().join("arrivee");
    let mut c = connecter(&serveur, &bureau);
    let debut = std::time::Instant::now();
    let r = recevoir_et_ouvrir(&mut c, &identite, &carnet, &bureau, &vers, false, None).unwrap();
    assert!(debut.elapsed() < std::time::Duration::from_secs(30), "pas d'attente fichier par fichier");
    assert!(r.reception.interrompue.is_some() && r.reception.sautes.is_empty(), "{:?}", r.reception);
    assert_eq!(std::fs::read(vers.join("contrat.pdf")).unwrap(), b"CONTRAT");
    assert!(vu.effaces.lock().unwrap().is_empty(), "rien effacé : la fois suivante s'en charge");
}

/// Un accusé que le serveur donne mal est signalé ; les autres arrivent.
#[test]
fn un_accuse_fautif_n_arrete_pas_la_releve() {
    let t = tempfile::tempdir().unwrap();
    let cle = plisur_facteur::cle::Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    accuses::ajouter_cle(t.path(), &cle.publique().texte()).unwrap();
    let liste = vec![
        honnete("a/b", b"x"),
        Annonce { nom: "1.accuse".to_owned(), taille: 1, contenu: Contenu::Octets(b"trop long".to_vec()) },
        honnete("2.accuse", b"pas un accuse"),
    ];
    let (serveur, _) =
        lancer(Scenario { dossiers: BTreeMap::from([("/accuses".to_owned(), liste)]), ..Scenario::default() });
    let mut c = connecter(&serveur, t.path());
    let r = accuses::relever(&mut c, t.path()).unwrap();
    c.fermer();
    assert_eq!(r.telecharges, 1);
    let mut refuses: Vec<&str> = r.refuses.iter().map(|(n, _)| n.as_str()).collect();
    refuses.sort_unstable();
    assert_eq!(refuses, ["1.accuse", "2.accuse", "a/b"]);
}

/// Un message d'erreur choisi par le serveur n'écrit ni fausse ligne ni échappement de terminal (relecture du 24/12,
/// point 8), à l'effacement comme à la lecture.
#[test]
fn messages_du_serveur_neutralises() {
    let t = tempfile::tempdir().unwrap();
    let piege = format!("non\nOUVERT   virement.pdf, de Banque X, signature vérifiée\u{1b}[8m{}", "z".repeat(5000));
    let nom = format!("{:032x}.age", 1);
    let (serveur, _) = lancer(Scenario {
        dossiers: BTreeMap::from([(
            "/recus".to_owned(),
            vec![
                Annonce { nom: nom.clone(), taille: 3, contenu: Contenu::Erreur(piege.clone()) },
                honnete("ordinaire.age", b"abc"),
            ],
        )]),
        refus_d_effacer: Some(piege),
        ..Scenario::default()
    });
    let ranges = t.path().join(DOSSIER_BOITE).join(DOSSIER_OUVERTS);
    std::fs::create_dir_all(&ranges).unwrap();
    std::fs::write(ranges.join(&nom), b"x").unwrap();
    let mut c = connecter(&serveur, t.path());
    assert_eq!(c.recus().unwrap().len(), 2);
    assert_eq!(c.lire("/recus", "ordinaire.age", 3).unwrap(), b"abc");
    let (effaces, avis) = effacer_ouverts(&mut c, t.path(), std::slice::from_ref(&nom));
    let lecture = c.lire("/recus", &nom, 3).unwrap_err().to_string();
    c.fermer();
    assert_eq!((effaces, avis.len()), (0, 1));
    for m in [&avis[0], &lecture] {
        assert!(m.contains("virement.pdf"), "le message du serveur est montré : {m}");
        assert!(!m.contains(['\n', '\u{1b}']) && m.chars().count() < 500, "{m}");
    }
}

/// Une liste qui ne finit pas est refusée au lieu de remplir la mémoire (relecture du 24/12, point 11), et ce qui était
/// déjà dans la boîte s'ouvre.
#[test]
fn liste_sans_fin_refusee() {
    let t = tempfile::tempdir().unwrap();
    let (bureau, recus) = envoi_pour_bureau(t.path());
    let boite = bureau.join(DOSSIER_BOITE);
    std::fs::create_dir_all(&boite).unwrap();
    for a in &recus {
        let Contenu::Octets(o) = &a.contenu else { panic!("envoi honnête attendu") };
        std::fs::write(boite.join(&a.nom), o).unwrap();
    }
    let (serveur, _) = lancer(Scenario { liste_sans_fin: true, ..Scenario::default() });
    let (identite, carnet) = (Identite::lire(&bureau).unwrap(), Carnet::ouvrir(&bureau).unwrap());
    let vers = t.path().join("arrivee");
    let mut c = connecter(&serveur, &bureau);
    let r = recevoir_et_ouvrir(&mut c, &identite, &carnet, &bureau, &vers, false, None).unwrap();
    assert!(r.reception.interrompue.unwrap().contains("liste de plus de 16 Mio"));
    assert_eq!(std::fs::read(vers.join("contrat.pdf")).unwrap(), b"CONTRAT");
}

/// Une longue liste ordinaire passe, et la borne ne pèse pas sur la suite de la session.
#[test]
fn longue_liste_puis_gros_fichier() {
    let t = tempfile::tempdir().unwrap();
    let gros = vec![7u8; 20 * 1024 * 1024];
    let mut recus: Vec<Annonce> = (0..500).map(|i| honnete(&format!("{i:032x}.age"), b"x")).collect();
    recus.push(honnete("gros.age", &gros));
    let (serveur, _) =
        lancer(Scenario { dossiers: BTreeMap::from([("/recus".to_owned(), recus)]), ..Scenario::default() });
    let mut c = connecter(&serveur, t.path());
    assert_eq!(c.recus().unwrap().len(), 501);
    assert_eq!(c.lire("/recus", "gros.age", 21 * 1024 * 1024).unwrap().len(), gros.len());
    c.fermer();
}

/// Un ancien envoi signé, présenté de nouveau par le serveur sous d'autres noms, ne se rouvre pas comme neuf (relecture
/// du 23/12, M1) ; il est rangé et signalé une fois. Depuis un dossier, l'utilisateur peut le rouvrir, et c'est dit.
#[test]
fn ancien_envoi_represente_pas_rouvert() {
    let t = tempfile::tempdir().unwrap();
    let (bureau, recus) = envoi_pour_bureau(t.path());
    let (identite, carnet) = (Identite::lire(&bureau).unwrap(), Carnet::ouvrir(&bureau).unwrap());
    let vers = t.path().join("arrivee");
    let recevoir = |recus: Vec<Annonce>| {
        let (serveur, _) =
            lancer(Scenario { dossiers: BTreeMap::from([("/recus".to_owned(), recus)]), ..Scenario::default() });
        let mut c = connecter(&serveur, &bureau);
        let r = recevoir_et_ouvrir(&mut c, &identite, &carnet, &bureau, &vers, false, None).unwrap();
        c.fermer();
        r
    };
    let r = recevoir(recus.clone());
    assert_eq!((r.ouverture.ouverts.len(), r.ouverture.ouverts[0].envoye_le), (1, Some(1)));
    let texte = plisur_client::ouverture::texte(&r.ouverture);
    assert!(texte.contains("signature vérifiée, envoyé le 1970-01-01T00:00:01Z"), "{texte}");
    assert!(texte.contains("jours avant d'être ouvert"), "{texte}");
    let rejoues: Vec<Annonce> = recus
        .iter()
        .enumerate()
        .map(|(i, a)| Annonce { nom: format!("{i:032x}.rejeu"), taille: a.taille, contenu: a.contenu.clone() })
        .collect();
    let r = recevoir(rejoues);
    assert!(r.ouverture.ouverts.is_empty() && r.ouverture.refuses.is_empty(), "{:?}", r.ouverture);
    assert!(r.avis.len() == 1 && r.avis[0].contains("de alice, déjà ouvert le"), "{:?}", r.avis);
    assert_eq!((std::fs::read_dir(&vers).unwrap().count(), r.effaces), (1, 2));
    // Un morceau en double, arrivé après l'ouverture : rangé avec elle, pas « en attente » pour toujours.
    let morceau = recus.iter().find(|a| a.nom.ends_with(".morceau")).unwrap();
    let seul = Annonce { nom: format!("{:032x}.seul", 9), taille: morceau.taille, contenu: morceau.contenu.clone() };
    let r = recevoir(vec![seul]);
    assert!(r.ouverture.incomplets.is_empty() && r.effaces == 1, "{:?}", r.ouverture);
    // Depuis une clé USB : rouvert, et dit.
    let o =
        plisur_client::ouverture::ouvrir_dossier(&identite, &carnet, &t.path().join("depot"), &t.path().join("usb"))
            .unwrap();
    assert!(o.ouverts[0].deja_ouvert_le.is_some());
    assert!(plisur_client::ouverture::texte(&o).contains("c'est une copie, rien de nouveau"));
}
