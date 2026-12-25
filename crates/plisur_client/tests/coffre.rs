//! Le coffre sans serveur : ranger, lister, ouvrir, retirer, reprendre avec le kit après la perte du poste.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, missing_docs)]

use std::path::{Path, PathBuf};

use plisur_client::carnet::Carnet;
use plisur_client::coffre::{Cible, Coffre, ELEMENTS, RANGEMENT};
use plisur_client::envoi::{DepotDossier, Envoi};
use plisur_client::identite::Identite;
use plisur_client::kit::Kit;

struct Poste {
    t: tempfile::TempDir,
    client: PathBuf,
    identite: Identite,
    coffre: Coffre,
}

fn poste() -> Poste {
    let t = tempfile::tempdir().unwrap();
    let client = t.path().join("client");
    let identite = Identite::creer(&client, "Zoé").unwrap();
    let coffre = Coffre::du_poste(&client, &t.path().join("coffre"));
    Poste { t, client, identite, coffre }
}

fn fichier(d: &Path, nom: &str, contenu: &[u8]) -> PathBuf {
    let f = d.join(nom);
    std::fs::write(&f, contenu).unwrap();
    f
}

fn morceaux(c: &Coffre) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for d in std::fs::read_dir(c.racine().join(ELEMENTS)).unwrap().flatten() {
        v.extend(std::fs::read_dir(d.path()).unwrap().flatten().map(|e| e.path()));
    }
    v.sort();
    v
}

#[test]
fn ranger_lister_ouvrir_retirer() {
    let p = poste();
    assert_eq!(p.coffre.lister(&p.identite).unwrap().elements.len(), 0, "un coffre neuf est vide, sans erreur");
    // Vide, accents, plusieurs morceaux de 8 Mio.
    let gros: Vec<u8> = (0..20_000_000u32).map(|i| i.to_le_bytes()[0] ^ i.to_le_bytes()[1]).collect();
    let cas = [("vide.txt", Vec::new()), ("été à Noël.txt", b"secret".to_vec()), ("gros.bin", gros)];
    let mut vus = Vec::new();
    for (i, (nom, contenu)) in cas.iter().enumerate() {
        let f = fichier(p.t.path(), nom, contenu);
        let e = p
            .coffre
            .ranger(&p.identite, &f, 100 + u64::try_from(i).unwrap(), &mut |fait, total| vus.push((fait, total)))
            .unwrap();
        assert_eq!((e.nom.as_str(), e.taille), (*nom, u64::try_from(contenu.len()).unwrap()));
        assert_eq!(&std::fs::read(&f).unwrap(), contenu, "l'original ne bouge pas");
    }
    assert_eq!(vus.last(), Some(&(20_000_000, 20_000_000)), "l'avancement va au bout");
    let c = p.coffre.lister(&p.identite).unwrap();
    assert_eq!(
        c.elements.iter().map(|e| e.nom.as_str()).collect::<Vec<_>>(),
        ["gros.bin", "été à Noël.txt", "vide.txt"]
    );
    assert_eq!(c.illisibles, 0);
    // Rien de lisible sur le disque, ni nom ni contenu.
    for f in morceaux(&p.coffre) {
        assert!(!f.to_string_lossy().contains("Noël"));
        let o = std::fs::read(&f).unwrap();
        assert!(o.starts_with(b"age-encryption.org/") && !o.windows(6).any(|w| w == b"secret"));
    }
    // Ouvert à l'identique ; la même copie resservie tant qu'elle n'a pas changé.
    for (e, (_, contenu)) in c.elements.iter().zip(cas.iter().rev()) {
        let o = p.coffre.ouvrir(&p.identite, &p.client, &e.id).unwrap();
        assert_eq!(&std::fs::read(&o).unwrap(), contenu);
        assert_eq!(o.file_name().unwrap().to_str().unwrap(), e.nom);
        assert_eq!(p.coffre.ouvrir(&p.identite, &p.client, &e.id).unwrap(), o);
    }
    assert_eq!(Coffre::copies_en_clair(&p.client), 3);
    // Ni l'historique des envois ni le carnet ne s'en mêlent.
    assert!(Envoi::resumes(&p.client).0.is_empty());
    assert!(Carnet::ouvrir(&p.client).unwrap().lister().unwrap().is_empty());
    let id = c.elements[1].id.clone();
    p.coffre.retirer(&id).unwrap();
    assert!(p.coffre.retirer(&id).is_err() && p.coffre.ouvrir(&p.identite, &p.client, &id).is_err());
    assert_eq!(p.coffre.lister(&p.identite).unwrap().elements.len(), 2);
    assert!(p.t.path().join("été à Noël.txt").exists(), "retirer du coffre ne touche pas l'original");
}

