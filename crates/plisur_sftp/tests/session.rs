//! Tests de la session SFTP avec un stockage en mémoire : parcours des clients réels, refus, et propriété
//! « aucune suite de requêtes ne fait paniquer la session ni ne perd un dépôt ».
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    missing_docs
)]

use plisur_protocole::drapeaux_ouverture::{AJOUT, CREATION, ECRITURE, EXCLUSIF, LECTURE, TRONCATURE};
use plisur_protocole::{Attributs, CodeStatut, Reponse, Requete};
use plisur_sftp::*;
use proptest::prelude::*;

mod commun;
use commun::*;

// --- Aides -----------------------------------------------------------------------------------------------------

fn session_avec(d: Droits) -> (Session<Memoire>, Memoire) {
    let m = Memoire::default();
    m.0.borrow_mut().recus.push(("a1b2.age".into(), (0u8..200).collect()));
    let mut s = Session::new(m.clone(), d);
    assert_eq!(
        s.traiter(Requete::Init { version: 3, extensions: vec![] }),
        Issue::Repondre(Reponse::Version {
            version: 3,
            extensions: vec![("fsync@openssh.com".to_owned(), "1".to_owned())]
        })
    );
    (s, m)
}

fn session() -> (Session<Memoire>, Memoire) {
    session_avec(droits())
}

fn reponse(s: &mut Session<Memoire>, r: Requete) -> Reponse {
    match s.traiter(r) {
        Issue::Repondre(r) => r,
        Issue::Fermer(m) => panic!("session fermée : {m}"),
    }
}

fn code(s: &mut Session<Memoire>, r: Requete) -> CodeStatut {
    match reponse(s, r) {
        Reponse::Status { code, .. } => code,
        autre => panic!("statut attendu, reçu {autre:?}"),
    }
}

fn poignee(s: &mut Session<Memoire>, r: Requete) -> Vec<u8> {
    match reponse(s, r) {
        Reponse::Handle { handle, .. } => handle,
        autre => panic!("poignée attendue, reçu {autre:?}"),
    }
}

fn noms(s: &mut Session<Memoire>, chemin: &str) -> Vec<String> {
    let h = poignee(s, Requete::Opendir { id: 1, chemin: chemin.into() });
    let mut tous = Vec::new();
    loop {
        match reponse(s, Requete::Readdir { id: 2, handle: h.clone() }) {
            Reponse::Name { entrees, .. } => {
                tous.extend(entrees.into_iter().map(|e| String::from_utf8(e.nom).unwrap()));
            }
            Reponse::Status { code: CodeStatut::Eof, .. } => break,
            autre => panic!("liste : {autre:?}"),
        }
    }
    assert_eq!(code(s, Requete::Close { id: 3, handle: h }), CodeStatut::Ok);
    tous
}

fn ouvrir(s: &mut Session<Memoire>, chemin: &str, drapeaux: u32) -> Reponse {
    reponse(s, Requete::Open { id: 10, chemin: chemin.into(), drapeaux, attrs: Attributs::default() })
}

fn deposer(s: &mut Session<Memoire>, chemin: &str, morceaux: &[&[u8]]) -> Vec<u8> {
    let h = match ouvrir(s, chemin, ECRITURE | CREATION | TRONCATURE) {
        Reponse::Handle { handle, .. } => handle,
        autre => panic!("ouverture de {chemin} : {autre:?}"),
    };
    let mut pos = 0u64;
    for m in morceaux {
        let c = code(s, Requete::Write { id: 11, handle: h.clone(), decalage: pos, donnees: m.to_vec() });
        assert_eq!(c, CodeStatut::Ok);
        pos += m.len() as u64;
    }
    h
}

fn fermer(s: &mut Session<Memoire>, h: Vec<u8>) -> CodeStatut {
    code(s, Requete::Close { id: 12, handle: h })
}

// --- Parcours des clients réels --------------------------------------------------------------------------------

