//! Envoi en mode B de bout en bout, sans réseau : Alice envoie à Bob par morceaux chiffrés, l'envoi est coupé puis
//! repris, Bob ouvre et retrouve le fichier à l'identique. Puis chaque falsification est refusée sans rien écrire.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use std::io::Read as _;
use std::path::{Path, PathBuf};

use plisur_client::Erreur;
use plisur_client::carnet::Carnet;
use plisur_client::envoi::{Avancement, Depot, DepotDossier, Envoi, chiffrer};
use plisur_client::identite::Identite;
use plisur_client::ouverture::ouvrir_dossier;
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

/// `a` ajoute la carte de `b` et la vérifie (numéro comparé).
fn connaitre(a: &Personne, b: &Personne) {
    let carte = b.identite.carte().unwrap();
    a.carnet.ajouter(carte.clone()).unwrap();
    let moi = a.identite.carte().unwrap();
    let numero = a.carnet.numero(&carte.nom, &moi).unwrap();
    a.carnet.verifier(&carte.nom, &numero, &moi, 1).unwrap();
}

/// Un dépôt qui casse après `reste` dépôts (coupure réseau).
struct Fragile {
    dedans: DepotDossier,
    reste: usize,
    deposes: usize,
}

impl Depot for Fragile {
    fn deposer(&mut self, nom: &str, contenu: &[u8]) -> Result<(), Erreur> {
        if self.reste == 0 {
            return Err(Erreur::new("connexion coupée"));
        }
        self.reste -= 1;
        self.deposes += 1;
        self.dedans.deposer(nom, contenu)
    }
}

fn dechiffrer(i: &Identite, chemin: &Path) -> Vec<u8> {
    let d = age::Decryptor::new(std::fs::File::open(chemin).unwrap()).unwrap();
    let mut r = d.decrypt(std::iter::once(i.age() as &dyn age::Identity)).unwrap();
    let mut v = Vec::new();
    r.read_to_end(&mut v).unwrap();
    v
}

fn fichiers(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

fn contenu(n: usize) -> Vec<u8> {
    (0..n).map(|i| u8::try_from((i * 7 + i / 13) % 251).unwrap()).collect()
}

#[test]
fn envoi_coupe_repris_puis_ouvert_a_l_identique() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    connaitre(&bob, &alice);
    let source = d.path().join("bilan 2026.pdf");
    std::fs::write(&source, contenu(3500)).unwrap();
    let boite = d.path().join("boite_de_bob");

    // 4 morceaux de 1 000 octets ; la connexion coupe après 2.
    let mut envoi = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1000).unwrap();
    let id = envoi.id().to_owned();
    let mut fragile = Fragile { dedans: DepotDossier::new(&boite).unwrap(), reste: 2, deposes: 0 };
    assert!(envoi.poursuivre(&alice.identite, &alice.carnet, &mut fragile).is_err());
    assert_eq!(fichiers(&boite).len(), 2);
    let coupe = (id.clone(), "Bob".to_owned(), "bilan 2026.pdf".to_owned());
    assert_eq!(Envoi::en_cours(&alice.dossier), (vec![coupe.clone()], 0));
    // L'écran Envoyés le montre coupé, 2 morceaux sur 4 ; un état abîmé à côté est compté, sans cacher l'autre.
    std::fs::write(alice.dossier.join("envois").join(format!("{:032x}.txt", 9)), "abîmé\n").unwrap();
    let (resumes, illisibles) = Envoi::resumes(&alice.dossier);
    assert_eq!(illisibles, 1);
    assert_eq!(Envoi::en_cours(&alice.dossier), (vec![coupe], 1), "un état abîmé ne bloque pas les autres");
    assert_eq!(Envoi::noms(&alice.dossier).len(), 1);
    assert_eq!(resumes.len(), 1);
    let r = &resumes[0];
    assert_eq!(
        (r.id.as_str(), r.pour.as_str(), r.nom.as_str(), r.taille, r.cree_le, r.deposes, r.morceaux, r.termine),
        (id.as_str(), "Bob", "bilan 2026.pdf", 3500, 100, 2, 4, false)
    );
    std::fs::remove_file(alice.dossier.join("envois").join(format!("{:032x}.txt", 9))).unwrap();
    // Bob n'ouvre rien d'incomplet.
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &d.path().join("recus")).unwrap();
    assert!(r.ouverts.is_empty() && r.refuses.is_empty() && r.incomplets == vec![id.clone()], "{r:?}");

    // Reprise : seuls les deux morceaux manquants et le manifeste partent.
    let mut reprise = Envoi::reprendre(&alice.dossier, &id).unwrap();
    let mut depot = Fragile { dedans: DepotDossier::new(&boite).unwrap(), reste: 100, deposes: 0 };
    let bilan = reprise.poursuivre(&alice.identite, &alice.carnet, &mut depot).unwrap();
    assert_eq!((bilan.deposes, bilan.deja, bilan.total, bilan.termine), (2, 2, 4, true));
    assert_eq!(depot.deposes, 3);
    assert!(Envoi::en_cours(&alice.dossier).0.is_empty());
    let (resumes, _) = Envoi::resumes(&alice.dossier);
    assert_eq!((resumes[0].deposes, resumes[0].morceaux, resumes[0].termine), (4, 4, true));

    // Bob ouvre : le fichier, à l'identique, signé par Alice.
    let recus = d.path().join("recus");
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert!(r.refuses.is_empty() && r.incomplets.is_empty(), "{r:?}");
    assert_eq!(r.ouverts.len(), 1);
    assert_eq!((r.ouverts[0].de.as_str(), r.ouverts[0].taille), ("Alice", 3500));
    assert_eq!(std::fs::read(recus.join("bilan 2026.pdf")).unwrap(), contenu(3500));
    // Rouvrir ne fait pas de seconde copie : la marque d'ouverture retrouve le fichier déjà posé.
    let r2 = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert_eq!(r2.ouverts[0].chemin, recus.join("bilan 2026.pdf"));
    assert!(!recus.join("bilan 2026 (2).pdf").exists());
    // Un fichier du même nom qui n'est pas celui-là n'est jamais écrasé : l'envoi rouvert (marque oubliée) va à côté.
    plisur_client::ouverture::effacer_marque(&bob.dossier, &id);
    ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert_eq!(std::fs::read(recus.join("bilan 2026 (2).pdf")).unwrap(), contenu(3500));
}

