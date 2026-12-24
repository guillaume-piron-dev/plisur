//! Réception de ce que le serveur remet par SFTP : chaque dépôt arrive avec le manifeste que le serveur écrit
//! (`<id>.age` et `<id>.manifeste.age`). Dépôts mode A (sans le client, chiffrés par le serveur) ouverts d'après ce
//! manifeste ; dérogation D9 (« transport classique ») signalée, en mode A comme en mode B.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use std::path::{Path, PathBuf};

use plisur_client::carnet::Carnet;
use plisur_client::envoi::{DepotDossier, Envoi, chiffrer, hex};
use plisur_client::identite::Identite;
use plisur_client::ouverture::{Origine, identifiant_valide, lire_manifeste_serveur, ouvrir, ouvrir_dossier};
use sha2::{Digest as _, Sha256};

struct Personne {
    dossier: PathBuf,
    identite: Identite,
    carnet: Carnet,
}

fn personne(racine: &Path, nom: &str) -> Personne {
    let dossier = racine.join(nom);
    let identite = Identite::creer(&dossier, nom).unwrap();
    let carnet = Carnet::ouvrir(&dossier).unwrap();
    Personne { dossier, identite, carnet }
}

fn connaitre(a: &Personne, b: &Personne) {
    let carte = b.identite.carte().unwrap();
    a.carnet.ajouter(carte.clone()).unwrap();
    let moi = a.identite.carte().unwrap();
    let numero = a.carnet.numero(&carte.nom, &moi).unwrap();
    a.carnet.verifier(&carte.nom, &numero, &moi, 1).unwrap();
}

/// Le manifeste que `plisur_stockage` écrirait pour ce dépôt.
fn manifeste_serveur(mode: char, nom: &str, donnees: &[u8], classique: bool) -> String {
    let mut t = format!(
        "plisur-manifeste v1\nmode: {mode}\nnom: {nom}\ntaille: {}\nsha256: {}\ndeposant: dupont\ndestinataire: \
         bureau\ndepose_le: 1798000000\n",
        donnees.len(),
        hex(&Sha256::digest(donnees))
    );
    if classique {
        t.push_str("transport: classique\n");
    }
    t
}

/// Ce que le serveur remet pour un dépôt : le dépôt chiffré pour `pour`, et son manifeste.
/// Identifiant de dépôt comme le serveur le crée (32 chiffres hexadécimaux) : `a1` devient `000…0a1`.
fn id_depot(court: &str) -> String {
    format!("{court:0>32}")
}

fn remettre(boite: &Path, id: &str, pour: &Personne, depot: &[u8], manifeste: &str) {
    let id = id_depot(id);
    std::fs::create_dir_all(boite).unwrap();
    let r = pour.identite.carte().unwrap().destinataire().unwrap();
    std::fs::write(boite.join(format!("{id}.age")), depot).unwrap();
    std::fs::write(boite.join(format!("{id}.manifeste.age")), chiffrer(&r, manifeste.as_bytes()).unwrap()).unwrap();
}