#[test]
fn avant_init_la_session_se_ferme() {
    let mut s = Session::new(Memoire::default(), droits());
    assert!(matches!(s.traiter(Requete::Opendir { id: 1, chemin: b"/".to_vec() }), Issue::Fermer(_)));
}

#[test]
fn init_deux_fois_ferme() {
    let (mut s, _) = session();
    assert!(matches!(s.traiter(Requete::Init { version: 3, extensions: vec![] }), Issue::Fermer(_)));
}

#[test]
fn racine_et_realpath() {
    let (mut s, _) = session();
    match reponse(&mut s, Requete::Realpath { id: 1, chemin: b".".to_vec() }) {
        Reponse::Name { entrees, .. } => assert_eq!(entrees[0].nom, b"/"),
        autre => panic!("{autre:?}"),
    }
    match reponse(&mut s, Requete::Realpath { id: 1, chemin: b"envoyer//cabinet/./x".to_vec() }) {
        Reponse::Name { entrees, .. } => assert_eq!(entrees[0].nom, b"/envoyer/cabinet/x"),
        autre => panic!("{autre:?}"),
    }
    assert_eq!(noms(&mut s, "/"), ["envoyer", "plisur", "recus", "accuses"]);
    assert_eq!(noms(&mut s, "/envoyer"), ["cabinet"]);
    assert_eq!(noms(&mut s, "/recus"), ["a1b2.age"]);
}

#[test]
fn depot_a_la_winscp_nom_temporaire_puis_renommage() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/bilan.pdf.filepart", &[b"abc", b"def"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert!(m.0.borrow().remis.is_empty(), "rien n'est remis avant le renommage");
    let dates =
        Attributs { dates: Some((1_798_156_800, 1_798_156_800)), permissions: Some(0o644), ..Default::default() };
    let c =
        code(&mut s, Requete::Setstat { id: 5, chemin: b"/envoyer/cabinet/bilan.pdf.filepart".to_vec(), attrs: dates });
    assert_eq!(c, CodeStatut::Ok);
    let c = code(
        &mut s,
        Requete::Rename {
            id: 6,
            ancien: b"/envoyer/cabinet/bilan.pdf.filepart".to_vec(),
            nouveau: b"/envoyer/cabinet/bilan.pdf".to_vec(),
        },
    );
    assert_eq!(c, CodeStatut::Ok);
    {
        let j = m.0.borrow();
        assert_eq!(j.remis.len(), 1);
        let (zone, dest, donnees, manifeste) = &j.remis[0];
        assert_eq!((*zone, dest.as_str(), donnees.as_slice()), (Zone::Envoyer, "cabinet", b"abcdef".as_slice()));
        assert_eq!(
            manifeste,
            &Manifeste { nom: "bilan.pdf".into(), taille: 6, date_modification: Some(1_798_156_800) }
        );
    }
    // Le client vérifie le résultat : le fichier est visible dans la session, sous son nom final.
    assert_eq!(noms(&mut s, "/envoyer/cabinet"), ["bilan.pdf"]);
    match reponse(&mut s, Requete::Stat { id: 7, chemin: b"/envoyer/cabinet/bilan.pdf".to_vec() }) {
        Reponse::Attrs { attrs, .. } => assert_eq!(attrs.taille, Some(6)),
        autre => panic!("{autre:?}"),
    }
    let bilan = s.terminer();
    assert_eq!(bilan, Bilan { remis: 1, abandonnes: 0, en_echec: 0 });
}

#[test]
fn depot_a_la_openssh_remis_au_depot_suivant_et_en_fin_de_session() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "envoyer/cabinet/a.txt", &[b"A"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    let h = deposer(&mut s, "envoyer/cabinet/b.txt", &[b"B"]);
    assert_eq!(m.0.borrow().remis.len(), 1, "a.txt est remis à l'ouverture de b.txt");
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert_eq!(s.terminer(), Bilan { remis: 2, abandonnes: 0, en_echec: 0 });
    let j = m.0.borrow();
    let noms: Vec<_> = j.remis.iter().map(|r| r.3.nom.as_str()).collect();
    assert_eq!(noms, ["a.txt", "b.txt"]);
}

