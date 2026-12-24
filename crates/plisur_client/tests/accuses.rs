//! Accusés côté déposant : signés par le facteur, vérifiés avec sa clé publique, rapprochés des dépôts du poste.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use plisur_client::accuses::{
    DOSSIER, EXPORT_ACCUSES, EXPORT_RELEVE, FICHIER_DEPOTS, FICHIER_RANGES, Rangement, ajouter_cle, exporter,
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
