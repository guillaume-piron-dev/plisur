//! De l'installation au premier fichier ouvert, sans terminal : la vraie fenêtre, ses vraies actions, et un serveur
//! SFTP d'essai dans ce processus. Un seul essai par programme : la boucle d'événements de Slint ne s'installe qu'une
//! fois.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    missing_docs
)]

#[allow(dead_code)] // partagé avec les essais de plisur_client, qui se servent du reste
#[path = "../../plisur_client/tests/commun/mod.rs"]
mod commun;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use commun::{Annonce, Scenario, honnete, lancer};
use i_slint_backend_testing::{ElementHandle, ElementQuery};
use plisur_client::carte::Carte;
use plisur_client::envoi::{chiffrer_pour, hex};
use plisur_client::identite::Identite;
use plisur_client::ssh::Serveur;
use plisur_interface::FenetrePlisur;
use sha2::{Digest as _, Sha256};
use slint::ComponentHandle as _;

/// Une fenêtre neuve sur le dossier `client`, comme au lancement du programme.
fn ouvrir(client: &Path) -> FenetrePlisur {
    let f = FenetrePlisur::new().unwrap();
    f.window().set_size(slint::LogicalSize::new(1000.0, 2000.0));
    plisur_interface::montrer(&f, &plisur_interface::vue(client).unwrap());
    plisur_interface::brancher(&f, client);
    f
}

fn element(f: &FenetrePlisur, debut: &str) -> ElementHandle {
    let cherche = debut.to_owned();
    ElementQuery::from_root(f)
        .match_predicate(move |e| e.accessible_label().is_some_and(|l| l.starts_with(cherche.as_str())))
        .find_first()
        .unwrap_or_else(|| panic!("« {debut} » absent de l'écran ; message : {}", f.get_message()))
}

fn ecrire(f: &FenetrePlisur, champ: &str, valeur: &str) {
    element(f, champ).set_accessible_value(valeur);
}

/// Presse un bouton, par son libellé accessible, et attend la fin de l'action ; rend le message affiché.
fn presser(f: &FenetrePlisur, bouton: &str) -> String {
    let e = element(f, bouton);
    assert_eq!(e.accessible_enabled(), Some(true), "« {bouton} » est éteint");
    e.invoke_accessible_default_action();
    attendre(f, bouton, |f| !f.get_en_cours());
    f.get_message().to_string()
}

/// Laisse tourner la boucle d'événements jusqu'à ce que `fini` soit vrai.
fn attendre(f: &FenetrePlisur, quoi: &str, fini: fn(&FenetrePlisur) -> bool) {
    let (faible, debut) = (f.as_weak(), std::time::Instant::now());
    let minuterie = slint::Timer::default();
    minuterie.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(10), move || {
        if faible.upgrade().is_none_or(|f| fini(&f)) || debut.elapsed().as_secs() > 60 {
            slint::quit_event_loop().unwrap();
        }
    });
    // Un arrêt demandé deux fois par la minuterie de l'action d'avant peut attendre encore dans la file (vu sur un Mac
    // lent) : la boucle rend alors la main avant la fin de celle-ci, et on la reprend.
    while !fini(f) && debut.elapsed().as_secs() <= 60 {
        slint::run_event_loop_until_quit().unwrap();
    }
    assert!(fini(f), "« {quoi} » ne finit pas");
}

fn reussi(f: &FenetrePlisur, bouton: &str) -> String {
    let m = presser(f, bouton);
    assert!(!f.get_message_erreur(), "« {bouton} » : {m}");
    m
}

fn refuse(f: &FenetrePlisur, bouton: &str) -> String {
    let m = presser(f, bouton);
    assert!(f.get_message_erreur(), "« {bouton} » aurait dû être refusé : {m}");
    m
}

/// Un fichier déposé par WinSCP pour `bureau`, chiffré par le serveur : le dépôt et son manifeste.
fn depot(id: u8, nom: &str, contenu: &[u8], carte: &Carte) -> Vec<Annonce> {
    let manifeste = format!(
        "plisur-manifeste v1\nmode: A\nnom: {nom}\ntaille: {}\nsha256: {}\ndeposant: dupont\ndestinataire: bureau\n\
         depose_le: 1798000000\n",
        contenu.len(),
        hex(&Sha256::digest(contenu))
    );
    let pour = carte.destinataires().unwrap();
    let chiffre = |clair: &[u8]| chiffrer_pour(&pour, clair).unwrap();
    vec![
        honnete(&format!("{id:032x}.age"), &chiffre(contenu)),
        honnete(&format!("{id:032x}.manifeste.age"), &chiffre(manifeste.as_bytes())),
    ]
}