fn fsync(s: &mut Session<Memoire>, h: &[u8]) -> CodeStatut {
    let mut donnees = u32::try_from(h.len()).unwrap().to_be_bytes().to_vec();
    donnees.extend_from_slice(h);
    code(s, Requete::Extended { id: 13, nom: "fsync@openssh.com".into(), donnees })
}

#[test]
fn fsync_remet_le_depot_a_sa_fermeture() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/plisur/cabinet/m1.morceau", &[b"age-encryption.org/v1\n"]);
    assert_eq!(fsync(&mut s, &h), CodeStatut::Ok);
    assert!(m.0.borrow().remis.is_empty(), "rien n'est remis avant la fermeture");
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert_eq!(m.0.borrow().remis.len(), 1, "remis dès le CLOSE, sans attendre le dépôt suivant");
    // Remis : il ne se renomme plus, ne se retire plus, et la fin de session ne le remet pas deux fois.
    let c = code(
        &mut s,
        Requete::Rename { id: 14, ancien: "/plisur/cabinet/m1.morceau".into(), nouveau: "/plisur/cabinet/m2".into() },
    );
    assert_ne!(c, CodeStatut::Ok);
    assert_ne!(code(&mut s, Requete::Remove { id: 15, chemin: "/plisur/cabinet/m1.morceau".into() }), CodeStatut::Ok);
    assert_eq!(s.terminer(), Bilan { remis: 1, abandonnes: 0, en_echec: 0 });
}

#[test]
fn fsync_refuse_ce_qui_ne_se_met_pas_en_surete() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/plisur/cabinet/m.morceau", &[b"age-encryption.org/v1\n"]);
    let mal_forme = Requete::Extended { id: 16, nom: "fsync@openssh.com".into(), donnees: vec![0, 0, 0, 9, 1] };
    assert_eq!(code(&mut s, mal_forme), CodeStatut::BadMessage);
    assert_eq!(fsync(&mut s, &[9, 9, 9, 9]), CodeStatut::Failure, "poignée inconnue");
    let autre = Requete::Extended { id: 17, nom: "posix-rename@openssh.com".into(), donnees: vec![] };
    assert_eq!(code(&mut s, autre), CodeStatut::OpUnsupported);
    // Sans fsync, la remise attend toujours le dépôt suivant ou la fin de session.
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert!(m.0.borrow().remis.is_empty());
    assert_eq!(s.terminer(), Bilan { remis: 1, abandonnes: 0, en_echec: 0 });
}

#[test]
fn le_destinataire_efface_ce_qu_il_a_recu_mais_pas_les_accuses() {
    let (mut s, m) = session();
    // Pas pendant qu'il est ouvert en lecture.
    let h = match ouvrir(&mut s, "/recus/a1b2.age", LECTURE) {
        Reponse::Handle { handle, .. } => handle,
        autre => panic!("ouverture : {autre:?}"),
    };
    assert_eq!(code(&mut s, Requete::Remove { id: 20, chemin: "/recus/a1b2.age".into() }), CodeStatut::Failure);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert_eq!(code(&mut s, Requete::Remove { id: 21, chemin: "/recus/a1b2.age".into() }), CodeStatut::Ok);
    assert!(m.0.borrow().recus.is_empty());
    assert_ne!(code(&mut s, Requete::Remove { id: 22, chemin: "/recus/a1b2.age".into() }), CodeStatut::Ok);
    assert_ne!(code(&mut s, Requete::Remove { id: 23, chemin: "/accuses/accuse_1.txt".into() }), CodeStatut::Ok);
    // Un compte « déposant » n'a pas de /recus.
    let (mut d, m2) = session_avec(Droits { reception: false, ..droits() });
    assert_ne!(code(&mut d, Requete::Remove { id: 24, chemin: "/recus/a1b2.age".into() }), CodeStatut::Ok);
    assert_eq!(m2.0.borrow().recus.len(), 1);
}

