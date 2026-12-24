//! Accusés côté déposant : signés par le facteur, vérifiés avec sa clé publique, rapprochés des dépôts du poste.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use plisur_client::accuses::{
    DOSSIER, EXPORT_ACCUSES, EXPORT_RELEVE, FICHIER_DEPOTS, FICHIER_RANGES, Rangement, Remise, ajouter_cle, exporter,
    noter_depot, ranger, releve, verifier_export,
};
use plisur_facteur::accuse::Accuse;
use plisur_facteur::cle::Cle;

fn accuse(id: u8, sha: &str, classique: bool) -> Accuse {
    Accuse {
        id: format!("{id:032x}"),
        deposant: "dupont".into(),
        destinataire: "cabinet".into(),
        taille: 1234,
        sha256: sha.into(),
        sha256_manifeste: "b".repeat(64),
        remis_le: 1_798_000_000,
        maillon: u64::from(id),
        empreinte_maillon: "c".repeat(64),
        classique,
    }
}

#[test]
fn accuses_verifies_et_rapproches_des_envois() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    // Sans la clé du facteur, rien n'est vérifiable : le dire.
    assert!(releve(d).unwrap_err().to_string().contains("aucune clé du facteur"));
    let (_, deja) = ajouter_cle(d, &facteur.publique().texte()).unwrap();
    assert!(!deja);
    assert!(ajouter_cle(d, &facteur.publique().texte()).unwrap().1, "une clé n'est ajoutée qu'une fois");
    // L'envoi « e1 » : deux morceaux et son manifeste déposés ; deux accusés arrivés, dont un par la dérogation D9.
    for (nom, sha) in [("e1.000001.morceau", "1"), ("e1.000002.morceau", "2"), ("e1.manifeste", "3")] {
        noter_depot(d, nom, &sha.repeat(64)).unwrap();
    }
    let dossier = d.join(DOSSIER);
    std::fs::create_dir_all(&dossier).unwrap();
    let ecrire = |n: u8, sha: &str, classique: bool| {
        std::fs::write(dossier.join(format!("{n}.accuse")), accuse(n, sha, classique).signer(&facteur).unwrap())
            .unwrap();
    };
    ecrire(1, &"1".repeat(64), false);
    ecrire(2, &"2".repeat(64), true);
    ecrire(3, &"9".repeat(64), false); // un dépôt qui n'est pas de ce poste
    // Un accusé retouché, et un accusé signé par une autre clé.
    let faux = accuse(4, &"3".repeat(64), false).signer(&facteur).unwrap().replace("taille: 1234", "taille: 1");
    std::fs::write(dossier.join("4.accuse"), faux).unwrap();
    let autre = Cle::depuis_graines(&[11; 32], Some(&[12; 32])).unwrap();
    std::fs::write(dossier.join("5.accuse"), accuse(5, &"3".repeat(64), false).signer(&autre).unwrap()).unwrap();
    let r = releve(d).unwrap();
    let b = &r.envois["e1"];
    assert_eq!((b.deposes, b.remis, b.destinataire.as_str(), b.maillon, b.classique), (3, 2, "cabinet", 2, true));
    assert_eq!(r.autres, [format!("{:032x}", 3)]);
    let refuses: Vec<&str> = r.refuses.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(refuses, ["4.accuse", "5.accuse"]);
}