#[test]
fn depot_mode_a_ouvert_d_apres_le_manifeste_du_serveur() {
    let t = tempfile::tempdir().unwrap();
    let bureau = personne(t.path(), "bureau");
    let r = bureau.identite.carte().unwrap().destinataire().unwrap();
    let boite = t.path().join("boite");
    let releve = b"Releve de compte, decembre\n\nSolde : 1 234,56\n".to_vec();
    remettre(
        &boite,
        "a1",
        &bureau,
        &chiffrer(&r, &releve).unwrap(),
        &manifeste_serveur('A', "releve.pdf", &releve, false),
    );
    // Contenu retouché par le serveur : différent de ce qu'il dit avoir reçu.
    remettre(
        &boite,
        "a2",
        &bureau,
        &chiffrer(&r, b"autre chose").unwrap(),
        &manifeste_serveur('A', "x.pdf", &releve, false),
    );
    // Nom dangereux sous Windows.
    remettre(
        &boite,
        "a3",
        &bureau,
        &chiffrer(&r, &releve).unwrap(),
        &manifeste_serveur('A', "CON.txt", &releve, false),
    );
    // Arrivé par la dérogation D9.
    remettre(&boite, "a4", &bureau, &chiffrer(&r, &releve).unwrap(), &manifeste_serveur('A', "d9.pdf", &releve, true));
    // Un contenu dont le manifeste n'est pas encore là : on attend.
    std::fs::write(boite.join(format!("{}.age", id_depot("a5"))), chiffrer(&r, &releve).unwrap()).unwrap();
    let vers = t.path().join("arrivee");
    let o = ouvrir(&bureau.identite, &bureau.carnet, &boite, &vers, None, Origine::Serveur).unwrap();
    let noms: Vec<String> = o.ouverts.iter().map(|x| x.chemin.file_name().unwrap().to_string_lossy().into()).collect();
    assert_eq!(noms, ["releve.pdf", "d9.pdf"]);
    assert!(o.ouverts.iter().all(|x| x.mode_a && x.de == "compte dupont"));
    assert_eq!(o.ouverts.iter().map(|x| x.classique).collect::<Vec<_>>(), [false, true]);
    assert_eq!(std::fs::read(vers.join("releve.pdf")).unwrap(), releve);
    assert_eq!(o.ouverts[0].fichiers.len(), 2, "le dépôt et son manifeste du serveur");
    let refuses: Vec<&str> = o.refuses.iter().map(|f| f.quoi.as_str()).collect();
    assert_eq!(refuses, [format!("dépôt {}", id_depot("a2")), format!("dépôt {}", id_depot("a3"))]);
    assert!(o.refuses[0].raison.contains("différent de ce que le serveur a reçu"));
    assert!(o.refuses[1].raison.contains("nom refusé"));
    assert_eq!(o.incomplets, [format!("dépôt {}", id_depot("a5"))]);
    assert!(!vers.join("x.pdf").exists() && !vers.join("CON.txt").exists());
    assert_eq!(std::fs::read_dir(&vers).unwrap().count(), 2, "rien d'autre écrit, pas de fichier temporaire");
}

/// Un nom que le serveur admet mais qui tromperait est écrit sous un autre, et c'est dit (relecture du 23/12, B1).
#[test]
fn nom_trompeur_change_a_l_arrivee_et_dit() {
    let t = tempfile::tempdir().unwrap();
    let bureau = personne(t.path(), "bureau");
    let r = bureau.identite.carte().unwrap().destinataire().unwrap();
    let (boite, vers) = (t.path().join("boite"), t.path().join("arrivee"));
    let contenu = b"[.ShellClassInfo]\nIconResource=\\\\pirate\\x\n".to_vec();
    for (id, nom) in [("a1", "desktop.ini"), ("a2", "facture.pdf        .exe"), ("a3", "bilan.pdf")] {
        remettre(&boite, id, &bureau, &chiffrer(&r, &contenu).unwrap(), &manifeste_serveur('A', nom, &contenu, false));
    }
    let o = ouvrir(&bureau.identite, &bureau.carnet, &boite, &vers, None, Origine::Serveur).unwrap();
    let mut noms: Vec<_> =
        std::fs::read_dir(&vers).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    noms.sort();
    assert_eq!(noms, ["bilan.pdf", "desktop.ini.a_verifier", "facture.pdf_.exe"], "{o:?}");
    assert_eq!(o.avis.len(), 2);
    assert!(o.avis[0].contains(&id_depot("a1")) && !o.avis[0].contains("desktop"), "{}", o.avis[0]);
}