/// Un envoi de 2 000 morceaux (16 Gio à 8 Mio le morceau) coupé vers la fin se reprend (relecture du 24/12, point 3 :
/// au-delà de 64 Kio d'état, soit environ 840 morceaux, il ne se reprenait plus et bloquait les autres commandes).
#[test]
fn envoi_de_milliers_de_morceaux_repris() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    let source = d.path().join("gros.bin");
    std::fs::write(&source, contenu(2000)).unwrap();
    let e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1).unwrap();
    let fichier = alice.dossier.join("envois").join(format!("{}.txt", e.id()));
    let mut etat = std::fs::read_to_string(&fichier).unwrap();
    for (i, o) in contenu(2000).iter().enumerate().take(1998) {
        etat.push_str(&format!("envoye: {} {}\n", i + 1, plisur_client::envoi::hex(&Sha256::digest([*o]))));
    }
    assert!(etat.len() > 65_536);
    std::fs::write(&fichier, etat).unwrap();
    assert_eq!(Envoi::en_cours(&alice.dossier).0.len(), 1);
    let mut depot = DepotDossier::new(&d.path().join("boite")).unwrap();
    let b = Envoi::reprendre(&alice.dossier, e.id())
        .unwrap()
        .poursuivre(&alice.identite, &alice.carnet, &mut depot)
        .unwrap();
    assert_eq!((b.deposes, b.deja, b.total, b.termine), (2, 1998, 2000, true));
}

/// Alice envoie `n` octets à Bob ; rend la boîte de Bob.
fn envoyer(d: &Path, alice: &Personne, a: &str, n: usize, boite: &str) -> PathBuf {
    let source = d.join(format!("{a}.bin"));
    std::fs::write(&source, contenu(n)).unwrap();
    let boite = d.join(boite);
    let mut depot = DepotDossier::new(&boite).unwrap();
    let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1000).unwrap();
    e.poursuivre(&alice.identite, &alice.carnet, &mut depot).unwrap();
    boite
}