#[test]
fn ranger_retire_les_envois_remis_anciens_et_garde_le_reste() {
    const MAINTENANT: u64 = 1_830_000_000;
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    // Sans la clé du facteur, rien n'est rangé.
    assert!(ranger(d, 365, MAINTENANT).is_err());
    ajouter_cle(d, &facteur.publique().texte()).unwrap();
    // e1 : deux dépôts remis il y a 400 jours ; e2 : un dépôt remis il y a 10 jours ; e3 : un dépôt sur deux remis.
    for (nom, sha) in [
        ("e1.000001.morceau", "1"),
        ("e1.manifeste", "2"),
        ("e2.manifeste", "5"),
        ("e3.000001.morceau", "6"),
        ("e3.manifeste", "7"),
    ] {
        noter_depot(d, nom, &sha.repeat(64)).unwrap();
    }
    let dossier = d.join(DOSSIER);
    std::fs::create_dir_all(&dossier).unwrap();
    let ecrire = |n: u8, sha: &str, jours: u64, cle: &Cle| {
        let mut a = accuse(n, sha, false);
        a.remis_le = MAINTENANT - jours * 86_400;
        std::fs::write(dossier.join(format!("{n}.accuse")), a.signer(cle).unwrap()).unwrap();
    };
    ecrire(1, &"1".repeat(64), 400, &facteur);
    ecrire(2, &"2".repeat(64), 401, &facteur);
    ecrire(5, &"5".repeat(64), 10, &facteur);
    ecrire(6, &"6".repeat(64), 400, &facteur);
    ecrire(8, &"9".repeat(64), 400, &facteur); // un dépôt d'un autre poste
    let autre = Cle::depuis_graines(&[11; 32], Some(&[12; 32])).unwrap();
    ecrire(9, &"7".repeat(64), 400, &autre); // refusé : jamais rangé
    std::fs::create_dir_all(d.join("envois")).unwrap();
    std::fs::write(d.join("envois/e1.txt"), "état").unwrap();
    std::fs::write(d.join("envois/e2.txt"), "état").unwrap();
    let r = ranger(d, 365, MAINTENANT).unwrap();
    assert_eq!(r, Rangement { envois: vec!["e1".into()], autres: 1, accuses: 3, etats: 1 });
    assert!(!d.join("envois/e1.txt").exists(), "l'état de l'envoi rangé est retiré");
    assert!(d.join("envois/e2.txt").exists(), "celui d'un envoi pas rangé reste");
    let restent: Vec<String> = {
        let mut v: Vec<String> = std::fs::read_dir(&dossier)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(restent, ["5.accuse", "6.accuse", "9.accuse"]);
    let depots = std::fs::read_to_string(d.join(FICHIER_DEPOTS)).unwrap();
    assert!(!depots.contains("e1.") && depots.contains("e2.manifeste") && depots.contains("e3.manifeste"), "{depots}");
    let ranges = std::fs::read_to_string(d.join(FICHIER_RANGES)).unwrap();
    assert_eq!(ranges, "1.accuse\n2.accuse\n8.accuse\n");
    // Le relevé ne voit plus e1 ; e2 remis, e3 en attente, le refusé toujours signalé.
    let r = releve(d).unwrap();
    assert!(!r.envois.contains_key("e1"));
    assert_eq!((r.envois["e2"].remis, r.envois["e2"].deposes), (1, 1));
    assert_eq!((r.envois["e3"].remis, r.envois["e3"].deposes), (1, 2));
    assert!(r.autres.is_empty());
    assert_eq!(r.refuses.len(), 1);
    // Une seconde passe ne range rien de plus ; à 0 jour, l'envoi e2, remis, part aussi.
    assert_eq!(ranger(d, 365, MAINTENANT).unwrap(), Rangement::default());
    assert_eq!(ranger(d, 0, MAINTENANT).unwrap().envois, ["e2"]);
}

#[test]
fn export_des_accuses_verifiable_par_un_tiers_et_retouche_refusee() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("poste");
    std::fs::create_dir(&d).unwrap();
    let vers = t.path().join("export");
    std::fs::create_dir(&vers).unwrap();
    let noms = std::collections::BTreeMap::from([("e1".to_owned(), "=SOMME(A1);bilan \"2026\".pdf".to_owned())]);
    assert!(exporter(&d, &vers, &noms, 1_798_000_000).unwrap_err().to_string().contains("aucune clé du facteur"));
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    ajouter_cle(&d, &facteur.publique().texte()).unwrap();
    assert!(exporter(&d, &vers, &noms, 1_798_000_000).unwrap_err().to_string().contains("aucun accusé vérifié"));
    for (nom, sha) in [("e1.000001.morceau", "1"), ("e1.manifeste", "2")] {
        noter_depot(&d, nom, &sha.repeat(64)).unwrap();
    }
    let dossier = d.join(DOSSIER);
    std::fs::create_dir_all(&dossier).unwrap();
    for (n, sha, classique) in [(1, "1", false), (2, "2", true), (3, "9", false)] {
        let a = accuse(n, &sha.repeat(64), classique).signer(&facteur).unwrap();
        std::fs::write(dossier.join(format!("{n}.accuse")), a).unwrap();
    }
    let e = exporter(&d, &vers, &noms, 1_798_000_000).unwrap();
    assert_eq!((e.accuses, e.envois), (2, 1), "l'accusé d'un autre poste n'est pas exporté");
    assert_eq!(e.dossier, vers.join("accuses_plisur_20261223_0426"));
    let r = std::fs::read_to_string(e.dossier.join(EXPORT_RELEVE)).unwrap();
    let lignes: Vec<&str> = r.lines().collect();
    assert_eq!(lignes.len(), 3, "{r}");
    // Le nom de fichier, piégé, est entre guillemets et désarmé pour un tableur.
    assert!(lignes[1].starts_with("e1;\"'=SOMME(A1);bilan \"\"2026\"\".pdf\";e1.000001.morceau;"), "{}", lignes[1]);
    assert!(
        lignes[1].ends_with(";cabinet;2026-12-23T04:26:40Z;1;post-quantique;accuses/accuse_0001.txt"),
        "{}",
        lignes[1]
    );
    assert!(lignes[2].contains(";classique (D9);"), "{}", lignes[2]);
    let m = verifier_export(&e.dossier).unwrap();
    assert!(m.starts_with("Export vérifié : 2 accusé(s)") && m.contains("1 envoi(s)"), "{m}");
    // Un second export ne remplace pas le premier.
    let e2 = exporter(&d, &vers, &noms, 1_798_000_000).unwrap();
    assert_eq!(e2.dossier, vers.join("accuses_plisur_20261223_0426 (2)"));

    // Le nom du fichier n'est dans aucun accusé : le compte rendu et la notice disent qu'il n'est pas prouvé (relecture
    // du 24/12, point 10). Un accusé cité deux fois, sous deux noms, est refusé.
    let notice = std::fs::read_to_string(e.dossier.join("lisez_moi.txt")).unwrap();
    assert!(m.contains("les accusés ne les prouvent pas") && notice.contains("ne les prouvent pas"), "{m}{notice}");
    std::fs::write(e.dossier.join(EXPORT_RELEVE), format!("{r}{}\n", lignes[1].replace("bilan", "autre"))).unwrap();
    assert!(verifier_export(&e.dossier).unwrap_err().to_string().contains("déjà cité"));

    // Retouches : une heure changée dans le relevé, puis un accusé lui-même.
    std::fs::write(e.dossier.join(EXPORT_RELEVE), r.replace("04:26:40Z;1;", "05:26:40Z;1;")).unwrap();
    let f = verifier_export(&e.dossier).unwrap_err().to_string();
    assert!(f.contains("ligne 2") && f.contains("ne correspond pas"), "{f}");
    std::fs::write(e.dossier.join(EXPORT_RELEVE), &r).unwrap();
    let a1 = e.dossier.join(EXPORT_ACCUSES).join("accuse_0001.txt");
    let texte = std::fs::read_to_string(&a1).unwrap();
    std::fs::write(&a1, texte.replace("destinataire: cabinet", "destinataire: autre")).unwrap();
    assert!(verifier_export(&e.dossier).unwrap_err().to_string().contains("refusé"));
    // Une clé d'un autre facteur à la place de la vraie : rien n'est cru.
    std::fs::write(&a1, &texte).unwrap();
    let autre = Cle::depuis_graines(&[11; 32], Some(&[12; 32])).unwrap();
    std::fs::write(e.dossier.join("cles_accuses.txt"), format!("{}\n", autre.publique().texte())).unwrap();
    assert!(verifier_export(&e.dossier).is_err());
}