/// Ce que fait l'administrateur des deux fichiers reçus : la clé SSH est acceptée ; les clés de réception sont celles
/// du poste.
fn enregistrer_le_compte(usb: &Path, carte: &Carte, scenario: &Arc<Scenario>) {
    let lire = |suffixe: &str| {
        let f = std::fs::read_dir(usb).unwrap().map(|e| e.unwrap().path());
        let f: Vec<PathBuf> = f.filter(|p| p.to_string_lossy().ends_with(suffixe)).collect();
        assert_eq!(f.len(), 1, "un seul fichier {suffixe} : {f:?}");
        std::fs::read_to_string(&f[0]).unwrap()
    };
    assert_eq!(lire("_age.pub"), format!("{}\n{}\n", carte.age, carte.recuperation));
    *scenario.cle_autorisee.lock().unwrap_or_else(PoisonError::into_inner) = Some(lire("_ssh.pub"));
}

fn effaces(s: &Arc<Scenario>) -> usize {
    s.effaces.lock().unwrap_or_else(PoisonError::into_inner).len()
}

fn remplir_le_serveur(f: &FenetrePlisur, s: &Serveur, empreinte: &str) {
    ecrire(f, "Adresse du serveur", &s.hote);
    ecrire(f, "Port du serveur", &s.port.to_string());
    ecrire(f, "Votre compte sur le serveur", "bureau");
    ecrire(f, "Empreinte de la clé du serveur", empreinte);
}