#[test]
fn une_copie_modifiee_n_est_jamais_effacee() {
    let p = poste();
    for n in ["a.txt", "b.txt", "c.txt"] {
        p.coffre.ranger(&p.identite, &fichier(p.t.path(), n, n.as_bytes()), 1, &mut |_, _| {}).unwrap();
    }
    let c = p.coffre.lister(&p.identite).unwrap().elements;
    let o: Vec<PathBuf> = c.iter().map(|e| p.coffre.ouvrir(&p.identite, &p.client, &e.id).unwrap()).collect();
    std::fs::write(&o[1], "travail de la matinée").unwrap();
    p.coffre.retirer(&c[2].id).unwrap();
    let (effacees, restent) = p.coffre.effacer_copies(&p.identite, &p.client).unwrap();
    assert_eq!(effacees, 1);
    assert_eq!(restent.len(), 2, "la modifiée, et celle dont l'élément n'est plus au coffre");
    assert!(!o[0].exists() && o[1].exists() && o[2].exists());
    // Rouvrir l'élément modifié donne la version du coffre, à côté.
    let neuve = p.coffre.ouvrir(&p.identite, &p.client, &c[1].id).unwrap();
    assert_eq!(std::fs::read(&neuve).unwrap(), c[1].nom.as_bytes());
    assert_eq!(std::fs::read(&o[1]).unwrap(), "travail de la matinée".as_bytes());
}

#[test]
fn refuse_dossier_absent_et_nom_dangereux() {
    let p = poste();
    let refus = |f: &Path| p.coffre.ranger(&p.identite, f, 1, &mut |_, _| {}).unwrap_err().to_string();
    assert!(refus(p.t.path()).contains("est un dossier"));
    refus(&p.t.path().join("absent.txt"));
    for id in ["", "..", ".", "../client", "a/b", "a\\b", ".cache"] {
        assert!(p.coffre.retirer(id).is_err() && p.coffre.ouvrir(&p.identite, &p.client, id).is_err(), "{id}");
    }
    assert!(p.client.is_dir());
}

#[test]
fn abime_incomplet_ou_deplace_ne_s_ouvre_pas_et_ne_cache_pas_les_autres() {
    let p = poste();
    for n in ["a.txt", "b.txt", "c.txt", "bon.txt"] {
        p.coffre.ranger(&p.identite, &fichier(p.t.path(), n, n.as_bytes()), 1, &mut |_, _| {}).unwrap();
    }
    let c = p.coffre.lister(&p.identite).unwrap().elements;
    let dossier = |nom: &str| p.coffre.racine().join(ELEMENTS).join(&c.iter().find(|e| e.nom == nom).unwrap().id);
    let un = |d: PathBuf, fin: &str| {
        std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()).find(|f| f.to_string_lossy().ends_with(fin)).unwrap()
    };
    // Un octet changé dans le contenu : listé (le manifeste est bon), mais refusé à l'ouverture, sans rien écrire.
    let m = un(dossier("a.txt"), ".morceau");
    let mut o = std::fs::read(&m).unwrap();
    *o.last_mut().unwrap() ^= 1;
    std::fs::write(&m, o).unwrap();
    let id = &c.iter().find(|e| e.nom == "a.txt").unwrap().id;
    assert!(p.coffre.ouvrir(&p.identite, &p.client, id).is_err());
    assert_eq!(Coffre::copies_en_clair(&p.client), 0);
    // Le contenu d'un autre élément mis à la place : refusé. Un morceau absent, un manifeste abîmé : comptés illisibles.
    std::fs::remove_file(un(dossier("b.txt"), ".morceau")).unwrap();
    std::fs::write(un(dossier("c.txt"), ".manifeste"), "n'importe quoi").unwrap();
    let c = p.coffre.lister(&p.identite).unwrap();
    assert_eq!((c.elements.len(), c.illisibles), (2, 2));
    let bon = &c.elements.iter().find(|e| e.nom == "bon.txt").unwrap().id;
    assert!(p.coffre.ouvrir(&p.identite, &p.client, bon).is_ok());
}