#[test]
fn envoi_mode_b_arrive_par_d9_signale() {
    let t = tempfile::tempdir().unwrap();
    let alice = personne(t.path(), "alice");
    let bureau = personne(t.path(), "bureau");
    connaitre(&alice, &bureau);
    connaitre(&bureau, &alice);
    let source = t.path().join("plan.dwg");
    std::fs::write(&source, vec![7u8; 1000]).unwrap();
    let depot = t.path().join("depot");
    let mut envoi = Envoi::nouveau(&alice.dossier, &alice.carnet, "bureau", &source, 1).unwrap();
    envoi.poursuivre(&alice.identite, &alice.carnet, &mut DepotDossier::new(&depot).unwrap()).unwrap();
    // Le serveur renomme chaque dépôt et lui ajoute son manifeste ; l'un des deux est passé par la dérogation D9.
    let boite = t.path().join("boite");
    let mut deposes: Vec<PathBuf> = std::fs::read_dir(&depot).unwrap().map(|e| e.unwrap().path()).collect();
    deposes.sort();
    for (i, f) in deposes.iter().enumerate() {
        let donnees = std::fs::read(f).unwrap();
        let nom = f.file_name().unwrap().to_string_lossy().into_owned();
        remettre(&boite, &format!("b{i}"), &bureau, &donnees, &manifeste_serveur('B', &nom, &donnees, i == 0));
    }
    let o = ouvrir_dossier(&bureau.identite, &bureau.carnet, &boite, &t.path().join("arrivee")).unwrap();
    assert!(o.refuses.is_empty(), "{:?}", o.refuses);
    assert_eq!(o.ouverts.len(), 1);
    let ouvert = &o.ouverts[0];
    assert!(ouvert.classique && !ouvert.mode_a);
    assert_eq!(ouvert.de, "alice");
    assert_eq!(ouvert.fichiers.len(), 4, "manifeste et morceau, et leurs deux manifestes du serveur");
    assert_eq!(o.manifestes_serveur, 2);
}

/// Constat C17 : une reprise renvoie un morceau et le manifeste, le facteur remet tout en double ; l'envoi
/// s'ouvre une fois, et chaque copie part avec lui (rangée, puis effacée sur le serveur) : l'entrée se vide.
#[test]
fn copies_en_double_parties_avec_leur_envoi() {
    let t = tempfile::tempdir().unwrap();
    let alice = personne(t.path(), "alice");
    let bureau = personne(t.path(), "bureau");
    connaitre(&alice, &bureau);
    connaitre(&bureau, &alice);
    let source = t.path().join("plan.dwg");
    std::fs::write(&source, vec![7u8; 1000]).unwrap();
    let depot = t.path().join("depot");
    let mut envoi = Envoi::nouveau(&alice.dossier, &alice.carnet, "bureau", &source, 1).unwrap();
    envoi.poursuivre(&alice.identite, &alice.carnet, &mut DepotDossier::new(&depot).unwrap()).unwrap();
    let boite = t.path().join("boite");
    let mut deposes: Vec<PathBuf> = std::fs::read_dir(&depot).unwrap().map(|e| e.unwrap().path()).collect();
    deposes.sort();
    let mut n = 0;
    for f in &deposes {
        let donnees = std::fs::read(f).unwrap();
        let nom = f.file_name().unwrap().to_string_lossy().into_owned();
        for _ in 0..2 {
            remettre(&boite, &format!("b{n}"), &bureau, &donnees, &manifeste_serveur('B', &nom, &donnees, false));
            n += 1;
        }
    }
    let o = ouvrir_dossier(&bureau.identite, &bureau.carnet, &boite, &t.path().join("arrivee")).unwrap();
    assert!(o.refuses.is_empty() && o.incomplets.is_empty(), "{:?} {:?}", o.refuses, o.incomplets);
    assert_eq!(o.ouverts.len(), 1, "une seule ouverture");
    let mut fichiers = o.ouverts[0].fichiers.clone();
    fichiers.sort();
    fichiers.dedup();
    let mut dans_la_boite: Vec<PathBuf> =
        std::fs::read_dir(&boite).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).collect();
    dans_la_boite.sort();
    assert_eq!(fichiers, dans_la_boite, "chaque fichier reçu part avec l'envoi, copies comprises");
    assert_eq!(std::fs::read_dir(t.path().join("arrivee")).unwrap().count(), 1, "un seul fichier ouvert");
}