/// Un envoi coupé après quelques morceaux, tous remis : ses accusés ne prouvent pas la remise du fichier, et `ranger`
/// ne retire rien de ce qu'il faut pour le reprendre (relecture du 24/12, point 1).
#[test]
fn envoi_coupe_jamais_dit_remis_ni_range() {
    const MAINTENANT: u64 = 1_830_000_000;
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    ajouter_cle(d, &facteur.publique().texte()).unwrap();
    let id = format!("{:032x}", 7);
    let dossier = d.join(DOSSIER);
    std::fs::create_dir_all(&dossier).unwrap();
    let remettre = |n: u8, nom: &str| {
        let sha = format!("{n:064x}");
        noter_depot(d, &format!("{id}.{nom}"), &sha).unwrap();
        std::fs::write(dossier.join(format!("{n}.accuse")), accuse(n, &sha, false).signer(&facteur).unwrap()).unwrap();
    };
    // L'état tel que le client l'écrit : deux morceaux partis sur trois, pas de « termine ».
    let etat = format!(
        "plisur-envoi-etat v1\nenvoi: {id}\npour: Bob\npour_empreinte: {}\nsource: /tmp/contrat.pdf\nnom: \
         contrat.pdf\ntaille: 3\ntaille_morceau: 1\ncree_le: 1\nenvoye: 1 {}\nenvoye: 2 {}\n",
        "a".repeat(64),
        "b".repeat(64),
        "c".repeat(64)
    );
    std::fs::create_dir_all(d.join("envois")).unwrap();
    let fichier_etat = d.join("envois").join(format!("{id}.txt"));
    std::fs::write(&fichier_etat, &etat).unwrap();
    remettre(1, "000001.morceau");
    remettre(2, "000002.morceau");
    let r = releve(d).unwrap();
    assert_eq!((r.envois[&id].remis, r.envois[&id].deposes), (2, 2));
    assert_eq!(r.envois[&id].remise(), Remise::Coupe);
    assert_eq!(ranger(d, 0, MAINTENANT).unwrap(), Rangement::default(), "un envoi coupé ne se range pas");
    assert!(plisur_client::envoi::Envoi::reprendre(d, &id).is_ok(), "il se reprend toujours");
    // Le reste part, mais l'état dit encore « pas terminé » (coupure juste après le manifeste) : remis, pas rangé.
    remettre(3, "000003.morceau");
    assert_eq!(releve(d).unwrap().envois[&id].remise(), Remise::Coupe);
    remettre(4, "manifeste");
    assert_eq!(releve(d).unwrap().envois[&id].remise(), Remise::Complete);
    assert_eq!(ranger(d, 0, MAINTENANT).unwrap(), Rangement::default());
    // Terminé : il se range.
    std::fs::write(&fichier_etat, format!("{etat}termine: oui\n")).unwrap();
    assert_eq!(ranger(d, 0, MAINTENANT).unwrap().envois, [id]);
}