/// Un inconnu qui a la carte (publique) peut chiffrer pour le titulaire : ce qu'il glisse dans le coffre n'y entre pas.
#[test]
fn un_element_forge_par_un_autre_n_est_pas_montre() {
    let p = poste();
    let autre = p.t.path().join("autre");
    let mallory = Identite::creer(&autre, "Mallory").unwrap();
    let carnet = Carnet::ouvrir(&autre).unwrap();
    let carte = p.identite.carte().unwrap();
    carnet.ajouter(carte).unwrap();
    let moi = mallory.carte().unwrap();
    carnet.verifier("Zoé", &carnet.numero("Zoé", &moi).unwrap(), &moi, 1).unwrap();
    let f = fichier(p.t.path(), "piege.txt", b"x");
    let mut e = Envoi::nouveau(&autre, &carnet, "Zoé", &f, 1).unwrap();
    let d = p.coffre.racine().join(ELEMENTS).join("piege");
    std::fs::create_dir_all(&d).unwrap();
    e.poursuivre(&mallory, &carnet, &mut DepotDossier::new(&d).unwrap()).unwrap();
    let c = p.coffre.lister(&p.identite).unwrap();
    assert_eq!((c.elements.len(), c.illisibles), (0, 1));
    assert!(p.coffre.ouvrir(&p.identite, &p.client, "piege").is_err());
}

#[test]
fn poste_perdu_le_kit_reprend_le_coffre_ailleurs() {
    let p = poste();
    for n in ["a.txt", "b.txt"] {
        p.coffre.ranger(&p.identite, &fichier(p.t.path(), n, n.as_bytes()), 7, &mut |_, _| {}).unwrap();
    }
    let usb = p.t.path().join("usb");
    std::fs::create_dir(&usb).unwrap();
    let kit = Kit::lire(&plisur_client::kit::enregistrer_copie(&p.client, &usb).unwrap()).unwrap();
    let neuf = poste();
    assert_eq!(Coffre::new(p.coffre.racine()).lister(&neuf.identite).unwrap().illisibles, 2, "sans le kit, rien");
    assert_eq!(neuf.coffre.reprendre(&neuf.identite, p.coffre.racine(), &kit, &mut |_, _| {}).unwrap(), (2, 0));
    let c = neuf.coffre.lister(&neuf.identite).unwrap().elements;
    assert_eq!(c.iter().map(|e| (e.nom.as_str(), e.range_le)).collect::<Vec<_>>(), [("a.txt", 7), ("b.txt", 7)]);
    // Une seconde fois ne range rien en double ; le kit d'un autre est refusé ; rien en clair ne traîne.
    assert_eq!(neuf.coffre.reprendre(&neuf.identite, p.coffre.racine(), &kit, &mut |_, _| {}).unwrap(), (0, 0));
    let usb2 = neuf.t.path().join("usb");
    std::fs::create_dir(&usb2).unwrap();
    let autre = Kit::lire(&plisur_client::kit::enregistrer_copie(&neuf.client, &usb2).unwrap()).unwrap();
    assert!(p.coffre.reprendre(&p.identite, p.coffre.racine(), &autre, &mut |_, _| {}).is_err());
    let restes = std::fs::read_dir(neuf.coffre.racine().join(ELEMENTS)).unwrap().flatten();
    assert_eq!(restes.filter(|e| e.file_name().to_string_lossy().starts_with('.')).count(), 0);
}