#[test]
fn mode_plisur_utilise_sa_zone() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/plisur/cabinet/x.age", &[b"age-encryption.org/v1\n"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    s.terminer();
    assert_eq!(m.0.borrow().remis[0].0, Zone::Plisur);
}

#[test]
fn deconnexion_pendant_un_depot_n_en_laisse_rien() {
    let (mut s, m) = session();
    let _h = deposer(&mut s, "/envoyer/cabinet/gros.zip", &[b"debut"]);
    assert_eq!(s.terminer(), Bilan { remis: 0, abandonnes: 1, en_echec: 0 });
    let j = m.0.borrow();
    assert!(j.remis.is_empty());
    assert_eq!(j.abandons, 1);
}

#[test]
fn ecriture_hors_sequence_abandonne_le_depot() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/x", &[b"abc"]);
    let c = code(&mut s, Requete::Write { id: 1, handle: h.clone(), decalage: 10, donnees: b"zzz".to_vec() });
    assert_eq!(c, CodeStatut::Failure);
    let c = code(&mut s, Requete::Write { id: 1, handle: h.clone(), decalage: 3, donnees: b"def".to_vec() });
    assert_eq!(c, CodeStatut::Failure, "un dépôt en erreur n'accepte plus rien");
    assert_eq!(fermer(&mut s, h), CodeStatut::Failure);
    s.terminer();
    assert!(m.0.borrow().remis.is_empty());
}

#[test]
fn depot_trop_gros_abandonne() {
    let mut d = droits();
    d.taille_max_depot = 4;
    let (mut s, m) = session_avec(d);
    let h = deposer(&mut s, "/envoyer/cabinet/x", &[b"abcd"]);
    let c = code(&mut s, Requete::Write { id: 1, handle: h.clone(), decalage: 4, donnees: b"e".to_vec() });
    assert_eq!(c, CodeStatut::Failure);
    assert_eq!(fermer(&mut s, h), CodeStatut::Failure);
    s.terminer();
    assert!(m.0.borrow().remis.is_empty());
}

#[test]
fn le_client_peut_retirer_ce_qu_il_vient_de_deposer_mais_pas_ce_qui_est_remis() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/erreur.doc", &[b"x"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert_eq!(
        code(&mut s, Requete::Remove { id: 1, chemin: b"/envoyer/cabinet/erreur.doc".to_vec() }),
        CodeStatut::Ok
    );
    let h = deposer(&mut s, "/envoyer/cabinet/bon.doc.filepart", &[b"y"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    let r = Requete::Rename {
        id: 2,
        ancien: b"/envoyer/cabinet/bon.doc.filepart".to_vec(),
        nouveau: b"/envoyer/cabinet/bon.doc".to_vec(),
    };
    assert_eq!(code(&mut s, r), CodeStatut::Ok);
    let c = code(&mut s, Requete::Remove { id: 3, chemin: b"/envoyer/cabinet/bon.doc".to_vec() });
    assert_eq!(c, CodeStatut::PermissionDenied);
    match ouvrir(&mut s, "/envoyer/cabinet/bon.doc", ECRITURE | CREATION | TRONCATURE) {
        Reponse::Status { code, .. } => assert_eq!(code, CodeStatut::Failure),
        autre => panic!("un dépôt remis ne se remplace pas : {autre:?}"),
    }
    assert_eq!(s.terminer(), Bilan { remis: 1, abandonnes: 1, en_echec: 0 });
    assert_eq!(m.0.borrow().remis.len(), 1);
}

#[test]
fn nom_temporaire_jamais_remis_sans_renommage() {
    for nom in ["bilan.pdf.filepart", "bilan.pdf.partial"] {
        let (mut s, m) = session();
        let h = deposer(&mut s, &format!("/envoyer/cabinet/{nom}"), &[b"moitie"]);
        assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
        // Ni l'ouverture d'un autre fichier, ni la fin de session ne remettent un transfert interrompu.
        let h = deposer(&mut s, "/envoyer/cabinet/autre.txt", &[b"entier"]);
        assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
        assert_eq!(s.terminer(), Bilan { remis: 1, abandonnes: 1, en_echec: 0 }, "{nom}");
        assert_eq!(m.0.borrow().remis[0].3.nom, "autre.txt");
    }
}

#[test]
fn redeposer_le_meme_nom_remplace_le_depot_pas_encore_remis() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/v.txt", &[b"v1"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    let h = deposer(&mut s, "/envoyer/cabinet/v.txt", &[b"v2"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    assert_eq!(s.terminer(), Bilan { remis: 1, abandonnes: 1, en_echec: 0 });
    assert_eq!(m.0.borrow().remis[0].2, b"v2");
}