fn refus(r: &plisur_client::ouverture::Ouverture) -> String {
    r.refuses.iter().map(|f| f.raison.clone()).collect::<Vec<_>>().join(" | ")
}

#[test]
fn falsifications_refusees_sans_rien_ecrire() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob, carol) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"), personne(d.path(), "Carol"));
    connaitre(&alice, &bob);
    connaitre(&bob, &alice);
    connaitre(&carol, &alice);
    let recus = d.path().join("recus");

    // Morceau échangé avec celui d'un autre envoi (même expéditeur, même destinataire).
    let b1 = envoyer(d.path(), &alice, "un", 2500, "b1");
    let b2 = envoyer(d.path(), &alice, "deux", 2500, "b2");
    let (m1, m2) = (fichiers(&b1), fichiers(&b2));
    let deuxieme = |v: &[PathBuf]| v.iter().find(|p| p.to_string_lossy().ends_with(".000002.morceau")).unwrap().clone();
    std::fs::copy(deuxieme(&m2), deuxieme(&m1)).unwrap();
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &b1, &recus).unwrap();
    // Le morceau étranger est rangé avec son propre envoi : celui-ci reste incomplet, rien n'est écrit.
    assert!(r.ouverts.is_empty() && r.incomplets.len() == 2, "{r:?}");

    // Manifeste retouché (nom changé) puis rechiffré pour Bob : la signature ne tient plus.
    let b3 = envoyer(d.path(), &alice, "trois", 1500, "b3");
    let manifeste = fichiers(&b3).into_iter().find(|p| p.to_string_lossy().ends_with(".manifeste")).unwrap();
    let clair =
        String::from_utf8(dechiffrer(&bob.identite, &manifeste)).unwrap().replace("nom: trois.bin", "nom: facture.exe");
    std::fs::write(
        &manifeste,
        chiffrer(&bob.identite.carte().unwrap().destinataire().unwrap(), clair.as_bytes()).unwrap(),
    )
    .unwrap();
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &b3, &recus).unwrap();
    assert!(r.ouverts.is_empty() && refus(&r).contains("signature fausse"), "{r:?}");

    // Envoi d'Alice à Bob, que Bob (ou un voleur) rechiffre pour Carol : destiné à quelqu'un d'autre.
    let b4 = envoyer(d.path(), &alice, "quatre", 1500, "b4");
    let pour_carol = d.path().join("pour_carol");
    std::fs::create_dir(&pour_carol).unwrap();
    let carol_age = carol.identite.carte().unwrap().destinataire().unwrap();
    for f in fichiers(&b4) {
        let clair = dechiffrer(&bob.identite, &f);
        std::fs::write(pour_carol.join(f.file_name().unwrap()), chiffrer(&carol_age, &clair).unwrap()).unwrap();
    }
    let r = ouvrir_dossier(&carol.identite, &carol.carnet, &pour_carol, &recus).unwrap();
    assert!(r.ouverts.is_empty() && refus(&r).contains("quelqu'un d'autre"), "{r:?}");

    // Expéditeur que Bob n'a pas vérifié : Carol lui écrit sans s'être fait connaître.
    connaitre(&carol, &bob);
    let source = d.path().join("cinq.bin");
    std::fs::write(&source, contenu(10)).unwrap();
    let b5 = d.path().join("b5");
    let mut e = Envoi::nouveau_par(&carol.dossier, &carol.carnet, "Bob", &source, 100, 1000).unwrap();
    e.poursuivre(&carol.identite, &carol.carnet, &mut DepotDossier::new(&b5).unwrap()).unwrap();
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &b5, &recus).unwrap();
    assert!(r.ouverts.is_empty() && refus(&r).contains("expéditeur inconnu"), "{r:?}");

    // Rien n'a été écrit.
    assert!(!recus.exists() || fichiers(&recus).is_empty(), "{:?}", fichiers(&recus));
}

