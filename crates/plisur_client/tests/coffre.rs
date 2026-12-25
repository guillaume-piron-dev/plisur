//! Le coffre sans serveur : ranger, lister, ouvrir, retirer, reprendre avec le kit après la perte du poste.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, missing_docs)]

use std::path::{Path, PathBuf};

use plisur_client::carnet::Carnet;
use plisur_client::coffre::{Coffre, ELEMENTS};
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