#[test]
fn echec_de_remise_signale_au_client() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/a", &[b"a"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    m.0.borrow_mut().echouer_remise = true;
    match ouvrir(&mut s, "/envoyer/cabinet/b", ECRITURE | CREATION | TRONCATURE) {
        Reponse::Status { code: CodeStatut::Failure, message, .. } => assert!(message.contains("« a »"), "{message}"),
        autre => panic!("{autre:?}"),
    }
    assert_eq!(s.terminer(), Bilan { remis: 0, abandonnes: 0, en_echec: 1 });
}

#[test]
fn relation_retiree_pendant_la_session_vaut_au_depot_suivant() {
    let (mut s, m) = session();
    let h = deposer(&mut s, "/envoyer/cabinet/a", &[b"a"]);
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
    m.0.borrow_mut().relations_retirees.push("cabinet".into());
    match ouvrir(&mut s, "/envoyer/cabinet/b", ECRITURE | CREATION | TRONCATURE) {
        Reponse::Status { code, .. } => assert_eq!(code, CodeStatut::PermissionDenied),
        autre => panic!("EXG-28 : dépôt accepté malgré la relation retirée : {autre:?}"),
    }
    assert_eq!(m.0.borrow().ouverts, 1);
    // Confiance zéro : le dépôt complet mais pas encore remis ne part pas non plus.
    assert_eq!(s.terminer(), Bilan { remis: 0, abandonnes: 1, en_echec: 0 });
    let j = m.0.borrow();
    assert!(j.remis.is_empty());
    assert_eq!(j.abandons, 1);
}

// --- Lecture ---------------------------------------------------------------------------------------------------

#[test]
fn lecture_des_recus_par_morceaux() {
    let (mut s, _) = session();
    let h = match ouvrir(&mut s, "/recus/a1b2.age", LECTURE) {
        Reponse::Handle { handle, .. } => handle,
        autre => panic!("{autre:?}"),
    };
    let mut lu = Vec::new();
    loop {
        match reponse(&mut s, Requete::Read { id: 1, handle: h.clone(), decalage: lu.len() as u64, longueur: 64 }) {
            Reponse::Data { donnees, .. } => lu.extend(donnees),
            Reponse::Status { code: CodeStatut::Eof, .. } => break,
            autre => panic!("{autre:?}"),
        }
    }
    assert_eq!(lu, (0u8..200).collect::<Vec<_>>());
    assert_eq!(fermer(&mut s, h), CodeStatut::Ok);
}