#[test]
fn reprise_refusee_si_le_fichier_ou_la_cle_du_destinataire_change() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    let source = d.path().join("contrat.pdf");
    std::fs::write(&source, contenu(3000)).unwrap();
    let boite = d.path().join("boite");
    let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1000).unwrap();
    let mut coupe = Fragile { dedans: DepotDossier::new(&boite).unwrap(), reste: 1, deposes: 0 };
    assert!(e.poursuivre(&alice.identite, &alice.carnet, &mut coupe).is_err());
    // Le fichier change (même taille) : la reprise s'arrête.
    let mut autre = contenu(3000);
    autre[10] ^= 1;
    std::fs::write(&source, &autre).unwrap();
    let mut depot = DepotDossier::new(&boite).unwrap();
    let erreur = Envoi::reprendre(&alice.dossier, e.id())
        .unwrap()
        .poursuivre(&alice.identite, &alice.carnet, &mut depot)
        .unwrap_err();
    assert!(erreur.to_string().contains("a changé"), "{erreur}");
    std::fs::write(&source, contenu(3000)).unwrap();
    // La clé de Bob change : la reprise s'arrête aussi.
    let bob2 = personne(&d.path().join("ailleurs"), "Bob");
    alice.carnet.ajouter(bob2.identite.carte().unwrap()).unwrap();
    let erreur = Envoi::reprendre(&alice.dossier, e.id())
        .unwrap()
        .poursuivre(&alice.identite, &alice.carnet, &mut depot)
        .unwrap_err();
    assert!(erreur.to_string().contains("a changé"), "{erreur}");
    // Et un nouvel envoi n'est même pas permis avant une nouvelle vérification.
    assert!(Envoi::nouveau(&alice.dossier, &alice.carnet, "Bob", &source, 100).is_err());
    // Un nom de fichier dangereux n'est pas envoyé.
    let dangereux = d.path().join("nul.txt");
    std::fs::write(&dangereux, b"x").unwrap();
    connaitre(&alice, &bob2);
    let e = Envoi::nouveau(&alice.dossier, &alice.carnet, "Bob", &dangereux, 100).unwrap_err();
    assert!(e.to_string().contains("nom de fichier refusé"), "{e}");
}

/// Un envoi dont la suite ne viendra pas se met de côté, sur demande seulement ; il ne revient plus et rien n'est
/// détruit (relecture du 24/12, point 13).
#[test]
fn envoi_incomplet_mis_de_cote() {
    use plisur_client::ecart::{DOSSIER_ECARTES, attentes_notees, ecarter, noter_refus, refus_notes};
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    connaitre(&bob, &alice);
    let source = d.path().join("contrat.pdf");
    std::fs::write(&source, contenu(3000)).unwrap();
    let boite = d.path().join("boite");
    let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1000).unwrap();
    let mut coupe = Fragile { dedans: DepotDossier::new(&boite).unwrap(), reste: 2, deposes: 0 };
    assert!(e.poursuivre(&alice.identite, &alice.carnet, &mut coupe).is_err());
    let recus = d.path().join("recus");
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert_eq!((r.incomplets.len(), r.attentes[0].fichiers.len()), (1, 2), "{r:?}");
    noter_refus(&boite, &r).unwrap();
    assert!(refus_notes(&boite).unwrap().is_empty());
    assert_eq!(attentes_notees(&boite).unwrap()[0].quoi, e.id());
    // Comme la réception l'affiche : « envoi <identifiant> ».
    assert_eq!(ecarter(&boite, &format!("envoi {}", e.id())).unwrap().len(), 2);
    assert!(attentes_notees(&boite).unwrap().is_empty());
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert!(r.incomplets.is_empty(), "{r:?}");
    assert_eq!(fichiers(&boite.join(DOSSIER_ECARTES)).len(), 2, "rien n'est détruit");
}

/// Un dépôt bridé : chaque dépôt attend `pause` (une liaison lente simulée).
struct Lent {
    dedans: DepotDossier,
    pause: std::time::Duration,
}

impl Depot for Lent {
    fn deposer(&mut self, nom: &str, contenu: &[u8]) -> Result<(), Erreur> {
        std::thread::sleep(self.pause);
        self.dedans.deposer(nom, contenu)
    }
}