#[test]
fn manifeste_du_serveur_lu_strictement() {
    let ok = manifeste_serveur('A', "a.txt", b"x", true);
    let m = lire_manifeste_serveur(&ok).unwrap();
    assert_eq!((m.mode, m.nom.as_str(), m.taille, m.deposant.as_str(), m.classique), ('A', "a.txt", 1, "dupont", true));
    let avec_date = ok.replace("transport: classique\n", "modifie_le: 1700000000\ntransport: classique\n");
    assert!(lire_manifeste_serveur(&avec_date).is_ok());
    for faux in [
        ok.replace("mode: A", "mode: C"),
        ok.replace("taille: 1", "taille: -1"),
        ok.replace("transport: classique\n", "transport: classique\ntransport: classique\n"),
        ok.replace("transport: classique\n", "transport: classique\nmodifie_le: 1\n"),
        ok.replace("transport: classique\n", "autre: chose\n"),
        ok.trim_end().to_owned(),
        ok.replace("deposant: dupont\n", ""),
    ] {
        assert!(lire_manifeste_serveur(&faux).is_err(), "{faux}");
    }
}

#[test]
fn kit_rouvre_sur_un_poste_neuf() {
    use plisur_client::kit::{FICHIER, Kit};
    use plisur_client::ouverture::ouvrir_dossier_avec_kit;
    let t = tempfile::tempdir().unwrap();
    let alice = personne(t.path(), "alice");
    let bob = personne(t.path(), "bob");
    connaitre(&alice, &bob);
    let source = t.path().join("contrat.pdf");
    std::fs::write(&source, vec![3u8; 20_000]).unwrap();
    let boite = t.path().join("boite");
    let mut envoi = Envoi::nouveau(&alice.dossier, &alice.carnet, "bob", &source, 1).unwrap();
    envoi.poursuivre(&alice.identite, &alice.carnet, &mut DepotDossier::new(&boite).unwrap()).unwrap();
    // Le poste de Bob est perdu ; il garde son kit imprimé et repart d'une identité neuve.
    let kit = Kit::lire(&bob.dossier.join(FICHIER)).unwrap();
    let neuf = personne(&t.path().join("poste_neuf"), "bob");
    connaitre(&neuf, &alice);
    let sans = ouvrir_dossier(&neuf.identite, &neuf.carnet, &boite, &t.path().join("sans_kit")).unwrap();
    assert!(sans.ouverts.is_empty() && !sans.refuses.is_empty(), "l'identité neuve seule ne lit rien");
    let avec =
        ouvrir_dossier_avec_kit(&neuf.identite, &neuf.carnet, &boite, &t.path().join("avec_kit"), Some(&kit)).unwrap();
    assert!(avec.refuses.is_empty(), "{:?}", avec.refuses);
    assert_eq!(avec.ouverts.len(), 1);
    assert_eq!(std::fs::read(t.path().join("avec_kit").join("contrat.pdf")).unwrap(), vec![3u8; 20_000]);
    // Le kit de quelqu'un d'autre n'ouvre rien.
    let autre = Kit::lire(&alice.dossier.join(FICHIER)).unwrap();
    let faux =
        ouvrir_dossier_avec_kit(&neuf.identite, &neuf.carnet, &boite, &t.path().join("faux"), Some(&autre)).unwrap();
    assert!(faux.ouverts.is_empty());
}