#[test]
fn lecture_seule_et_ecriture_seule() {
    let (mut s, _) = session();
    for d in [ECRITURE, LECTURE | ECRITURE, LECTURE | CREATION, LECTURE | TRONCATURE, LECTURE | AJOUT] {
        assert!(matches!(
            ouvrir(&mut s, "/recus/a1b2.age", d),
            Reponse::Status { code: CodeStatut::PermissionDenied, .. }
        ));
    }
    for d in [LECTURE, ECRITURE | AJOUT, LECTURE | ECRITURE | CREATION, CREATION] {
        assert!(matches!(
            ouvrir(&mut s, "/envoyer/cabinet/x", d),
            Reponse::Status { code: CodeStatut::PermissionDenied, .. }
        ));
    }
    let h = deposer(&mut s, "/envoyer/cabinet/x", &[b"x"]);
    let c = code(&mut s, Requete::Read { id: 1, handle: h.clone(), decalage: 0, longueur: 1 });
    assert_eq!(c, CodeStatut::Failure, "on ne relit pas un dépôt");
    assert!(matches!(
        ouvrir(&mut s, "/envoyer/cabinet/x", ECRITURE | CREATION | EXCLUSIF),
        Reponse::Status { code: CodeStatut::Failure, .. }
    ));
}

#[test]
fn compte_deposant_sans_recus() {
    let mut d = droits();
    d.reception = false;
    d.mode_plisur = false;
    let (mut s, _) = session_avec(d);
    assert_eq!(noms(&mut s, "/"), ["envoyer", "accuses"]);
    assert_eq!(code(&mut s, Requete::Opendir { id: 1, chemin: b"/recus".to_vec() }), CodeStatut::NoSuchFile);
    assert!(matches!(ouvrir(&mut s, "/recus/a1b2.age", LECTURE), Reponse::Status { code: CodeStatut::NoSuchFile, .. }));
    assert!(matches!(
        ouvrir(&mut s, "/plisur/cabinet/x", ECRITURE | CREATION),
        Reponse::Status { code: CodeStatut::NoSuchFile, .. }
    ));
    assert_eq!(noms(&mut s, "/accuses"), ["accuse_1.txt"]);
}

// --- Refus -----------------------------------------------------------------------------------------------------

#[test]
fn destinataire_non_autorise_invisible() {
    let (mut s, m) = session();
    assert!(matches!(
        ouvrir(&mut s, "/envoyer/inconnu/x", ECRITURE | CREATION),
        Reponse::Status { code: CodeStatut::NoSuchFile, .. }
    ));
    assert_eq!(code(&mut s, Requete::Stat { id: 1, chemin: b"/envoyer/inconnu".to_vec() }), CodeStatut::NoSuchFile);
    let r = Requete::Rename { id: 2, ancien: b"/envoyer/cabinet/x".to_vec(), nouveau: b"/envoyer/inconnu/x".to_vec() };
    assert_eq!(code(&mut s, r), CodeStatut::NoSuchFile);
    assert_eq!(m.0.borrow().ouverts, 0);
}

#[test]
fn chemins_hostiles() {
    let (mut s, m) = session();
    for c in [
        b"/envoyer/cabinet/../../etc/passwd".as_slice(),
        b"..",
        b"/envoyer/cabinet/a\\..\\b",
        b"/envoyer/cabinet/a\0b",
        b"/envoyer/cabinet/a\nb",
        &[0xff, 0xfe],
    ] {
        assert!(matches!(
            reponse(
                &mut s,
                Requete::Open { id: 1, chemin: c.to_vec(), drapeaux: ECRITURE | CREATION, attrs: Attributs::default() }
            ),
            Reponse::Status { code: CodeStatut::Failure, .. }
        ));
    }
    for c in [b"/etc/passwd".as_slice(), b"/envoyer/cabinet/a/b", b"/recus/x/y", b"/autre"] {
        assert!(matches!(
            reponse(
                &mut s,
                Requete::Open { id: 1, chemin: c.to_vec(), drapeaux: ECRITURE | CREATION, attrs: Attributs::default() }
            ),
            Reponse::Status { code: CodeStatut::NoSuchFile, .. }
        ));
    }
    let long = format!("/envoyer/cabinet/{}", "a".repeat(256));
    assert!(matches!(ouvrir(&mut s, &long, ECRITURE | CREATION), Reponse::Status { code: CodeStatut::Failure, .. }));
    assert_eq!(m.0.borrow().ouverts, 0);
}