#[test]
fn une_liaison_lente_est_dite_pendant_l_envoi_avec_le_conseil() {
    let d = tempfile::tempdir().unwrap();
    let alice = personne(d.path(), "Alice");
    let bob = personne(d.path(), "Bob");
    connaitre(&alice, &bob);
    let source = d.path().join("plan.bin");
    std::fs::write(&source, contenu(3 * 64 * 1024)).unwrap();
    // Trois morceaux de 64 Kio, 0,8 s chacun : moins de 100 Ko/s.
    let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 1, 64 * 1024).unwrap();
    let mut depot = Lent {
        dedans: DepotDossier::new(&d.path().join("lent")).unwrap(),
        pause: std::time::Duration::from_millis(800),
    };
    let mut vus: Vec<Avancement> = Vec::new();
    let b = e.poursuivre_suivi(&alice.identite, &alice.carnet, &mut depot, &mut |a| vus.push(a.clone())).unwrap();
    assert_eq!(vus.len(), 3);
    assert_eq!(vus.iter().map(|a| a.octets_faits).collect::<Vec<_>>(), vec![65_536, 131_072, 196_608]);
    assert_eq!(vus[0].avis, None, "rien n'est jugé avant deux secondes de mesure");
    let avis = vus[2].avis.as_deref().unwrap();
    assert!(avis.starts_with("Connexion lente : ") && avis.contains("branchez un câble réseau"), "{avis}");
    assert_eq!(b.avis.as_deref(), Some(avis));

    // Le même envoi sans attente : aucun avis.
    let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 1, 64 * 1024).unwrap();
    let mut vite = DepotDossier::new(&d.path().join("vite")).unwrap();
    let mut avis_vus = 0;
    let b = e
        .poursuivre_suivi(&alice.identite, &alice.carnet, &mut vite, &mut |a| avis_vus += usize::from(a.avis.is_some()))
        .unwrap();
    assert_eq!((avis_vus, b.avis), (0, None));
}

/// Un envoi refusé, mis de côté, n'est plus réessayé ni signalé ; ses fichiers restent, chiffrés, dans `ecartes/`.
/// Un envoi ouvert, ou ce qui n'a pas été refusé, ne s'écarte pas.
#[test]
fn envoi_refuse_mis_de_cote_sans_rien_detruire() {
    use plisur_client::ecart::{DOSSIER_ECARTES, ecarter, noter_refus};
    let d = tempfile::tempdir().unwrap();
    let (alice, bob, carol) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"), personne(d.path(), "Carol"));
    connaitre(&alice, &bob);
    connaitre(&bob, &alice);
    connaitre(&carol, &bob);
    let recus = d.path().join("recus");
    // Dans la même boîte : un envoi d'Alice, qui s'ouvre, et un de Carol, que Bob ne connaît pas.
    let boite = envoyer(d.path(), &alice, "ok", 1500, "boite");
    let source = d.path().join("inconnu.bin");
    std::fs::write(&source, contenu(10)).unwrap();
    let mut e = Envoi::nouveau_par(&carol.dossier, &carol.carnet, "Bob", &source, 100, 1000).unwrap();
    e.poursuivre(&carol.identite, &carol.carnet, &mut DepotDossier::new(&boite).unwrap()).unwrap();
    let r = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert_eq!((r.ouverts.len(), r.refuses.len()), (1, 1), "{r:?}");
    assert!(refus(&r).contains("expéditeur inconnu"), "{r:?}");
    assert_eq!(r.refuses[0].fichiers.len(), 2, "le manifeste et le morceau : {r:?}");
    plisur_client::ssh::ranger_ouverts(&boite, &r).unwrap();
    noter_refus(&boite, &r).unwrap();

    assert!(ecarter(&boite, &r.ouverts[0].envoi).is_err(), "un envoi ouvert ne s'écarte pas");
    assert!(ecarter(&boite, "rien de tel").is_err());
    let mut deplaces = ecarter(&boite, &r.refuses[0].quoi).unwrap();
    deplaces.sort();
    let mut attendus: Vec<String> =
        r.refuses[0].fichiers.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
    attendus.sort();
    assert_eq!(deplaces, attendus);

    // Plus réessayé, plus signalé ; les copies chiffrées restent lisibles pour une enquête.
    let r2 = ouvrir_dossier(&bob.identite, &bob.carnet, &boite, &recus).unwrap();
    assert!(r2.ouverts.is_empty() && r2.refuses.is_empty() && r2.incomplets.is_empty(), "{r2:?}");
    for n in &deplaces {
        assert!(std::fs::metadata(boite.join(DOSSIER_ECARTES).join(n)).unwrap().len() > 0, "{n}");
    }
    assert!(ecarter(&boite, &r.refuses[0].quoi).is_err(), "déjà mis de côté");
}