#[test]
fn un_autre_dossier_choisi_est_retenu() {
    let p = poste();
    let ailleurs = p.t.path().join("disque externe");
    assert!(Coffre::choisir(&p.client, &ailleurs).is_err(), "il doit exister");
    std::fs::create_dir(&ailleurs).unwrap();
    Coffre::choisir(&p.client, &ailleurs).unwrap();
    assert_eq!(Coffre::du_poste(&p.client, Path::new("/defaut")).racine(), ailleurs);
    std::fs::write(p.client.join(plisur_client::coffre::FICHIER), "abîmé").unwrap();
    assert_eq!(Coffre::du_poste(&p.client, &p.t.path().join("coffre")), p.coffre, "illisible : la place ordinaire");
}

/// Un coffre fait avec la 0.9.0 (`plisur envoyer <moi> … --vers-dossier`), un dossier par fichier, s'ouvre tel quel.
#[test]
fn un_coffre_fait_a_la_main_avec_la_0_9_0_s_ouvre() {
    let p = poste();
    let carnet = Carnet::ouvrir(&p.client).unwrap();
    let moi = p.identite.carte().unwrap();
    carnet.ajouter(moi.clone()).unwrap();
    carnet.verifier("Zoé", &carnet.numero("Zoé", &moi).unwrap(), &moi, 1).unwrap();
    let f = fichier(p.t.path(), "ancien.txt", b"ancien");
    let mut e = Envoi::nouveau(&p.client, &carnet, "Zoé", &f, 5).unwrap();
    let d = p.coffre.racine().join(ELEMENTS).join("2026_12_25_122840_b73648");
    std::fs::create_dir_all(&d).unwrap();
    e.poursuivre(&p.identite, &carnet, &mut DepotDossier::new(&d).unwrap()).unwrap();
    let c = p.coffre.lister(&p.identite).unwrap().elements;
    assert_eq!((c.len(), c[0].nom.as_str()), (1, "ancien.txt"));
    let o = p.coffre.ouvrir(&p.identite, &p.client, &c[0].id).unwrap();
    assert_eq!(std::fs::read(o).unwrap(), b"ancien");
}

fn vus(p: &Poste) -> Vec<String> {
    let c = p.coffre.lister(&p.identite).unwrap();
    let mut v: Vec<String> = c.elements.iter().map(|e| format!("{}/{}", e.dossier, e.nom)).collect();
    v.extend(c.dossiers.iter().map(|d| format!("[{d}]")));
    v.sort();
    v
}

fn id(p: &Poste, nom: &str) -> Cible {
    let c = p.coffre.lister(&p.identite).unwrap();
    Cible::Fichier(c.elements.iter().find(|e| e.nom == nom).unwrap().id.clone())
}