#[test]
fn operations_interdites() {
    let (mut s, _) = session();
    let attrs = Attributs::default();
    assert_eq!(
        code(&mut s, Requete::Mkdir { id: 1, chemin: b"/envoyer/x".to_vec(), attrs: attrs.clone() }),
        CodeStatut::PermissionDenied
    );
    assert_eq!(code(&mut s, Requete::Rmdir { id: 1, chemin: b"/recus".to_vec() }), CodeStatut::PermissionDenied);
    assert_eq!(
        code(&mut s, Requete::Symlink { id: 1, premier: b"/recus".to_vec(), second: b"/x".to_vec() }),
        CodeStatut::OpUnsupported
    );
    assert_eq!(code(&mut s, Requete::Readlink { id: 1, chemin: b"/recus".to_vec() }), CodeStatut::OpUnsupported);
    assert_eq!(
        code(&mut s, Requete::Extended { id: 1, nom: "posix-rename@openssh.com".into(), donnees: vec![] }),
        CodeStatut::OpUnsupported
    );
    assert_eq!(
        // Les fichiers reçus s'effacent une fois ouverts (le_destinataire_efface_ce_qu_il_a_recu…) ; les accusés, non.
        code(&mut s, Requete::Remove { id: 1, chemin: b"/accuses/accuse_1.txt".to_vec() }),
        CodeStatut::PermissionDenied
    );
    assert_eq!(
        code(&mut s, Requete::Setstat { id: 1, chemin: b"/recus/a1b2.age".to_vec(), attrs: attrs.clone() }),
        CodeStatut::PermissionDenied
    );
    let r = Requete::Rename { id: 1, ancien: b"/recus/a1b2.age".to_vec(), nouveau: b"/envoyer/cabinet/x".to_vec() };
    assert_eq!(code(&mut s, r), CodeStatut::PermissionDenied);
    let h = deposer(&mut s, "/envoyer/cabinet/x", &[b"x"]);
    let taille = Attributs { taille: Some(0), ..Default::default() };
    assert_eq!(code(&mut s, Requete::Fsetstat { id: 1, handle: h, attrs: taille }), CodeStatut::PermissionDenied);
}

#[test]
fn poignees_forgees_ou_en_trop() {
    let (mut s, _) = session();
    for h in [vec![], vec![0, 0, 0, 99], vec![1, 2, 3], vec![0; 64]] {
        assert_eq!(code(&mut s, Requete::Close { id: 1, handle: h.clone() }), CodeStatut::Failure);
        assert_eq!(code(&mut s, Requete::Readdir { id: 1, handle: h.clone() }), CodeStatut::Failure);
        assert_eq!(
            code(&mut s, Requete::Write { id: 1, handle: h, decalage: 0, donnees: vec![1] }),
            CodeStatut::Failure
        );
    }
    for _ in 0..MAX_POIGNEES {
        poignee(&mut s, Requete::Opendir { id: 1, chemin: b"/".to_vec() });
    }
    assert_eq!(code(&mut s, Requete::Opendir { id: 1, chemin: b"/".to_vec() }), CodeStatut::Failure);
}

// --- Propriété -------------------------------------------------------------------------------------------------

fn chemin_plausible() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        Just(b"/".to_vec()),
        Just(b".".to_vec()),
        Just(b"/envoyer".to_vec()),
        Just(b"/envoyer/cabinet".to_vec()),
        Just(b"/envoyer/cabinet/a".to_vec()),
        Just(b"/envoyer/cabinet/a.filepart".to_vec()),
        Just(b"envoyer/cabinet/b".to_vec()),
        Just(b"/envoyer/autre/x".to_vec()),
        Just(b"/plisur/cabinet/z.age".to_vec()),
        Just(b"/recus".to_vec()),
        Just(b"/recus/a1b2.age".to_vec()),
        Just(b"/accuses/accuse_1.txt".to_vec()),
        Just(b"/../etc/passwd".to_vec()),
        proptest::collection::vec(any::<u8>(), 0..24),
    ]
}