/// Un identifiant d'envoi ou de dépôt choisi par un expéditeur ou un serveur malveillant ne devient jamais un chemin
/// (relecture par IA du 23/12, H1) : seuls 32 chiffres hexadécimaux minuscules passent.
#[test]
fn identifiants_hostiles_refuses() {
    assert!(identifiant_valide("0123456789abcdef0123456789abcdef"));
    for mauvais in [
        "",
        "..",
        "/home/bob/Documents/these.docx",
        "C:\\Users\\bob\\these.docx",
        "\\\\serveur\\partage",
        "0123456789ABCDEF0123456789ABCDEF",
        "0123456789abcdef0123456789abcde",
        "0123456789abcdef0123456789abcdef0",
        "../../456789abcdef0123456789abcdef",
    ] {
        assert!(!identifiant_valide(mauvais), "{mauvais:?}");
    }
}

/// Un dépôt mode A dont l'identifiant (le nom de fichier) n'est pas celui du serveur n'est pas ouvert, et rien n'est
/// écrit hors du dossier d'arrivée.
#[test]
fn depot_au_nom_hostile_ignore() {
    let t = tempfile::tempdir().unwrap();
    let bureau = personne(t.path(), "bureau");
    let r = bureau.identite.carte().unwrap().destinataire().unwrap();
    let boite = t.path().join("boite");
    std::fs::create_dir_all(&boite).unwrap();
    let releve = b"releve".to_vec();
    for id in ["..", "x"] {
        std::fs::write(boite.join(format!("{id}.age")), chiffrer(&r, &releve).unwrap()).unwrap();
        let m = manifeste_serveur('A', "releve.pdf", &releve, false);
        std::fs::write(boite.join(format!("{id}.manifeste.age")), chiffrer(&r, m.as_bytes()).unwrap()).unwrap();
    }
    let vers = t.path().join("arrivee");
    let o = ouvrir_dossier(&bureau.identite, &bureau.carnet, &boite, &vers).unwrap();
    assert!(o.ouverts.is_empty(), "{:?}", o.ouverts);
    assert!(!vers.join("releve.pdf").exists());
    assert!(!bureau.dossier.join("ouvertures").exists() && !t.path().join("ouvertures").exists());
}