/// Un dossier entier entre au coffre, s'y range comme dans un explorateur, et en ressort identique.
#[test]
fn dossiers_importer_deplacer_renommer_sortir() {
    let p = poste();
    let source = p.t.path().join("Factures");
    std::fs::create_dir_all(source.join("2026").join("vide")).unwrap();
    fichier(&source, "edf.txt", b"edf");
    fichier(&source.join("2026"), "eau.txt", b"eau");
    fichier(&source, "desktop.ini", b"systeme");
    let seul = fichier(p.t.path(), "seul.txt", b"seul");
    let sources = [source.clone(), seul.clone(), p.t.path().join("absent")];
    let mut suivi = Vec::new();
    let b = p.coffre.importer(&p.identite, &sources, "", 10, &mut |f, t| suivi.push((f, t))).unwrap();
    assert_eq!((b.ranges.len(), b.dossiers, b.deja, b.refus.len()), (3, 3, 0, 1));
    assert_eq!(suivi.last(), Some(&(10, 10)), "un seul avancement pour tout le lot");
    assert!(suivi.windows(2).all(|w| w[0].0 <= w[1].0), "qui ne recule pas");
    let attendu = [
        "/seul.txt",
        "Factures/2026/eau.txt",
        "Factures/edf.txt",
        "[Factures/2026/vide]",
        "[Factures/2026]",
        "[Factures]",
    ];
    assert_eq!(vus(&p), attendu);
    // Une seconde fois : rien en double. Un autre contenu sous le même nom entre à côté.
    let b = p.coffre.importer(&p.identite, &sources[..2], "", 11, &mut |_, _| {}).unwrap();
    assert_eq!((b.ranges.len(), b.dossiers, b.deja), (0, 0, 3));
    std::fs::write(&seul, "autre").unwrap();
    let b = p.coffre.importer(&p.identite, &sources[1..2], "", 12, &mut |_, _| {}).unwrap();
    assert_eq!(b.ranges[0].nom, "seul (2).txt");
    // Créer, renommer, déplacer.
    assert_eq!(p.coffre.creer_dossier(&p.identite, "", " Privé ", 13).unwrap(), "Privé");
    for mauvais in ["privé", "factures", "", "a/b", "..", "CON", "fin."] {
        assert!(p.coffre.creer_dossier(&p.identite, "", mauvais, 13).is_err(), "{mauvais}");
    }
    let factures = Cible::Dossier("Factures".to_owned());
    p.coffre.deplacer(&p.identite, &[factures.clone(), id(&p, "seul.txt")], "Privé", 14).unwrap();
    p.coffre.renommer(&p.identite, &Cible::Dossier("Privé/Factures".to_owned()), "factures", 15).unwrap();
    p.coffre.renommer(&p.identite, &id(&p, "seul.txt"), "tout seul.txt", 16).unwrap();
    assert!(p.coffre.renommer(&p.identite, &id(&p, "tout seul.txt"), "FACTURES", 16).is_err(), "nom déjà pris");
    let dans_lui =
        p.coffre.deplacer(&p.identite, &[Cible::Dossier("Privé/factures".to_owned())], "Privé/factures/2026", 17);
    assert!(dans_lui.is_err());
    assert!(p.coffre.deplacer(&p.identite, &[factures], "", 17).is_err(), "il n'est plus là");
    let attendu = [
        "/seul (2).txt",
        "Privé/factures/2026/eau.txt",
        "Privé/factures/edf.txt",
        "Privé/tout seul.txt",
        "[Privé/factures/2026/vide]",
        "[Privé/factures/2026]",
        "[Privé/factures]",
        "[Privé]",
    ];
    assert_eq!(vus(&p), attendu);
    // Un seul rangement sur le disque, chiffré : aucun nom n'y paraît.
    let r: Vec<_> = std::fs::read_dir(p.coffre.racine().join(RANGEMENT)).unwrap().flatten().collect();
    assert_eq!(r.len(), 1);
    for f in std::fs::read_dir(r[0].path()).unwrap().flatten() {
        let o = std::fs::read(f.path()).unwrap();
        assert!(o.starts_with(b"age-encryption.org/") && !o.windows(8).any(|w| w == b"factures"));
    }
    // Sortir : l'arborescence, les noms donnés, sans rien écraser.
    let vers = p.t.path().join("sortie");
    std::fs::create_dir_all(vers.join("Privé")).unwrap();
    let prive = [Cible::Dossier("Privé".to_owned())];
    let s = p.coffre.sortir_tous(&p.identite, &prive, &vers).unwrap();
    assert_eq!(s, [vers.join("Privé (2)")]);
    assert_eq!(std::fs::read(s[0].join("factures").join("2026").join("eau.txt")).unwrap(), b"eau");
    assert_eq!(std::fs::read(s[0].join("tout seul.txt")).unwrap(), b"seul");
    assert!(s[0].join("factures").join("2026").join("vide").is_dir());
    // Copier : des copies en clair, comptées puis effacées ; une modifiée reste.
    let c = p.coffre.copier(&p.identite, &p.client, &prive).unwrap();
    assert_eq!(Coffre::copies_en_clair(&p.client), 3);
    std::fs::write(c[0].join("tout seul.txt"), "modifié").unwrap();
    let (effacees, restent) = p.coffre.effacer_copies(&p.identite, &p.client).unwrap();
    assert_eq!((effacees, restent), (2, vec![c[0].join("tout seul.txt")]));
    assert!(!c[0].join("factures").exists(), "les dossiers vidés partent aussi");
    // Retirer un dossier retire ce qu'il contient, et rien d'autre.
    assert_eq!(p.coffre.retirer_tous(&p.identite, &prive, 18).unwrap(), 3);
    assert_eq!(vus(&p), ["/seul (2).txt"]);
    assert!(source.join("2026").join("eau.txt").exists(), "les originaux ne bougent pas");
}