#[test]
fn de_l_installation_au_premier_fichier_sans_terminal() {
    i_slint_backend_testing::init_integration_test_with_system_time();
    let t = tempfile::tempdir().unwrap();
    let dossier = |nom: &str| {
        let d = t.path().join(nom);
        std::fs::create_dir(&d).unwrap();
        d
    };
    let (poste, usb) = (t.path().join("poste"), dossier("usb"));

    // 1. Identité, puis copie du kit enregistrée, vérifiée ; l'original effacé.
    let f = ouvrir(&poste);
    ecrire(&f, "Votre nom", "Bureau");
    reussi(&f, "Créer mon identité");
    assert_eq!(f.get_page(), 3, "l'étape du kit s'ouvre");
    ecrire(&f, "Dossier où enregistrer une copie lisible du kit", &usb.display().to_string());
    reussi(&f, "Enregistrer une copie lisible du kit");
    let kit = usb.join(plisur_client::kit::FICHIER);
    assert_eq!(f.get_kit_a_verifier().as_str(), kit.display().to_string());
    reussi(&f, "Vérifier que ce kit est bien le vôtre");
    reussi(&f, "Effacer le kit de ce poste");

    // 1 bis. Sans serveur, tout de suite : deux fichiers lâchés ensemble sur l'accueil entrent au coffre.
    presser(&f, "Mise en route terminée");
    for n in ["contrat.txt", "photo été.txt"] {
        std::fs::write(t.path().join(n), n).unwrap();
        plisur_interface::fichier_depose(&f, &t.path().join(n));
    }
    assert_eq!(f.get_page(), 1, "Mon coffre s'ouvre");
    attendre(&f, "ranger", |f| slint::Model::row_count(&f.get_coffre()) == 2 && !f.get_en_cours());
    assert!(f.get_message().starts_with("2 fichiers sont au coffre"), "{}", f.get_message());
    element(&f, "photo été.txt, rangé le ");
    assert!(poste.join("coffre").join("chiffre").is_dir());
    presser(&f, "Revenir à l'accueil");

    // 2. Les deux fichiers pour l'administrateur.
    presser(&f, "Échanger. Envoyer des fichiers");
    presser(&f, "J'ai ces renseignements");
    assert_eq!(f.get_onglet(), 5, "l'étape du serveur s'ouvre");
    ecrire(&f, "Dossier où écrire vos deux fichiers", &usb.display().to_string());
    reussi(&f, "Enregistrer mes clés publiques");

    // 3. Le serveur. Le fichier qui attend a été chiffré par lui, avec les clés remises.
    let carte = Identite::lire(&poste).unwrap().carte().unwrap();
    let contenu = "Relevé de décembre\n".as_bytes();
    let (serveur, scenario) = lancer(Scenario {
        dossiers: BTreeMap::from([("/recus".to_owned(), depot(1, "releve.pdf", contenu, &carte))]),
        cle_autorisee: std::sync::Mutex::new(Some(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFhmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZm autre".to_owned(),
        )),
        ..Scenario::default()
    });
    let fausse = format!("SHA256:{}", "A".repeat(43));
    remplir_le_serveur(&f, &serveur, &fausse);
    let m = refuse(&f, "Essayer la connexion");
    assert!(m.contains("CLÉ D'HÔTE INATTENDUE") && m.contains(&fausse), "{m}");
    assert!(!poste.join("serveur.txt").exists(), "un essai n'enregistre rien");
    assert_eq!(f.get_serveur_empreinte().as_str(), fausse, "l'empreinte vue n'est jamais reprise d'elle-même");
    ecrire(&f, "Empreinte de la clé du serveur", &serveur.empreinte);
    let m = refuse(&f, "Essayer la connexion");
    assert!(m.contains("l'administrateur doit l'enregistrer"), "{m}");
    enregistrer_le_compte(&usb, &carte, &scenario);
    let m = reussi(&f, "Essayer la connexion");
    assert!(m.contains("accepte votre compte") && m.contains("Enregistrez ce serveur"), "{m}");
    reussi(&f, "Enregistrer ce serveur");
    assert_eq!(f.get_etape(), 0, "mise en route finie");
    assert!(!reussi(&f, "Essayer la connexion").contains("Enregistrez ce serveur"));

    // 4. Le premier fichier.
    f.set_onglet(1);
    let m = reussi(&f, "Relever maintenant");
    assert!(m.starts_with("1 fichier(s) ouvert(s)"), "{m}");
    element(&f, "releve.pdf, de compte dupont");
    assert_eq!(std::fs::read(plisur_interface::dossier_recus(&poste).join("releve.pdf")).unwrap(), contenu);
    assert_eq!(effaces(&scenario), 2, "le dépôt et son manifeste, effacés du serveur une fois ouverts");
    drop(f);

    // 5. Le poste est perdu : un autre, une identité neuve, de nouvelles clés, et le kit gardé sur la clé USB.
    let (neuf, usb2) = (t.path().join("neuf"), dossier("usb2"));
    let f = ouvrir(&neuf);
    ecrire(&f, "Votre nom", "Bureau");
    reussi(&f, "Créer mon identité");
    // Le coffre de l'ancien poste, repris avec le même kit.
    f.invoke_aller(1);
    presser(&f, "Reprendre un ancien coffre");
    ecrire(&f, "Dossier de l'ancien coffre", &poste.join("coffre").display().to_string());
    ecrire(&f, "Copie du kit de récupération de l'ancien", &kit.display().to_string());
    let m = reussi(&f, "Reprendre les fichiers de l'ancien coffre");
    assert!(m.starts_with("2 fichier(s) repris"), "{m}");
    element(&f, "contrat.txt, rangé le ");
    f.invoke_aller(2);
    presser(&f, "J'ai ces renseignements");
    f.set_onglet(5);
    ecrire(&f, "Dossier où écrire vos deux fichiers", &usb2.display().to_string());
    reussi(&f, "Enregistrer mes clés publiques");
    let attendait = "Envoyé avant la perte\n".as_bytes();
    let (serveur, scenario) = lancer(Scenario {
        dossiers: BTreeMap::from([("/recus".to_owned(), depot(2, "contrat.pdf", attendait, &carte))]),
        ..Scenario::default()
    });
    enregistrer_le_compte(&usb2, &Identite::lire(&neuf).unwrap().carte().unwrap(), &scenario);
    remplir_le_serveur(&f, &serveur, &serveur.empreinte);
    reussi(&f, "Enregistrer ce serveur");
    f.set_onglet(1);
    let m = reussi(&f, "Relever maintenant");
    assert!(m.contains("pas chiffré pour vous") && effaces(&scenario) == 0, "sans le kit, rien ne s'ouvre : {m}");
    reussi(&f, "Relever avec un kit de récupération");
    ecrire(&f, "Chemin du kit de récupération", &kit.display().to_string());
    let m = reussi(&f, "Relever et rouvrir avec ce kit");
    assert!(m.starts_with("1 fichier(s) ouvert(s)") && !f.get_reception_kit_ouverte(), "{m}");
    assert_eq!(std::fs::read(plisur_interface::dossier_recus(&neuf).join("contrat.pdf")).unwrap(), attendait);
}