/// Une ouverture coupée juste avant de poser le fichier, puis un autre fichier arrivé sous le même nom : l'envoi
/// s'ouvre à côté ; jamais l'autre fichier n'est montré comme venant de l'expéditeur (relecture du 24/12, point 4). En
/// mode B comme en mode A.
#[test]
fn marque_perimee_ne_fait_ni_perdre_ni_confondre_un_fichier() {
    let t = tempfile::tempdir().unwrap();
    let (alice, bureau) = (personne(t.path(), "alice"), personne(t.path(), "bureau"));
    connaitre(&alice, &bureau);
    connaitre(&bureau, &alice);
    let (boite, vers) = (t.path().join("boite"), t.path().join("arrivee"));
    let source = t.path().join("facture.pdf");
    std::fs::write(&source, b"FACTURE D'ALICE").unwrap();
    let mut envoi = Envoi::nouveau(&alice.dossier, &alice.carnet, "bureau", &source, 1).unwrap();
    envoi.poursuivre(&alice.identite, &alice.carnet, &mut DepotDossier::new(&boite).unwrap()).unwrap();
    let r = bureau.identite.carte().unwrap().destinataire().unwrap();
    let releve = b"RELEVE DE DUPONT".to_vec();
    let m = manifeste_serveur('A', "releve.pdf", &releve, false);
    remettre(&boite, "a1", &bureau, &chiffrer(&r, &releve).unwrap(), &m);

    let marques = bureau.dossier.join("ouvertures");
    std::fs::create_dir_all(&marques).unwrap();
    std::fs::create_dir_all(&vers).unwrap();
    let couper = |id: &str, nom: &str, temporaire: Option<&[u8]>| {
        let (f, t) = (vers.join(nom), vers.join(format!(".{id}.ouverture")));
        std::fs::write(marques.join(id), format!("{}\n{}\n", f.display(), t.display())).unwrap();
        if let Some(clair) = temporaire {
            std::fs::write(t, clair).unwrap();
        }
    };
    // Le temporaire encore là (mode B), ou disparu (mode A) ; dans les deux cas, le nom a été pris par un autre
    // fichier.
    couper(envoi.id(), "facture.pdf", Some(b"FACTURE D'ALICE"));
    couper(&id_depot("a1"), "releve.pdf", None);
    std::fs::write(vers.join("facture.pdf"), b"AUTRE FACTURE").unwrap();
    std::fs::write(vers.join("releve.pdf"), b"AUTRE RELEVE").unwrap();
    let o = ouvrir_dossier(&bureau.identite, &bureau.carnet, &boite, &vers).unwrap();
    assert!(o.refuses.is_empty() && o.ouverts.len() == 2, "{o:?}");
    assert_eq!(o.ouverts[0].chemin, vers.join("facture (2).pdf"));
    assert_eq!(std::fs::read(&o.ouverts[0].chemin).unwrap(), b"FACTURE D'ALICE");
    assert_eq!(o.ouverts[1].chemin, vers.join("releve (2).pdf"));
    assert_eq!(std::fs::read(&o.ouverts[1].chemin).unwrap(), releve);
    assert_eq!(std::fs::read(vers.join("facture.pdf")).unwrap(), b"AUTRE FACTURE", "rien d'écrasé");
    assert_eq!(std::fs::read_dir(&vers).unwrap().count(), 4, "aucun temporaire laissé");
    // Coupée après, avant le rangement : les fichiers posés sont reconnus, pas de troisième copie.
    let o2 = ouvrir_dossier(&bureau.identite, &bureau.carnet, &boite, &vers).unwrap();
    assert_eq!(
        o2.ouverts.iter().map(|x| &x.chemin).collect::<Vec<_>>(),
        [&vers.join("facture (2).pdf"), &vers.join("releve (2).pdf")]
    );
    assert_eq!(std::fs::read_dir(&vers).unwrap().count(), 4);
}

/// Un dépôt sans signature trouvé dans un dossier partagé ou sur une clé USB n'est attribué à personne : n'importe qui
/// a pu le fabriquer avec la carte publique du destinataire (relecture du 23/12, M4). Rien n'est écrit dans ce dossier,
/// et une marque qu'on y aurait posée ne compte pas.
#[test]
fn depot_sans_signature_d_un_dossier_d_origine_inconnue() {
    let t = tempfile::tempdir().unwrap();
    let bureau = personne(t.path(), "bureau");
    let r = bureau.identite.carte().unwrap().destinataire().unwrap();
    let (cle_usb, vers) = (t.path().join("cle_usb"), t.path().join("arrivee"));
    let faux = b"RIB DE L'ESCROC".to_vec();
    let m = manifeste_serveur('A', "rib.pdf", &faux, false);
    remettre(&cle_usb, "a1", &bureau, &chiffrer(&r, &faux).unwrap(), &m);
    std::fs::create_dir_all(cle_usb.join(".en_cours")).unwrap();
    std::fs::write(cle_usb.join(".en_cours").join(id_depot("a1")), "/etc/passwd\n/tmp/x\n").unwrap();
    let avant = std::fs::read_dir(&cle_usb).unwrap().count();
    let o = ouvrir_dossier(&bureau.identite, &bureau.carnet, &cle_usb, &vers).unwrap();
    assert_eq!(o.ouverts[0].de, "origine inconnue (cite le compte dupont)");
    let texte = plisur_client::ouverture::texte(&o);
    assert!(texte.contains("ORIGINE INCONNUE") && !texte.contains("déposé par le compte"), "{texte}");
    assert_eq!(std::fs::read_dir(&cle_usb).unwrap().count(), avant, "rien d'écrit dans le dossier d'origine");
}