/// Le rangement abîmé ou forgé ne coûte aucun fichier : ils reviennent à la racine, sous leur nom d'origine.
#[test]
fn rangement_abime_rien_n_est_perdu() {
    let p = poste();
    let f = fichier(p.t.path(), "a.txt", b"a");
    p.coffre.creer_dossier(&p.identite, "", "D", 1).unwrap();
    p.coffre.importer(&p.identite, &[f], "D", 2, &mut |_, _| {}).unwrap();
    p.coffre.renommer(&p.identite, &id(&p, "a.txt"), "b.txt", 3).unwrap();
    assert_eq!(vus(&p), ["D/b.txt", "[D]"]);
    let r = std::fs::read_dir(p.coffre.racine().join(RANGEMENT)).unwrap().flatten().next().unwrap().path();
    for m in std::fs::read_dir(&r).unwrap().flatten() {
        std::fs::write(m.path(), "abîmé").unwrap();
    }
    assert_eq!(vus(&p), ["/a.txt"]);
    p.coffre.creer_dossier(&p.identite, "", "Neuf", 4).unwrap();
    assert_eq!(vus(&p), ["/a.txt", "[Neuf]"]);
}

/// Importer le dossier qui contient le coffre tournerait en rond.
#[test]
fn le_coffre_ne_s_importe_pas_lui_meme() {
    let p = poste();
    p.coffre.creer_dossier(&p.identite, "", "D", 1).unwrap();
    for d in [p.t.path().to_path_buf(), p.coffre.racine().to_path_buf(), p.coffre.racine().join(ELEMENTS)] {
        if d.is_dir() {
            let b = p.coffre.importer(&p.identite, &[d], "", 1, &mut |_, _| {}).unwrap();
            assert_eq!((b.ranges.len(), b.refus.len()), (0, 1));
        }
    }
    assert!(p.coffre.importer(&p.identite, &[], "Absent", 1, &mut |_, _| {}).is_err());
}

#[test]
fn le_kit_reprend_aussi_les_dossiers_et_les_noms() {
    let p = poste();
    p.coffre.creer_dossier(&p.identite, "", "Vide", 1).unwrap();
    p.coffre.creer_dossier(&p.identite, "", "Photos", 1).unwrap();
    p.coffre.importer(&p.identite, &[fichier(p.t.path(), "a.txt", b"a")], "Photos", 2, &mut |_, _| {}).unwrap();
    p.coffre.renommer(&p.identite, &id(&p, "a.txt"), "vacances.txt", 3).unwrap();
    let usb = p.t.path().join("usb");
    std::fs::create_dir(&usb).unwrap();
    let kit = Kit::lire(&plisur_client::kit::enregistrer_copie(&p.client, &usb).unwrap()).unwrap();
    let neuf = poste();
    assert_eq!(neuf.coffre.reprendre(&neuf.identite, p.coffre.racine(), &kit, &mut |_, _| {}).unwrap(), (1, 0));
    assert_eq!(vus(&neuf), ["Photos/vacances.txt", "[Photos]", "[Vide]"]);
}

#[test]
fn apercu_du_texte_sans_rien_ecrire() {
    let p = poste();
    let sources = [
        fichier(p.t.path(), "note.txt", "\u{feff}été\r\nfin".as_bytes()),
        fichier(p.t.path(), "photo.bin", &[0, 159, 146, 150]),
        fichier(p.t.path(), "gros.txt", &vec![b'a'; 1_100_000]),
    ];
    p.coffre.importer(&p.identite, &sources, "", 1, &mut |_, _| {}).unwrap();
    let texte = |nom: &str| match id(&p, nom) {
        Cible::Fichier(i) => p.coffre.texte(&p.identite, &i),
        Cible::Dossier(_) => unreachable!(),
    };
    assert_eq!(texte("note.txt").unwrap(), "été\nfin");
    assert!(texte("photo.bin").unwrap_err().to_string().contains("pas du texte"));
    assert!(texte("gros.txt").unwrap_err().to_string().contains("trop grand"));
    assert_eq!(Coffre::copies_en_clair(&p.client), 0);
}