/// Des milliers de dépôts : le relevé, le rangement et l'export lisent toujours `depots.txt` (relecture du 24/12, point
/// 2 : au-delà de 64 Kio, soit 579 dépôts, tout s'arrêtait).
/// Une clé retirée du serveur ne signe plus rien de nouveau (relecture du 23/12, B7).
#[test]
fn ancienne_cle_du_facteur_bornee_a_son_dernier_maillon() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let vieille = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    let texte = vieille.publique().texte();
    std::fs::create_dir_all(d.join(DOSSIER)).unwrap();
    for n in [2u8, 5] {
        let sha = n.to_string().repeat(64);
        noter_depot(d, &format!("e{n}.manifeste"), &sha).unwrap();
        let a = accuse(n, &sha, false).signer(&vieille).unwrap();
        std::fs::write(d.join(DOSSIER).join(format!("{n}.accuse")), a).unwrap();
    }
    ajouter_cle(d, &texte).unwrap();
    assert_eq!(releve(d).unwrap().refuses, [], "clé en service");
    // L'export d'avant la rotation, puis le fichier de l'ancienne clé donné par l'administrateur : dernier maillon, 3.
    let (cle, deja) = ajouter_cle(d, &format!("{texte}\nretiree_apres_maillon: 3\nretiree_le: 1798000000\n")).unwrap();
    assert_eq!((cle.dernier_maillon, deja), (Some(3), false));
    let r = releve(d).unwrap();
    assert_eq!((r.envois["e2"].remise(), r.envois["e5"].remise()), (Remise::Complete, Remise::EnAttente));
    assert!(r.refuses.len() == 1 && r.refuses[0].1.contains("clé retirée après le maillon 3"), "{:?}", r.refuses);
    // La clé seule, redonnée, ne lève pas la limite ; une seule ligne au fichier.
    assert_eq!(ajouter_cle(d, &texte).unwrap(), (cle, true));
    assert_eq!(std::fs::read_to_string(d.join("cles_accuses.txt")).unwrap(), format!("{texte} 3\n"));
    assert!(ajouter_cle(d, &format!("{texte}\nautre: 1\n")).is_err() && ajouter_cle(d, "").is_err());
    // L'export porte la limite : un tiers la vérifie aussi.
    let e = exporter(d, t.path(), &std::collections::BTreeMap::new(), 1_830_000_000).unwrap();
    assert_eq!(e.accuses, 1);
    verifier_export(&e.dossier).unwrap();
    std::fs::write(e.dossier.join("cles_accuses.txt"), format!("{texte} 1\n")).unwrap();
    assert!(verifier_export(&e.dossier).unwrap_err().to_string().contains("clé retirée"));
}