/// Un envoi commencé vers un compte ne se finit pas vers un autre (relecture du 24/12, point 9) ; un état d'avant, sans
/// compte, prend celui de la reprise ; un envoi coupé s'abandonne, un envoi terminé non.
#[test]
fn envoi_lie_a_son_compte_et_abandon() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    let source = d.path().join("contrat.pdf");
    std::fs::write(&source, contenu(3000)).unwrap();
    let boite = d.path().join("boite");
    let commencer = |compte: Option<&str>| {
        let mut e = Envoi::nouveau_par(&alice.dossier, &alice.carnet, "Bob", &source, 100, 1000).unwrap();
        if let Some(c) = compte {
            e.vers_compte(c).unwrap();
        }
        let mut coupe = Fragile { dedans: DepotDossier::new(&boite).unwrap(), reste: 1, deposes: 0 };
        assert!(e.poursuivre(&alice.identite, &alice.carnet, &mut coupe).is_err());
        e.id().to_owned()
    };
    let id = commencer(Some("bob"));
    let mut e = Envoi::reprendre(&alice.dossier, &id).unwrap();
    assert_eq!(e.compte(), Some("bob"));
    assert!(e.vers_compte("carol").unwrap_err().to_string().contains("compte « bob »"));
    assert!(e.vers_dossier().is_err() && e.vers_compte("Pas Un Compte").is_err());
    e.vers_compte("bob").unwrap();
    // Un état écrit par l'ancienne version n'a pas de ligne « compte ».
    let ancien = commencer(None);
    let mut a = Envoi::reprendre(&alice.dossier, &ancien).unwrap();
    assert_eq!(a.compte(), None);
    a.vers_compte("bob").unwrap();
    assert_eq!(Envoi::reprendre(&alice.dossier, &ancien).unwrap().compte(), Some("bob"));

    // Abandon : l'état et les dépôts de cet envoi seulement ; le fichier d'origine reste.
    for i in [&id, &ancien] {
        plisur_client::accuses::noter_depot(&alice.dossier, &format!("{i}.000001.morceau"), &"a".repeat(64)).unwrap();
    }
    assert_eq!(Envoi::abandonner(&alice.dossier, &id).unwrap(), "contrat.pdf");
    assert!(source.exists() && Envoi::reprendre(&alice.dossier, &id).is_err());
    let depots = std::fs::read_to_string(alice.dossier.join("depots.txt")).unwrap();
    assert!(!depots.contains(&id) && depots.contains(&ancien), "{depots}");
    assert!(alice.carnet.compte_propose("Bob", "eve").unwrap(), "aucun envoi fini : compte encore inconnu");
    a.poursuivre(&alice.identite, &alice.carnet, &mut DepotDossier::new(&boite).unwrap()).unwrap();
    assert!(alice.carnet.compte_propose("Bob", "eve").is_err() && !alice.carnet.compte_propose("Bob", "bob").unwrap());
    assert!(Envoi::abandonner(&alice.dossier, &ancien).unwrap_err().to_string().contains("terminé"));
}

/// La copie en clair faite pour un agent IA part avec l'envoi, repris ou abandonné ; rien d'autre n'est effacé.
#[test]
fn copie_de_l_agent_ia_retiree_a_la_fin() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (personne(d.path(), "Alice"), personne(d.path(), "Bob"));
    connaitre(&alice, &bob);
    let attente = alice.dossier.join(plisur_client::envoi::ATTENTE);
    let mut depot = DepotDossier::new(&d.path().join("boite")).unwrap();
    for (n, abandon) in [("un", false), ("deux", true)] {
        let copie = attente.join(n).join("facture.pdf");
        std::fs::create_dir_all(copie.parent().unwrap()).unwrap();
        std::fs::write(&copie, b"x").unwrap();
        let mut e = Envoi::nouveau(&alice.dossier, &alice.carnet, "Bob", &copie, 1).unwrap();
        if abandon {
            Envoi::abandonner(&alice.dossier, e.id()).unwrap();
        } else {
            e.poursuivre(&alice.identite, &alice.carnet, &mut depot).unwrap();
        }
        assert!(!copie.exists() && attente.exists(), "{n}");
    }
}