fn poignee_plausible() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![(0u32..6).prop_map(|n| n.to_be_bytes().to_vec()), proptest::collection::vec(any::<u8>(), 0..6),]
}

fn drapeaux_plausibles() -> impl Strategy<Value = u32> {
    prop_oneof![
        Just(LECTURE),
        Just(ECRITURE | CREATION | TRONCATURE),
        Just(ECRITURE | CREATION | EXCLUSIF),
        Just(ECRITURE | AJOUT),
        any::<u32>(),
    ]
}

fn attrs_plausibles() -> impl Strategy<Value = Attributs> {
    (proptest::option::of(any::<u64>()), proptest::option::of((any::<u32>(), any::<u32>())))
        .prop_map(|(taille, dates)| Attributs { taille, dates, ..Default::default() })
}

fn requete_plausible() -> impl Strategy<Value = Requete> {
    prop_oneof![
        (chemin_plausible(), drapeaux_plausibles(), attrs_plausibles())
            .prop_map(|(chemin, drapeaux, attrs)| Requete::Open { id: 1, chemin, drapeaux, attrs }),
        (
            poignee_plausible(),
            prop_oneof![Just(0u64), Just(1u64), Just(2u64), any::<u64>()],
            proptest::collection::vec(any::<u8>(), 0..3)
        )
            .prop_map(|(handle, decalage, donnees)| Requete::Write { id: 2, handle, decalage, donnees }),
        (poignee_plausible(), any::<u64>(), any::<u32>()).prop_map(|(handle, decalage, longueur)| Requete::Read {
            id: 3,
            handle,
            decalage,
            longueur
        }),
        poignee_plausible().prop_map(|handle| Requete::Close { id: 4, handle }),
        poignee_plausible().prop_map(|handle| Requete::Readdir { id: 5, handle }),
        poignee_plausible().prop_map(|handle| Requete::Fstat { id: 6, handle }),
        chemin_plausible().prop_map(|chemin| Requete::Opendir { id: 7, chemin }),
        chemin_plausible().prop_map(|chemin| Requete::Stat { id: 8, chemin }),
        chemin_plausible().prop_map(|chemin| Requete::Realpath { id: 9, chemin }),
        chemin_plausible().prop_map(|chemin| Requete::Remove { id: 10, chemin }),
        (chemin_plausible(), attrs_plausibles()).prop_map(|(chemin, attrs)| Requete::Setstat { id: 11, chemin, attrs }),
        (poignee_plausible(), attrs_plausibles()).prop_map(|(handle, attrs)| Requete::Fsetstat {
            id: 12,
            handle,
            attrs
        }),
        (chemin_plausible(), chemin_plausible()).prop_map(|(ancien, nouveau)| Requete::Rename {
            id: 13,
            ancien,
            nouveau
        }),
        chemin_plausible().prop_map(|chemin| Requete::Mkdir { id: 14, chemin, attrs: Attributs::default() }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Aucune suite de requêtes ne fait paniquer la session ni ne la ferme (le protocole est respecté), et aucun
    /// dépôt ne se perd : chaque dépôt ouvert finit remis ou abandonné, jamais ailleurs que chez « cabinet ».
    #[test]
    fn aucune_suite_ne_panique_ni_ne_perd_un_depot(requetes in proptest::collection::vec(requete_plausible(), 0..60)) {
        let (mut s, m) = session();
        for r in requetes {
            prop_assert!(matches!(s.traiter(r), Issue::Repondre(_)));
        }
        let bilan = s.terminer();
        let j = m.0.borrow();
        prop_assert_eq!(j.ouverts, j.remis.len() + j.abandons);
        prop_assert_eq!(bilan.remis, j.remis.len());
        prop_assert!(j.remis.iter().all(|(_, dest, _, _)| dest == "cabinet"));
        prop_assert!(j.remis.iter().all(|(_, _, donnees, manifeste)| donnees.len() as u64 == manifeste.taille));
    }
}