/// Un accusé au nom d'un autre compte que celui choisi ne prouve pas la remise (relecture du 23/12, B5).
#[test]
fn accuse_d_un_autre_compte_ne_prouve_pas_la_remise() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    ajouter_cle(d, &facteur.publique().texte()).unwrap();
    std::fs::create_dir_all(d.join(DOSSIER)).unwrap();
    std::fs::create_dir_all(d.join("envois")).unwrap();
    for (n, envoi, compte) in [(1u8, "a1", "cabinet"), (2, "a2", "notaire")] {
        let sha = n.to_string().repeat(64);
        noter_depot(d, &format!("{envoi}.manifeste"), &sha).unwrap();
        std::fs::write(d.join(DOSSIER).join(format!("{n}.accuse")), accuse(n, &sha, false).signer(&facteur).unwrap())
            .unwrap();
        let etat = format!(
            "plisur-envoi-etat v1\nenvoi: {envoi}\npour: Bob\npour_empreinte: {}\nsource: /x\nnom: x\ntaille: 0\n\
             taille_morceau: 8\ncree_le: 1\ncompte: {compte}\ntermine: oui\n",
            "0".repeat(64)
        );
        std::fs::write(d.join("envois").join(format!("{envoi}.txt")), etat).unwrap();
    }
    let r = releve(d).unwrap();
    assert_eq!(r.envois["a1"].remise(), Remise::Complete);
    assert_eq!((r.envois["a2"].remise(), r.envois["a2"].destinataire.as_str()), (Remise::AutreCompte, "cabinet"));
    assert_eq!(ranger(d, 0, 1_830_000_000).unwrap().envois, ["a1"], "un envoi remis ailleurs n'est pas rangé");
}

#[test]
fn accuses_lus_apres_des_milliers_de_depots() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[9; 32], Some(&[10; 32])).unwrap();
    ajouter_cle(d, &facteur.publique().texte()).unwrap();
    let lignes: String = (0..5000u32).map(|i| format!("{i:032x}.manifeste {i:064x}\n")).collect();
    std::fs::write(d.join(FICHIER_DEPOTS), lignes).unwrap();
    std::fs::create_dir_all(d.join(DOSSIER)).unwrap();
    let a = accuse(1, &format!("{:064x}", 4999), false).signer(&facteur).unwrap();
    std::fs::write(d.join(DOSSIER).join("1.accuse"), a).unwrap();
    let r = releve(d).unwrap();
    assert_eq!(r.envois.len(), 5000);
    assert_eq!(r.envois[&format!("{:032x}", 4999)].remise(), Remise::Complete);
    assert_eq!(exporter(d, d, &std::collections::BTreeMap::new(), 1_798_000_000).unwrap().accuses, 1);
    assert_eq!(ranger(d, 0, 1_830_000_000).unwrap().envois, [format!("{:032x}", 4999)]);
    assert_eq!(std::fs::read_to_string(d.join(FICHIER_DEPOTS)).unwrap().lines().count(), 4999);
}

/// Un accusé déjà vérifié ne l'est pas de nouveau tant que ni lui ni les clés ne changent ; retouché, ou sans sa clé,
/// il est refusé (relecture du 24/12, point 12).
#[test]
fn releve_repete_rapide_et_toujours_juste() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let facteur = Cle::depuis_graines(&[21; 32], Some(&[22; 32])).unwrap();
    ajouter_cle(d, &facteur.publique().texte()).unwrap();
    std::fs::create_dir_all(d.join(DOSSIER)).unwrap();
    for n in 1..=200u8 {
        let a = accuse(n, &format!("{n:064x}"), false).signer(&facteur).unwrap();
        std::fs::write(d.join(DOSSIER).join(format!("{n:03}.accuse")), a).unwrap();
    }
    let mesurer = || {
        let debut = std::time::Instant::now();
        let r = releve(d).unwrap();
        (r.autres.len(), r.refuses.len(), debut.elapsed())
    };
    let premier = mesurer();
    let second = (0..5).map(|_| mesurer()).min_by_key(|m| m.2).unwrap();
    assert_eq!((premier.0, second.0), (200, 200));
    assert!(second.2 < premier.2 / 2, "première lecture {:?}, seconde {:?}", premier.2, second.2);
    let f = d.join(DOSSIER).join("001.accuse");
    let texte = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, texte.replace("destinataire: cabinet", "destinataire: autre")).unwrap();
    assert_eq!((mesurer().0, mesurer().1), (199, 1));
    let autre = Cle::depuis_graines(&[23; 32], Some(&[24; 32])).unwrap();
    std::fs::write(d.join("cles_accuses.txt"), format!("{}\n", autre.publique().texte())).unwrap();
    assert_eq!(mesurer().1, 200, "les accusés d'une clé qu'on ne connaît plus ne sont plus crus");
}
