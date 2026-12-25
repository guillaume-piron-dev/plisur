//! Tests d'écran (backend de test de Slint, sans fenêtre ni pilote graphique) : ce que voit et peut faire
//! l'utilisateur, et ce que lit un lecteur d'écran. Ils tournent sur les trois systèmes, dans l'intégration continue.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use plisur_client::accuses::Remise;
use plisur_client::envoi::Resume;
use plisur_client::historique::Recu;
use plisur_interface::{AccuseVu, ContactVu, FenetrePlisur, Vue, montrer};
use slint::ComponentHandle as _;

thread_local! {
    /// La plateforme de test de Slint s'installe une fois par fil (chaque test a le sien).
    static PRETE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const BANDEAU: &str = "Reçu sans protection post-quantique : ";

fn fenetre(v: &Vue) -> FenetrePlisur {
    if !PRETE.replace(true) {
        i_slint_backend_testing::init_no_event_loop();
    }
    let f = FenetrePlisur::new().unwrap();
    // Une vraie taille : les listes ne créent que les lignes qu'elles montrent.
    f.window().set_size(slint::LogicalSize::new(920.0, 620.0));
    montrer(&f, v);
    // Les onglets d'Échanger ; l'accueil et Mon coffre ont leurs propres essais.
    f.set_page(2);
    f
}

/// Assez haute pour que le bas d'un onglet qui défile soit à l'écran.
fn agrandir(f: &FenetrePlisur) {
    f.window().set_size(slint::LogicalSize::new(1000.0, 2000.0));
}

fn prete() -> Vue {
    Vue {
        nom: Some("Alice".into()),
        empreinte: "12345 67890 12345 67890 12345 67890".into(),
        serveur: "plisur.exemple.fr:22, compte alice".into(),
        verifies: vec!["Bob".into(), "Cabinet Martin".into()],
        a_verifier: 1,
        contacts: vec![
            ContactVu { nom: "Bob".into(), verifie: true, cle_changee: false },
            ContactVu { nom: "Cabinet Martin".into(), verifie: true, cle_changee: false },
            ContactVu { nom: "Carole".into(), verifie: false, cle_changee: false },
        ],
        cle_accuses: true,
        kit_verifie_le: Some(1_798_000_000),
        ..Vue::default()
    }
}

fn recu(i: u64, mode_a: bool, classique: bool) -> Recu {
    Recu {
        le: 1_798_000_000 + i,
        chemin: PathBuf::from(format!("recu_{i}.pdf")),
        de: "Cabinet Martin".into(),
        taille: 1000 * i,
        envoi: format!("{i:032x}"),
        mode_a,
        classique,
        envoye_le: (i == 2).then_some(1_790_000_000),
    }
}

fn accuse(i: u64, classique: bool) -> AccuseVu {
    AccuseVu {
        envoi: format!("{i:032x}"),
        fichier: format!("envoi_{i}.pdf"),
        destinataire: "cabinet".into(),
        deposes: 3,
        remis: if i.is_multiple_of(2) { 3 } else { 1 },
        classique,
        remise: if i.is_multiple_of(2) { Remise::Complete } else { Remise::EnAttente },
    }
}

fn envoi(i: u64, termine: bool) -> Resume {
    Resume {
        id: format!("{i:032x}"),
        pour: "Cabinet Martin".into(),
        nom: format!("envoi_{i}.pdf"),
        taille: 2048 * i,
        cree_le: 1_798_000_000 + i,
        deposes: if termine { 3 } else { 1 },
        morceaux: 3,
        termine,
        compte: (i != 5).then(|| "morel".to_owned()),
    }
}

/// Tout ce qu'un écran peut montrer à la fois.
fn pleine() -> Vue {
    Vue {
        recus: vec![recu(1, false, false), recu(2, true, true), recu(3, false, true)],
        recus_illisibles: 1,
        ouverts: BTreeSet::from([format!("{:032x}", 1)]),
        accuses: vec![accuse(1, false), accuse(2, true)],
        // Du plus récent au plus ancien : coupé, remis (accusé 2 : 3 sur 3), déposé (accusé 1 : 1 sur 3), sans accusé.
        envois: vec![envoi(4, false), envoi(2, true), envoi(1, true), envoi(3, true)],
        envois_illisibles: 1,
        kit_sur_le_poste: Some(PathBuf::from("/home/alice/.plisur/kit_de_recuperation.txt")),
        dossier_recus: PathBuf::from("/home/alice/Documents/Plisur - reçus"),
        ..prete()
    }
}

// `from_root` cherche déjà parmi tous les descendants : un second `match_descendants` trouverait chaque élément une
// fois par ancêtre.

/// Les éléments sur lesquels on agit.
fn actionnables(f: &FenetrePlisur) -> Vec<ElementHandle> {
    ElementQuery::from_root(f)
        .match_predicate(|e| {
            matches!(
                e.accessible_role(),
                Some(
                    AccessibleRole::Button
                        | AccessibleRole::Checkbox
                        | AccessibleRole::Combobox
                        | AccessibleRole::Slider
                        | AccessibleRole::Spinbox
                        | AccessibleRole::Tab
                        | AccessibleRole::TextInput
                        | AccessibleRole::Switch
                        | AccessibleRole::RadioButton
                        | AccessibleRole::ListItem
                )
            )
        })
        .find_all()
}

fn libelles(f: &FenetrePlisur, debut: &str) -> Vec<String> {
    let debut = debut.to_owned();
    ElementQuery::from_root(f)
        .match_predicate(move |e| e.accessible_label().is_some_and(|l| l.starts_with(debut.as_str())))
        .find_all()
        .into_iter()
        .filter_map(|e| e.accessible_label().map(|l| l.to_string()))
        .collect()
}

fn par_libelle(f: &FenetrePlisur, cherche: &str) -> ElementHandle {
    let debut = cherche.to_owned();
    ElementQuery::from_root(f)
        .match_predicate(move |e| e.accessible_label().is_some_and(|l| l.starts_with(debut.as_str())))
        .find_first()
        .unwrap_or_else(|| panic!("aucun élément dont le libellé commence ainsi : {cherche}"))
}

fn sans_libelle(f: &FenetrePlisur, quoi: &str) {
    let elements = actionnables(f);
    assert!(!elements.is_empty(), "{quoi}");
    for e in elements {
        let libelle = e.accessible_label().unwrap_or_default();
        assert!(!libelle.trim().is_empty(), "élément {:?} sans libellé accessible ({quoi})", e.accessible_role());
    }
}

#[test]
fn chaque_element_actionnable_a_un_libelle_accessible() {
    let sans_identite = Vue::default();
    let sans_serveur = Vue { serveur: String::new(), ..prete() };
    let sans_contact = Vue { verifies: Vec::new(), contacts: Vec::new(), ..prete() };
    for (n, v) in [sans_identite, sans_serveur, sans_contact, prete(), pleine()].into_iter().enumerate() {
        let f = fenetre(&v);
        f.set_en_cours(v.envois.iter().any(|e| !e.termine));
        for onglet in 0..9 {
            // Les six onglets d'Échanger, puis l'accueil, Mon coffre et la clé.
            f.set_page([2, 2, 2, 2, 2, 2, 0, 1, 3][onglet]);
            f.set_onglet(i32::try_from(onglet.min(5)).unwrap());
            sans_libelle(&f, &format!("vue {n}, onglet {onglet}"));
            // Avec une ligne choisie : le détail apparaît, et ses commandes doivent être nommées aussi, champ de copie
            // ouvert compris.
            f.invoke_coffre_viser(0, 3);
            f.set_reprise_ouverte(true);
            f.set_recu_choisi(0);
            f.set_envoi_choisi(0);
            f.set_contact_detail(2);
            f.set_enregistrement_ouvert(true);
            f.set_reception_kit_ouverte(true);
            f.set_export_ouvert(true);
            f.set_rangement_ouvert(true);
            sans_libelle(&f, &format!("vue {n}, onglet {onglet}, détail"));
            f.set_reception_kit_ouverte(false);
            f.set_export_ouvert(false);
            f.set_rangement_ouvert(false);
            f.set_recu_choisi(-1);
            f.set_envoi_choisi(-1);
            f.set_contact_detail(-1);
            f.set_enregistrement_ouvert(false);
        }
    }
}

#[test]
fn les_onglets_sont_nommes() {
    let f = fenetre(&prete());
    for titre in ["Envoyer", "Reçus", "Envoyés", "Accusés", "Contacts", "Serveur"] {
        par_libelle(&f, titre);
    }
}

#[test]
fn recus_en_tableau_nouveau_ou_ouvert_et_compte_des_nouveaux() {
    let f = fenetre(&pleine());
    // Deux nouveaux (recu_2, recu_3) : l'onglet les compte.
    par_libelle(&f, "Reçus (2)");
    f.set_onglet(1);
    par_libelle(&f, "recu_3.pdf, de Cabinet Martin, reçu le ");
    // Les lignes du tableau (les textes seuls, et ceux des autres onglets, n'ont pas « , de »).
    let lignes: Vec<String> = libelles(&f, "recu_").into_iter().filter(|l| l.contains(", de ")).collect();
    assert_eq!(lignes.len(), 3, "{lignes:?}");
    assert!(lignes.iter().any(|l| l.starts_with("recu_3.pdf") && l.contains(", Nouveau")), "{lignes:?}");
    assert!(lignes.iter().any(|l| l.starts_with("recu_1.pdf") && l.ends_with(", Ouvert")), "{lignes:?}");
    // Heure du poste, sans « UTC ».
    assert!(lignes.iter().all(|l| l.contains(" h ") && !l.contains("UTC")), "{lignes:?}");
    // Tout ouvert : l'onglet ne compte plus rien.
    let tout = (1..=3).map(|i| format!("{i:032x}")).collect();
    montrer(&f, &Vue { ouverts: tout, ..pleine() });
    assert!(libelles(&f, "Reçus (").is_empty());
    par_libelle(&f, "Reçus");
}

#[test]
fn recu_choisi_s_ouvre_s_affiche_ou_s_enregistre_ailleurs() {
    let programme = Recu { chemin: PathBuf::from("mise_a_jour.exe"), ..recu(9, false, false) };
    let f = fenetre(&Vue { recus: vec![recu(1, false, false), programme], ..pleine() });
    f.set_onglet(1);
    f.set_recu_choisi(1);
    assert_eq!(par_libelle(&f, "Ouvrir le fichier avec son programme habituel").accessible_enabled(), Some(true));
    assert!(libelles(&f, "Dossier où enregistrer la copie").is_empty(), "champ fermé au départ");
    par_libelle(&f, "Enregistrer une copie déchiffrée dans un autre dossier").invoke_accessible_default_action();
    assert!(f.get_enregistrement_ouvert());
    assert_eq!(f.get_destination().as_str(), "/home/alice/Documents", "dossier proposé d'office");
    let ici = par_libelle(&f, "Enregistrer la copie dans ce dossier");
    assert_eq!(ici.accessible_enabled(), Some(true));
    par_libelle(&f, "Dossier où enregistrer la copie").set_accessible_value("");
    assert_eq!(ici.accessible_enabled(), Some(false), "pas sans dossier");
    par_libelle(&f, "Annuler l'enregistrement").invoke_accessible_default_action();
    assert!(!f.get_enregistrement_ouvert());
    // Un programme reçu ne s'ouvre pas d'un clic, et l'écran dit pourquoi.
    f.set_recu_choisi(0);
    assert_eq!(par_libelle(&f, "Ouvrir le fichier avec son programme habituel").accessible_enabled(), Some(false));
    par_libelle(&f, "Ce type de fichier peut lancer un programme");
    assert_eq!(par_libelle(&f, "Afficher le fichier dans son dossier").accessible_enabled(), Some(true));
    f.set_en_cours(true);
    assert_eq!(par_libelle(&f, "Afficher le fichier dans son dossier").accessible_enabled(), Some(false));
}

#[test]
fn envoyes_disent_coupe_depose_ou_remis() {
    let f = fenetre(&pleine());
    f.set_onglet(2);
    par_libelle(&f, "1 état(s) d'envoi illisible(s)");
    let lignes = |f: &FenetrePlisur, debut: &str| -> Vec<String> {
        libelles(f, debut).into_iter().filter(|l| l.contains(", à ")).collect()
    };
    let l = lignes(&f, "envoi_");
    assert_eq!(l.len(), 4, "{l:?}");
    assert!(
        l[0].starts_with("envoi_4.pdf, à Cabinet Martin, envoyé le ") && l[0].contains("Coupé : 1 morceau(x) sur 3"),
        "{l:?}"
    );
    assert!(l[1].starts_with("envoi_2.pdf") && l[1].ends_with("Remis à cabinet : accusés signés vérifiés."), "{l:?}");
    assert!(l[2].starts_with("envoi_1.pdf") && l[2].contains("Déposé ; 1 dépôt(s) sur 3 remis"), "{l:?}");
    assert!(l[3].starts_with("envoi_3.pdf") && l[3].contains("« Relever les accusés »"), "{l:?}");
    let liste = par_libelle(&f, "Fichiers envoyés : flèches haut et bas");
    liste.invoke_accessible_increment_action();
    liste.invoke_accessible_increment_action();
    assert_eq!(f.get_envoi_choisi(), 1);
    // Sans la clé du facteur, l'écran ne promet pas de preuve.
    montrer(&f, &Vue { cle_accuses: false, accuses: Vec::new(), ..pleine() });
    let l = lignes(&f, "envoi_2.pdf");
    assert!(l.len() == 1 && l[0].contains("Sans la clé du facteur"), "{l:?}");
    // Rien d'envoyé.
    montrer(&f, &Vue { envois: Vec::new(), envois_illisibles: 0, ..pleine() });
    par_libelle(&f, "Aucun envoi depuis ce poste");
}

/// Chaque envoi coupé se reprend vers son compte, ou s'abandonne après confirmation (relecture du 24/12, point 9 : un
/// seul bouton reprenait un envoi au hasard, vers le compte saisi à cet instant).
#[test]
fn envoi_coupe_repris_ou_abandonne_depuis_sa_ligne() {
    let f = fenetre(&Vue { envois: vec![envoi(2, true), envoi(4, false), envoi(5, false)], ..pleine() });
    let faits = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (r, a) = (faits.clone(), faits.clone());
    f.on_reprendre(move |id, compte| r.borrow_mut().push(format!("reprendre {id} {compte}")));
    f.on_abandonner(move |id| a.borrow_mut().push(format!("abandonner {id}")));
    // Depuis Envoyer, le bouton mène à la ligne du premier envoi coupé.
    par_libelle(&f, "Voir l'envoi coupé dans l'onglet Envoyés").invoke_accessible_default_action();
    assert_eq!((f.get_onglet(), f.get_envoi_choisi()), (2, 1));
    par_libelle(&f, "Reprendre l'envoi coupé envoi_4.pdf").invoke_accessible_default_action();
    // Compte inconnu (envoi d'avant) : à saisir.
    f.set_envoi_choisi(2);
    let reprendre = par_libelle(&f, "Reprendre l'envoi coupé envoi_5.pdf");
    assert_eq!(reprendre.accessible_enabled(), Some(false));
    par_libelle(&f, "Compte du destinataire sur le serveur, pour reprendre").set_accessible_value("dupont");
    par_libelle(&f, "Reprendre l'envoi coupé envoi_5.pdf").invoke_accessible_default_action();
    // Abandonner demande une confirmation.
    par_libelle(&f, "Abandonner l'envoi coupé envoi_5.pdf").invoke_accessible_default_action();
    assert_eq!(faits.borrow().len(), 2, "rien n'est abandonné sans confirmation");
    par_libelle(&f, "Oui, abandonner l'envoi coupé envoi_5.pdf").invoke_accessible_default_action();
    let attendu = [
        format!("reprendre {:032x} morel", 4),
        format!("reprendre {:032x} dupont", 5),
        format!("abandonner {:032x}", 5),
    ];
    assert_eq!(*faits.borrow(), attendu);
    // Un envoi terminé n'a ni l'un ni l'autre.
    f.set_envoi_choisi(0);
    assert!(libelles(&f, "Reprendre l'envoi coupé").is_empty() && libelles(&f, "Abandonner").is_empty());
}

#[test]
fn cle_et_recuperation_disent_la_protection_et_le_kit() {
    let f = fenetre(&Vue { cles_protegees: true, kit_verifie_le: None, ..pleine() });
    f.set_page(3);
    agrandir(&f);
    par_libelle(&f, "Votre clé ne quitte jamais ce poste");
    par_libelle(&f, "Clés protégées par Windows (DPAPI)");
    par_libelle(&f, "Le kit est encore sur ce poste : Branchez une clé USB");
    // Une copie lisible va où l'utilisateur le dit ; l'original ne s'efface qu'une fois une copie vérifiée.
    let enregistrer = par_libelle(&f, "Enregistrer une copie lisible du kit");
    assert_eq!(enregistrer.accessible_enabled(), Some(false), "pas sans dossier");
    par_libelle(&f, "Dossier où enregistrer une copie lisible du kit").set_accessible_value("/media/cle");
    assert_eq!(enregistrer.accessible_enabled(), Some(true));
    // Rien de plus à l'écran tant que cela ne sert à rien : ni effacer, ni vérifier.
    par_libelle(&f, "Choisir la clé USB");
    assert!(libelles(&f, "Effacer le kit").is_empty() && libelles(&f, "Vérifier que ce kit").is_empty());
    montrer(&f, &Vue { kit_sur_le_poste: None, kit_verifie_le: None, ..pleine() });
    let verifier = par_libelle(&f, "Vérifier que ce kit est bien le vôtre");
    assert_eq!(verifier.accessible_enabled(), Some(false), "pas sans fichier");
    par_libelle(&f, "Chemin de votre copie du kit").set_accessible_value("/media/cle/kit.txt");
    assert_eq!(verifier.accessible_enabled(), Some(true));
    // Kit rangé ailleurs : plus d'avis, et l'écran le dit.
    montrer(&f, &Vue { kit_sur_le_poste: None, kit_verifie_le: None, ..pleine() });
    assert!(libelles(&f, "Le kit est encore sur ce poste").is_empty());
    par_libelle(&f, "Le fichier du kit n'est plus sur ce poste");
    // Tant qu'aucune copie n'a été vérifiée, l'écran le dit (relecture du 24/12, point 5).
    par_libelle(&f, "Aucune copie du kit n'a été vérifiée depuis ce poste");
    montrer(&f, &Vue { kit_sur_le_poste: None, kit_verifie_le: Some(1_798_000_000), ..pleine() });
    assert!(libelles(&f, "Aucune copie du kit").is_empty());
    par_libelle(&f, "Copie du kit vérifiée le ");
}

#[test]
fn chaque_recu_marque_a_son_bandeau_dans_la_liste_et_le_detail() {
    let f = fenetre(&Vue { accuses: Vec::new(), ..pleine() });
    f.set_onglet(1);
    // Le plus récent en haut : recu_3 (D9, client), recu_2 (D9, sans le client), recu_1.
    let liste = libelles(&f, BANDEAU);
    assert_eq!(liste.len(), 2, "{liste:?}");
    assert!(liste.iter().any(|l| l.starts_with(&format!("{BANDEAU}recu_3.pdf"))), "{liste:?}");
    assert!(liste.iter().any(|l| l.starts_with(&format!("{BANDEAU}recu_2.pdf"))), "{liste:?}");
    assert!(!liste.iter().any(|l| l.contains("recu_1.pdf")), "{liste:?}");

    // Détail d'un reçu marqué : un bandeau de plus, avec ce que ça veut dire et quoi faire.
    f.set_recu_choisi(1);
    let avec_detail = libelles(&f, BANDEAU);
    assert_eq!(avec_detail.len(), 3, "{avec_detail:?}");
    par_libelle(&f, &format!("{BANDEAU}recu_2.pdf. Arrivé par une connexion SANS protection post-quantique"));
    assert!(avec_detail.iter().any(|l| l.contains("demandez à l'expéditeur un client à jour")), "{avec_detail:?}");
    f.set_recu_choisi(0);
    par_libelle(&f, &format!("{BANDEAU}recu_3.pdf. Une partie est arrivée"));

    // Détail d'un reçu ordinaire : pas de bandeau de détail.
    f.set_recu_choisi(2);
    assert_eq!(libelles(&f, BANDEAU).len(), 2);
    par_libelle(&f, "Signature de l'expéditeur vérifiée.");
    assert!(libelles(&f, "Envoyé le : ").is_empty(), "un reçu d'avant ne dit pas quand il a été envoyé");
    // Envoyé longtemps avant d'être reçu : la date et l'avertissement sont dans le détail (relecture du 23/12, M1).
    f.set_recu_choisi(1);
    par_libelle(&f, "Envoyé le : ");
    par_libelle(&f, "Envoyé 92 jours avant d'être ouvert");
}

#[test]
fn chaque_envoi_marque_a_son_bandeau_dans_les_accuses() {
    let f = fenetre(&Vue { recus: Vec::new(), ..pleine() });
    f.set_onglet(3);
    let b = libelles(&f, BANDEAU);
    assert_eq!(b.len(), 1, "{b:?}");
    assert!(b[0].starts_with(&format!("{BANDEAU}envoi_2.pdf. Une partie a voyagé par la dérogation D9")), "{b:?}");
    par_libelle(&f, "Remis à cabinet : 3 dépôt(s) sur 3");
    par_libelle(&f, "En attente : 1 dépôt(s) sur 3 remis");
}

/// Des accusés qui ne se lisent pas : l'écran le dit, au lieu d'un onglet vide (relecture du 24/12, point 2).
#[test]
fn accuses_illisibles_dits_a_l_ecran() {
    let t = tempfile::tempdir().unwrap();
    let alice = t.path().join("alice");
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    std::fs::write(alice.join(plisur_client::accuses::FICHIER_CLES), "pas une clé\n").unwrap();
    let v = plisur_interface::vue(&alice).unwrap();
    assert!(!v.accuses_illisibles.is_empty() && !v.cle_accuses);
    let f = fenetre(&v);
    f.set_onglet(3);
    par_libelle(&f, "Vos accusés ne se lisent pas : ");
    assert!(
        libelles(&f, "Aucun accusé pour l'instant").is_empty() && libelles(&f, "Clé du facteur absente").is_empty()
    );
}

/// Tous les morceaux partis ont leur accusé, mais l'envoi est coupé : jamais « Remis » (relecture du 24/12, point 1).
#[test]
fn envoi_coupe_jamais_remis_dans_les_accuses() {
    let coupe = AccuseVu { remis: 2, deposes: 2, remise: Remise::Coupe, ..accuse(4, false) };
    let f = fenetre(&Vue { accuses: vec![coupe], ..pleine() });
    f.set_onglet(3);
    par_libelle(&f, "Coupé : 2 dépôt(s) sur 2 remis, mais l'envoi n'est pas complet");
    assert!(libelles(&f, "Remis à").is_empty());
}

#[test]
fn accuses_sans_cle_du_facteur_disent_quoi_faire() {
    let f = fenetre(&Vue { cle_accuses: false, ..pleine() });
    f.set_onglet(3);
    par_libelle(&f, "Clé du facteur absente");
    assert_eq!(par_libelle(&f, "Relever les accusés").accessible_enabled(), Some(false));
    assert_eq!(par_libelle(&f, "Exporter les accusés signés").accessible_enabled(), Some(false));
}

#[test]
fn export_des_accuses_dans_un_dossier_choisi() {
    let f = fenetre(&pleine());
    f.set_onglet(3);
    let exporter = par_libelle(&f, "Exporter les accusés signés");
    assert_eq!(exporter.accessible_enabled(), Some(true));
    exporter.invoke_accessible_default_action();
    assert!(f.get_export_ouvert());
    assert_eq!(f.get_export_vers().as_str(), "/home/alice/Documents", "dossier proposé d'office");
    par_libelle(&f, "L'export contient les accusés signés");
    let ici = par_libelle(&f, "Exporter les accusés dans ce dossier");
    assert_eq!(ici.accessible_enabled(), Some(true));
    let dossier = tempfile::tempdir().unwrap();
    plisur_interface::fichier_depose(&f, dossier.path());
    assert_eq!((f.get_onglet(), f.get_export_vers().as_str()), (3, dossier.path().display().to_string().as_str()));
    par_libelle(&f, "Annuler l'export des accusés").invoke_accessible_default_action();
    assert!(!f.get_export_ouvert());
    // Ranger : un seul des deux champs ouvert à la fois, et l'avertissement qui va avec.
    par_libelle(&f, "Ranger les accusés : retirer du poste").invoke_accessible_default_action();
    assert!(f.get_rangement_ouvert() && !f.get_export_ouvert());
    par_libelle(&f, "Les accusés sont vos preuves");
    let ranger = par_libelle(&f, "Ranger : retirer du poste les accusés de ces envois remis");
    assert_eq!(ranger.accessible_enabled(), Some(true), "365 jours proposés");
    par_libelle(&f, "Nombre de jours depuis la remise").set_accessible_value("");
    assert_eq!(ranger.accessible_enabled(), Some(false));
    par_libelle(&f, "Annuler le rangement").invoke_accessible_default_action();
    assert!(!f.get_rangement_ouvert());
    // Rien à exporter ni à ranger : les boutons restent éteints.
    montrer(&f, &Vue { accuses: Vec::new(), ..pleine() });
    assert_eq!(par_libelle(&f, "Exporter les accusés signés").accessible_enabled(), Some(false));
    assert_eq!(par_libelle(&f, "Ranger les accusés : retirer du poste").accessible_enabled(), Some(false));
}

#[test]
fn contact_a_verifier_montre_le_numero_et_la_saisie() {
    let f = fenetre(&prete());
    f.set_onglet(4);
    par_libelle(&f, "Carole, À vérifier");
    par_libelle(&f, "Bob, Vérifié");
    f.set_contact_detail(2);
    f.set_numero_contact("11111 22222".into());
    par_libelle(&f, "11111 22222");
    let bouton = par_libelle(&f, "Marquer ce contact vérifié");
    assert_eq!(bouton.accessible_enabled(), Some(false), "pas sans numéro saisi");
    par_libelle(&f, "Numéro de sécurité lu par votre contact").set_accessible_value("11111 22222");
    assert_eq!(bouton.accessible_enabled(), Some(true));
    // Un contact vérifié n'a plus de saisie.
    f.set_contact_detail(0);
    assert!(libelles(&f, "Marquer ce contact vérifié").is_empty());
}

#[test]
fn envoyer_seulement_quand_tout_est_choisi() {
    let f = fenetre(&prete());
    let bouton = par_libelle(&f, "Envoyer :");
    assert_eq!(bouton.accessible_enabled(), Some(false), "ni compte ni fichier");
    par_libelle(&f, "Compte du destinataire").set_accessible_value("bob");
    assert_eq!(bouton.accessible_enabled(), Some(false), "pas encore de fichier");
    par_libelle(&f, "Chemin du fichier").set_accessible_value("/tmp/bilan.pdf");
    assert_eq!(bouton.accessible_enabled(), Some(true));
    assert_eq!(f.get_contact_choisi(), 0, "le premier contact vérifié est proposé");
    // Le contact encore à vérifier n'est pas proposé, et l'écran dit pourquoi.
    par_libelle(&f, "À vérifier avant de pouvoir leur envoyer : 1 contact(s).");
    // Pendant un envoi, rien ne se relance.
    f.set_en_cours(true);
    assert_eq!(bouton.accessible_enabled(), Some(false));
}

#[test]
fn sans_serveur_ni_contact_verifie_l_ecran_dit_quoi_faire() {
    let f = fenetre(&Vue { serveur: String::new(), verifies: Vec::new(), a_verifier: 2, ..prete() });
    par_libelle(&f, "Pour envoyer, il manque : un serveur enregistré");
    par_libelle(&f, "Aucun contact vérifié");
    assert_eq!(par_libelle(&f, "Envoyer :").accessible_enabled(), Some(false));
    f.set_onglet(1);
    assert_eq!(par_libelle(&f, "Relever maintenant").accessible_enabled(), Some(false));
}

/// Les deux fichiers du guide (§ 3), écrits de la fenêtre dans un dossier choisi, sans rien écraser.
#[test]
fn cles_pour_l_administrateur_enregistrees_de_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    let (alice, usb) = (t.path().join("alice"), t.path().join("usb"));
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    std::fs::create_dir(&usb).unwrap();
    let f = fenetre(&plisur_interface::vue(&alice).unwrap());
    plisur_interface::brancher(&f, &alice);
    f.set_onglet(5);
    let enregistrer = par_libelle(&f, "Enregistrer mes clés publiques");
    assert_eq!(enregistrer.accessible_enabled(), Some(true), "un dossier est proposé");
    par_libelle(&f, "Dossier où écrire vos deux fichiers").set_accessible_value("");
    assert_eq!(enregistrer.accessible_enabled(), Some(false));
    f.set_cles_vers(t.path().join("absent").display().to_string().into());
    enregistrer.invoke_accessible_default_action();
    assert!(f.get_message_erreur() && f.get_message().contains("un dossier existant est attendu"));
    plisur_interface::fichier_depose(&f, &usb);
    assert_eq!((f.get_onglet(), f.get_cles_vers().as_str()), (5, usb.display().to_string().as_str()));
    for _ in 0..2 {
        enregistrer.invoke_accessible_default_action();
        assert!(!f.get_message_erreur(), "{}", f.get_message());
    }
    let mut noms: Vec<_> =
        std::fs::read_dir(&usb).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    noms.sort();
    assert_eq!(noms, ["Alice_age (2).pub", "Alice_age.pub", "Alice_ssh (2).pub", "Alice_ssh.pub"]);
}

/// La clé du facteur et une ancienne, chargées de la fenêtre ; un autre fichier est refusé.
#[test]
fn cle_des_accuses_ajoutee_de_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    let alice = t.path().join("alice");
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    // Deux clés publiques d'essai (Ed25519 seule, l'ancien format) : le point de base de la courbe, et son opposé.
    let cles = ["WGZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmY", "WGZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZmZuY"];
    let cle = |i: usize| format!("plisur-accuses-ed25519:{}", cles[i]);
    let (neuve, ancienne) = (t.path().join("cle_accuses.pub"), t.path().join("retiree_1.pub"));
    std::fs::write(&neuve, format!("{}\n", cle(0))).unwrap();
    std::fs::write(&ancienne, format!("{}\nretiree_apres_maillon: 12\nretiree_le: 1798000000\n", cle(1))).unwrap();
    let f = fenetre(&plisur_interface::vue(&alice).unwrap());
    plisur_interface::brancher(&f, &alice);
    f.set_onglet(3);
    par_libelle(&f, "Clé du facteur absente : demandez-la à l'administrateur, puis ajoutez-la dans l'onglet Serveur");
    f.set_onglet(5);
    agrandir(&f);
    let ajouter = par_libelle(&f, "Ajouter cette clé des accusés");
    assert_eq!(ajouter.accessible_enabled(), Some(false));
    let kit = alice.join(plisur_client::kit::FICHIER);
    plisur_interface::fichier_depose(&f, &kit);
    ajouter.invoke_accessible_default_action();
    assert!(f.get_message_erreur() && !f.get_cle_accuses_presente(), "pas une clé des accusés");
    for fichier in [&neuve, &ancienne] {
        plisur_interface::fichier_depose(&f, fichier);
        assert_eq!(f.get_cle_accuses_a_ajouter().as_str(), fichier.display().to_string());
        ajouter.invoke_accessible_default_action();
        assert!(!f.get_message_erreur(), "{}", f.get_message());
        assert!(f.get_message().contains("de vive voix") && f.get_cle_accuses_a_ajouter().is_empty());
    }
    assert!(f.get_message().contains("maillon 12"), "{}", f.get_message());
    par_libelle(&f, &format!("Clé connue : {}", cle(0)));
    par_libelle(&f, &format!("Clé connue : {}, retirée après le maillon 12", cle(1)));
    f.set_onglet(3);
    assert!(libelles(&f, "Clé du facteur absente").is_empty());
}

/// Relever avec le kit d'un poste perdu : un champ qui s'ouvre et prend le focus ; un mauvais fichier se dit.
#[test]
fn relever_avec_un_kit_de_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    let f = fenetre(&prete());
    plisur_interface::brancher(&f, t.path());
    f.set_onglet(1);
    assert!(libelles(&f, "Chemin du kit de récupération").is_empty(), "champ fermé au départ");
    par_libelle(&f, "Relever avec un kit de récupération").invoke_accessible_default_action();
    slint::platform::update_timers_and_animations();
    let relever = par_libelle(&f, "Relever et rouvrir avec ce kit");
    assert_eq!(relever.accessible_enabled(), Some(false), "pas sans kit");
    taper(&f, "k");
    assert_eq!(f.get_kit_de_reception().as_str(), "k", "le champ a pris le focus");
    plisur_interface::fichier_depose(&f, std::path::Path::new("/media/cle/kit.txt"));
    assert_eq!((f.get_onglet(), f.get_kit_de_reception().as_str()), (1, "/media/cle/kit.txt"));
    assert_eq!(relever.accessible_enabled(), Some(true));
    par_libelle(&f, "Annuler la relève avec un kit").invoke_accessible_default_action();
    assert!(!f.get_reception_kit_ouverte());
    montrer(&f, &Vue { serveur: String::new(), ..prete() });
    assert_eq!(par_libelle(&f, "Relever avec un kit de récupération").accessible_enabled(), Some(false));
    let faux = t.path().join("note.txt");
    std::fs::write(&faux, "bonjour").unwrap();
    let e = plisur_interface::relever_recus_avec_kit(t.path(), &t.path().join("recus"), Some(&faux)).unwrap_err();
    assert!(e.to_string().contains("kit"), "{e}");
}

/// La mise en route : une étape à la fois, un bouton qui y mène et y met le focus, et plus rien une fois finie.
#[test]
fn mise_en_route_guidee_au_clavier() {
    let t = tempfile::tempdir().unwrap();
    let (alice, cle) = (t.path().join("alice"), t.path().join("cle"));
    std::fs::create_dir(&cle).unwrap();
    let f = fenetre(&plisur_interface::vue(&alice).unwrap());
    plisur_interface::brancher(&f, &alice);
    let respirer = || slint::platform::update_timers_and_animations();
    par_libelle(&f, "Mise en route, étape 1 sur 2");
    f.set_nom_nouvelle_identite("Alice".into());
    par_libelle(&f, "Créer mon identité").invoke_accessible_default_action();
    // L'identité créée, l'étape du kit s'ouvre, focus dans son premier champ : on tape sans rien chercher.
    for _ in 0..3 {
        let _ = par_libelle(&f, "Mise en route, étape 2 sur 2");
        respirer();
    }
    assert_eq!((f.get_page(), f.get_focus_voulu().as_str()), (3, ""));
    par_libelle(&f, "Identité créée.");
    assert!(libelles(&f, "Aller à cette étape").is_empty(), "on y est déjà");
    taper(&f, "x");
    assert_eq!(f.get_kit_vers().as_str(), "x", "le champ a pris le focus");
    // Ailleurs, le bouton ramène à l'étape ; « Plus tard » la cache.
    f.invoke_aller(1);
    par_libelle(&f, "Cacher la mise en route").invoke_accessible_default_action();
    assert!(libelles(&f, "Mise en route").is_empty());
    f.set_mise_en_route_cachee(false);
    par_libelle(&f, "Aller à cette étape").invoke_accessible_default_action();
    respirer();
    assert_eq!(f.get_page(), 3);
    f.set_kit_vers(cle.display().to_string().into());
    f.invoke_enregistrer_kit();
    // Sur le même disque que Plisur (cet essai), une copie n'est pas une sauvegarde : l'étape reste à faire.
    let e = par_libelle(&f, "Mise en route, étape 2 sur 2 : enregistrez une copie");
    assert_eq!(format!("{:?}", e.accessible_live_region()), "Some(Polite)", "l'étape s'annonce");
    assert!(f.get_message().contains("encore sur cet ordinateur"), "{}", f.get_message());
    f.invoke_verifier_kit();
    // Finie, sans qu'aucun serveur n'ait été demandé.
    assert!(f.get_etape() == 0 && libelles(&f, "Mise en route, étape").is_empty() && f.get_serveur().is_empty());
    par_libelle(&f, "Mise en route terminée").invoke_accessible_default_action();
    assert_eq!(f.get_page(), 0);
    // Le serveur ne se demande que dans Échanger, et « Je n'ai pas de serveur » mène au coffre.
    f.invoke_aller(2);
    par_libelle(&f, "Pour échanger, il faut un serveur");
    par_libelle(&f, "Son empreinte (SHA256:…) : la carte d'identité du serveur");
    assert!(libelles(&f, "Envoyer : chiffrer").is_empty(), "pas d'onglet que rien ne peut remplir");
    par_libelle(&f, "J'ai ces renseignements").invoke_accessible_default_action();
    respirer();
    assert_eq!(f.get_onglet(), 5);
    f.set_cles_vers("".into());
    taper(&f, "y");
    assert_eq!(f.get_cles_vers().as_str(), "y");
    f.set_onglet(0);
    par_libelle(&f, "Pour envoyer, il manque : un serveur enregistré ; un contact vérifié ;");
    par_libelle(&f, "Aller à l'onglet Serveur").invoke_accessible_default_action();
    par_libelle(&f, "Je n'ai pas de serveur").invoke_accessible_default_action();
    assert_eq!(f.get_page(), 1);
    let s = plisur_client::ssh::Serveur::nouveau("sftp.exemple.fr", 22, "alice", &format!("SHA256:{}", "A".repeat(43)));
    plisur_interface::choisir_serveur(&alice, &s.unwrap()).unwrap();
    montrer(&f, &plisur_interface::vue(&alice).unwrap());
    f.invoke_aller(2);
    assert!(libelles(&f, "Pour échanger, il faut").is_empty() && libelles(&f, "Je n'ai pas de serveur").is_empty());
}

/// L'accueil : deux usages au clavier comme à la souris ; un message ne suit pas l'utilisateur d'une page à l'autre.
#[test]
fn accueil_deux_usages_et_messages_a_leur_place() {
    use slint::platform::Key;
    let f = fenetre(&Vue { serveur: String::new(), ..prete() });
    f.invoke_aller(0);
    par_libelle(&f, "Échanger. Envoyer des fichiers");
    let coffre = par_libelle(&f, "Mon coffre. Garder des fichiers chiffrés sur cet ordinateur. Sans serveur");
    assert_eq!(coffre.accessible_role(), Some(AccessibleRole::Button));
    coffre.invoke_accessible_default_action();
    assert_eq!(f.get_page(), 1);
    par_libelle(&f, "Revenir à l'accueil").invoke_accessible_default_action();
    slint::platform::update_timers_and_animations();
    let _ = par_libelle(&f, "Échanger. Envoyer des fichiers");
    touche(&f, Key::Return);
    assert_eq!(f.get_page(), 1, "de retour à l'accueil, le focus est sur la première carte");
    f.set_message_erreur(true);
    f.set_message("introuvable : a.txt".into());
    f.set_message_lieu(f.get_lieu());
    par_libelle(&f, "introuvable");
    f.invoke_aller(2);
    assert!(libelles(&f, "introuvable").is_empty(), "dit dans Mon coffre, pas montré ailleurs");
}

/// Mon coffre de bout en bout, tel qu'un utilisateur sans serveur s'en sert : lâcher des fichiers, voir la liste, retirer
/// après confirmation. (Les actions longues ont leur essai dans `tests/parcours.rs`, avec la vraie boucle d'événements.)
#[test]
fn mon_coffre_liste_et_confirmation() {
    let t = tempfile::tempdir().unwrap();
    let poste = t.path().join("poste");
    plisur_client::identite::Identite::creer(&poste, "Zoé").unwrap();
    let fichiers: Vec<PathBuf> = ["a.txt", "b.txt"]
        .iter()
        .map(|n| {
            let f = t.path().join(n);
            std::fs::write(&f, n).unwrap();
            f
        })
        .collect();
    use plisur_interface::coffre_ecran as c;
    let (dit, lignes) = c::ranger_au_coffre(&poste, &fichiers, "", &mut |_, _| {}).unwrap();
    assert!(dit.starts_with("2 fichiers sont au coffre") && lignes.len() == 2, "{dit}");
    std::fs::write(&fichiers[0], "autre contenu").unwrap();
    let e = c::ranger_au_coffre(&poste, &[t.path().to_path_buf(), fichiers[0].clone()], "", &mut |_, _| {});
    let e = e.unwrap_err().to_string();
    assert!(e.contains("contient le coffre lui-même") && e.contains("« a (2).txt » est au coffre"), "{e}");
    let v = plisur_interface::vue(&poste).unwrap();
    assert_eq!((v.coffre.elements.len(), v.dossier_coffre.clone()), (3, poste.join("coffre")));
    let f = fenetre(&v);
    plisur_interface::brancher(&f, &poste);
    f.invoke_aller(1);
    let ligne = par_libelle(&f, "b.txt, rangé le ");
    assert_eq!((ligne.accessible_role(), ligne.accessible_item_count()), (Some(AccessibleRole::ListItem), Some(3)));
    ligne.invoke_accessible_default_action();
    par_libelle(&f, "Ouvrir une copie en clair de b.txt");
    par_libelle(&f, "Retirer b.txt du coffre").invoke_accessible_default_action();
    par_libelle(&f, "Garder au coffre").invoke_accessible_default_action();
    assert_eq!(plisur_interface::vue(&poste).unwrap().coffre.elements.len(), 3, "« Garder » ne retire rien");
    // Le bouton pressé a disparu : le focus revient à la ligne (NVDA, 25/12 : il tombait sur la fenêtre).
    let respirer = || {
        let _ = par_libelle(&f, "Mon coffre");
        slint::platform::update_timers_and_animations();
    };
    respirer();
    assert_eq!(f.get_coffre_focus(), f.get_coffre_choisi());
    par_libelle(&f, "Retirer b.txt du coffre").invoke_accessible_default_action();
    par_libelle(&f, "Effacer du coffre pour de bon").invoke_accessible_default_action();
    assert!(libelles(&f, "b.txt, rangé le").is_empty() && fichiers[1].exists(), "l'original reste");
    respirer();
    assert!(f.get_coffre_focus() >= 0, "le focus reste dans la liste");
    assert!(!f.get_message_erreur(), "{}", f.get_message());
}

/// Le fichier de connexion remplit l'onglet Serveur ; rien n'est enregistré avant que l'utilisateur ne le demande.
#[test]
fn fichier_de_connexion_glisse_sur_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    let poste = t.path().join("poste");
    plisur_client::identite::Identite::creer(&poste, "Zoé").unwrap();
    let empreinte = format!("SHA256:{}", "A".repeat(43));
    let fichier = t.path().join("connexion_cabinet.txt");
    let texte =
        format!("plisur-connexion v1\nhote: sftp.exemple.fr\nport: 2222\ncompte: cabinet\nempreinte: {empreinte}\n");
    std::fs::write(&fichier, &texte).unwrap();
    let f = fenetre(&plisur_interface::vue(&poste).unwrap());
    plisur_interface::brancher(&f, &poste);
    f.invoke_aller(2);
    par_libelle(&f, "Choisir le fichier de connexion remis par l'administrateur");
    plisur_interface::fichier_depose(&f, &fichier);
    assert_eq!((f.get_page(), f.get_onglet(), f.get_serveur_compte().as_str()), (2, 5, "cabinet"));
    assert!(f.get_message().contains("rien n'est encore enregistré") && !poste.join("serveur.txt").exists());
    let _ = par_libelle(&f, "Contacts");
    slint::platform::update_timers_and_animations();
    par_libelle(&f, "Empreinte de la clé du serveur"); // à comparer : visible sans faire défiler
    f.window().set_size(slint::LogicalSize::new(1100.0, 1400.0));
    par_libelle(&f, "Enregistrer ce serveur").invoke_accessible_default_action();
    assert_eq!(plisur_client::ssh::Serveur::lire(&poste).unwrap().empreinte, empreinte, "{}", f.get_message());
    // Abîmé en route : dit, et rien ne change.
    std::fs::write(&fichier, texte.replace("port: 2222", "port: x")).unwrap();
    plisur_interface::fichier_depose(&f, &fichier);
    assert!(f.get_message_erreur() && f.get_serveur_port().as_str() == "2222");
}

/// Le coffre se tient comme un explorateur : plusieurs fichiers d'un coup, dossiers, clavier, tri, aperçu.
#[test]
fn mon_coffre_comme_un_explorateur() {
    use slint::Model as _;
    use slint::platform::Key;
    let t = tempfile::tempdir().unwrap();
    let poste = t.path().join("poste");
    plisur_client::identite::Identite::creer(&poste, "Zoé").unwrap();
    let source = t.path().join("Factures");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("edf.txt"), "edf").unwrap();
    let mut sources = vec![source];
    for n in ["a.txt", "b.txt", "c.txt"] {
        std::fs::write(t.path().join(n), n.repeat(n.len())).unwrap();
        sources.push(t.path().join(n));
    }
    plisur_interface::coffre_ecran::ranger_au_coffre(&poste, &sources, "", &mut |_, _| {}).unwrap();
    let f = fenetre(&plisur_interface::vue(&poste).unwrap());
    plisur_interface::brancher(&f, &poste);
    f.invoke_aller(1);
    f.invoke_coffre_trier(0);
    let noms = || f.get_coffre().iter().map(|l| l.nom.to_string()).collect::<Vec<_>>();
    let choisis = || f.get_coffre().iter().filter(|l| l.choisi).map(|l| l.nom.to_string()).collect::<Vec<_>>();
    let respirer = || {
        let _ = par_libelle(&f, "Mon coffre");
        slint::platform::update_timers_and_animations();
    };
    assert_eq!(noms(), ["Factures", "a.txt", "b.txt", "c.txt"], "les dossiers d'abord");
    par_libelle(&f, "Dossier Factures, 1 fichier");
    // Clic, Maj+clic, Ctrl+clic, tout, rien.
    f.invoke_coffre_viser(1, 0);
    f.invoke_coffre_viser(3, 2);
    assert_eq!(choisis(), ["a.txt", "b.txt", "c.txt"]);
    f.invoke_coffre_viser(2, 1);
    assert_eq!(choisis(), ["a.txt", "c.txt"]);
    f.invoke_coffre_viser(3, 5);
    assert_eq!(choisis(), ["a.txt", "c.txt"], "un clic droit dans le lot le garde");
    f.invoke_coffre_viser(2, 5);
    assert_eq!(choisis(), ["b.txt"], "ailleurs, il le remplace");
    // Au clavier.
    f.set_focus_coffre_voulu(true);
    respirer();
    f.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: Key::Control.into() });
    taper(&f, "a");
    f.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: Key::Control.into() });
    assert_eq!(f.get_coffre_nb_choisis(), 4, "Ctrl+A");
    let dit = par_libelle(&f, "4 éléments choisis");
    assert_eq!(format!("{:?}", dit.accessible_live_region()), "Some(Polite)", "la sélection s'annonce");
    touche(&f, Key::Escape);
    assert_eq!(f.get_coffre_nb_choisis(), 0);
    // Un dossier neuf ; un nom refusé reste à l'écran.
    par_libelle(&f, "Créer un dossier ici").invoke_accessible_default_action();
    f.set_coffre_nom_saisi("factures".into());
    par_libelle(&f, "Créer le dossier").invoke_accessible_default_action();
    assert!(f.get_message_erreur() && f.get_coffre_saisie() == 1, "{}", f.get_message());
    f.set_coffre_nom_saisi("Privé".into());
    par_libelle(&f, "Créer le dossier").invoke_accessible_default_action();
    assert_eq!((choisis(), f.get_coffre_saisie()), (vec!["Privé".to_owned()], 0));
    // Deux fichiers lâchés sur lui, puis on y entre et on en remonte.
    f.invoke_coffre_viser(2, 0);
    f.invoke_coffre_viser(3, 2);
    f.invoke_coffre_deplacer("Privé".into());
    assert_eq!(noms(), ["Factures", "Privé", "c.txt"], "{}", f.get_message());
    f.invoke_coffre_viser(1, 0);
    respirer();
    touche(&f, Key::Return);
    assert_eq!((f.get_coffre_ou().as_str(), noms()), ("Privé", vec!["a.txt".to_owned(), "b.txt".to_owned()]));
    par_libelle(&f, "Dossier ouvert : Privé");
    // L'aperçu : du texte à sélectionner, rien en clair sur le disque.
    f.invoke_coffre_viser(0, 0);
    f.invoke_coffre_apercu();
    par_libelle(&f, "Texte de a.txt, à sélectionner");
    assert!(f.get_apercu_texte().starts_with("a.txta.txt") && f.get_copies_en_clair() == 0);
    par_libelle(&f, "Fermer l'aperçu").invoke_accessible_default_action();
    f.invoke_coffre_renommer();
    assert_eq!(f.get_coffre_nom_saisi().as_str(), "a.txt");
    f.set_coffre_nom_saisi("z.txt".into());
    par_libelle(&f, "Donner ce nom").invoke_accessible_default_action();
    assert_eq!((noms(), choisis()), (vec!["b.txt".to_owned(), "z.txt".to_owned()], vec!["z.txt".to_owned()]));
    par_libelle(&f, "Remonter au dossier parent").invoke_accessible_default_action();
    assert_eq!(choisis(), ["Privé"], "le dossier d'où l'on vient reste choisi");
    // Retirer tout d'un coup, dossiers compris, après une seule question qui le dit.
    f.invoke_coffre_viser(0, 3);
    par_libelle(&f, "Retirer 3 éléments du coffre").invoke_accessible_default_action();
    par_libelle(&f, "Effacer pour de bon 3 éléments, contenu des dossiers compris,");
    par_libelle(&f, "Effacer du coffre pour de bon").invoke_accessible_default_action();
    let c = plisur_interface::vue(&poste).unwrap().coffre;
    assert!(c.elements.is_empty() && c.dossiers.is_empty() && noms().is_empty());
    par_libelle(&f, "Glissez des fichiers ou des dossiers ici");
}

/// Choisir le serveur de la fenêtre : quatre champs, une faute dite en clair, rien d'enregistré tant qu'elle y est.
#[test]
fn serveur_choisi_de_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    plisur_client::identite::Identite::creer(t.path(), "Alice").unwrap();
    let f = fenetre(&plisur_interface::vue(t.path()).unwrap());
    plisur_interface::brancher(&f, t.path());
    f.set_onglet(5);
    agrandir(&f);
    let enregistrer = par_libelle(&f, "Enregistrer ce serveur");
    let essayer = par_libelle(&f, "Essayer la connexion");
    assert_eq!((enregistrer.accessible_enabled(), essayer.accessible_enabled()), (Some(false), Some(false)));
    let empreinte = format!("SHA256:{}", "A".repeat(43));
    let champ = |nom: &str, v: &str| par_libelle(&f, nom).set_accessible_value(v);
    champ("Adresse du serveur", " sftp.exemple.fr ");
    champ("Votre compte sur le serveur", "Alice");
    champ("Empreinte de la clé du serveur", &format!("256 {empreinte} root@sftp (ED25519)"));
    assert_eq!(enregistrer.accessible_enabled(), Some(true), "le port 22 est proposé");
    enregistrer.invoke_accessible_default_action();
    assert!(f.get_message_erreur() && f.get_message().contains("votre compte s'écrit en minuscules"));
    essayer.invoke_accessible_default_action();
    assert!(!f.get_en_cours() && f.get_message_erreur(), "aucune connexion pour une saisie fausse");
    champ("Votre compte sur le serveur", "alice");
    champ("Port du serveur", "99999");
    enregistrer.invoke_accessible_default_action();
    assert!(f.get_message().contains("le port va de 1 à 65535"), "{}", f.get_message());
    assert!(f.get_serveur().is_empty() && !t.path().join("serveur.txt").exists());
    champ("Port du serveur", "2222");
    enregistrer.invoke_accessible_default_action();
    assert!(!f.get_message_erreur(), "{}", f.get_message());
    par_libelle(&f, "Serveur enregistré : sftp.exemple.fr:2222, compte alice.");
    let s = plisur_client::ssh::Serveur::lire(t.path()).unwrap();
    assert_eq!((s.hote.as_str(), s.port, s.empreinte), ("sftp.exemple.fr", 2222, empreinte.clone()));
    // La fenêtre rouverte montre le serveur enregistré ; une saisie en cours n'est pas effacée par une autre action.
    let f = fenetre(&plisur_interface::vue(t.path()).unwrap());
    assert_eq!((f.get_serveur_port().as_str(), f.get_serveur_empreinte().as_str()), ("2222", empreinte.as_str()));
    f.set_serveur_adresse("autre.exemple.fr".into());
    montrer(&f, &plisur_interface::vue(t.path()).unwrap());
    assert_eq!(f.get_serveur_adresse().as_str(), "autre.exemple.fr");
}

#[test]
fn premier_lancement_propose_de_creer_l_identite() {
    let f = fenetre(&Vue::default());
    let creer = par_libelle(&f, "Créer mon identité");
    assert_eq!(creer.accessible_enabled(), Some(false), "pas sans nom");
    par_libelle(&f, "Votre nom").set_accessible_value("Alice");
    assert_eq!(creer.accessible_enabled(), Some(true));
    assert!(libelles(&f, "Envoyer :").is_empty(), "pas d'envoi sans identité");
    assert!(libelles(&f, "Reçus").is_empty(), "pas d'onglets sans identité");
}

#[test]
fn message_d_erreur_lu_par_le_lecteur_d_ecran() {
    let f = fenetre(&prete());
    f.set_message_erreur(true);
    f.set_message("aucun serveur choisi : plisur serveur choisir …".into());
    par_libelle(&f, "aucun serveur choisi");
}

#[test]
fn historique_illisible_signale() {
    let f = fenetre(&pleine());
    f.set_onglet(1);
    par_libelle(&f, "1 ligne(s) de l'historique illisible(s)");
}

#[test]
fn vue_et_envoi_sans_serveur_disent_quoi_faire() {
    let t = tempfile::tempdir().unwrap();
    let v = plisur_interface::vue(t.path()).unwrap();
    assert!(v.nom.is_none() && v.recus.is_empty() && v.contacts.is_empty());
    plisur_client::identite::Identite::creer(t.path(), "Alice").unwrap();
    let v = plisur_interface::vue(t.path()).unwrap();
    assert_eq!(v.nom.as_deref(), Some("Alice"));
    assert!(v.serveur.is_empty() && v.verifies.is_empty() && !v.cle_accuses && v.accuses.is_empty());
    let e = plisur_interface::envoyer(t.path(), "Bob", "bob", &t.path().join("x"), 1).unwrap_err().to_string();
    assert!(!e.is_empty(), "{e}");
    let e = plisur_interface::relever_recus(t.path(), &t.path().join("recus")).unwrap_err().to_string();
    assert!(e.contains("aucun serveur choisi"), "{e}");
}

#[test]
fn ajouter_verifier_et_enregistrer_une_carte_sur_le_poste() {
    let alice = tempfile::tempdir().unwrap();
    let bob = tempfile::tempdir().unwrap();
    plisur_client::identite::Identite::creer(alice.path(), "Alice").unwrap();
    plisur_client::identite::Identite::creer(bob.path(), "Cabinet Martin").unwrap();
    let carte = plisur_interface::enregistrer_ma_carte(bob.path(), &bob.path().join("sortie")).unwrap();
    assert_eq!(carte.file_name().unwrap(), "carte_plisur_Cabinet_Martin.txt");
    let m = plisur_interface::ajouter_carte(alice.path(), &carte).unwrap();
    assert!(m.contains("ajouté, pas encore vérifié"), "{m}");
    let m = plisur_interface::ajouter_carte(alice.path(), &carte).unwrap();
    assert!(m.contains("déjà connu"), "{m}");
    let v = plisur_interface::vue(alice.path()).unwrap();
    assert_eq!(v.contacts, vec![ContactVu { nom: "Cabinet Martin".into(), verifie: false, cle_changee: false }]);
    assert!(plisur_interface::verifier_contact(alice.path(), "Cabinet Martin", "12345", 1).is_err());
    let n = plisur_interface::numero(alice.path(), "Cabinet Martin").unwrap();
    plisur_interface::verifier_contact(alice.path(), "Cabinet Martin", &n, 1).unwrap();
    let v = plisur_interface::vue(alice.path()).unwrap();
    assert_eq!(v.verifies, vec!["Cabinet Martin".to_owned()]);
}

#[test]
fn listes_au_clavier_et_par_lecteur_d_ecran() {
    let f = fenetre(&pleine());
    f.set_onglet(1);
    let liste = par_libelle(&f, "Fichiers reçus : flèches haut et bas");
    assert_eq!(f.get_recu_choisi(), -1);
    liste.invoke_accessible_increment_action();
    assert_eq!(f.get_recu_choisi(), 0);
    liste.invoke_accessible_increment_action();
    liste.invoke_accessible_increment_action();
    liste.invoke_accessible_increment_action();
    assert_eq!(f.get_recu_choisi(), 2, "s'arrête au dernier");
    liste.invoke_accessible_decrement_action();
    assert_eq!(f.get_recu_choisi(), 1);
    f.set_onglet(4);
    let contacts = par_libelle(&f, "Contacts : flèches haut et bas");
    contacts.invoke_accessible_increment_action();
    assert_eq!(f.get_contact_detail(), 0);
}

thread_local! {
    // Si vrai, `touche` avance aussi l'horloge de Slint d'une demi-seconde : les animations vont à leur terme.
    static HORLOGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Une touche pressée puis relâchée, puis les gestionnaires `changed` que la boucle d'événements passerait.
fn touche(f: &FenetrePlisur, k: slint::platform::Key) {
    let t: slint::SharedString = k.into();
    f.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: t.clone() });
    f.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: t });
    slint::platform::update_timers_and_animations();
    if HORLOGE.with(std::cell::Cell::get) {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(500));
        slint::platform::update_timers_and_animations();
    }
}

/// Tab jusqu'à ce que `focus` dise qu'une ligne de la liste a le focus ; échoue si Tab ne l'atteint jamais.
fn tab_jusqu_a(f: &FenetrePlisur, focus: impl Fn(&FenetrePlisur) -> i32, quoi: &str) {
    for _ in 0..60 {
        if focus(f) >= 0 {
            return;
        }
        touche(f, slint::platform::Key::Tab);
    }
    panic!("Tab n'atteint jamais la liste {quoi}");
}

/// La ligne de liste d'index `i` dont le libellé contient `contient`.
fn ligne_de_liste(f: &FenetrePlisur, contient: &str, i: usize) -> ElementHandle {
    let contient = contient.to_owned();
    ElementQuery::from_root(f)
        .match_predicate(move |e| {
            e.accessible_role() == Some(AccessibleRole::ListItem)
                && e.accessible_item_index() == Some(i)
                && e.accessible_label().is_some_and(|l| l.contains(contient.as_str()))
        })
        .find_first()
        .unwrap_or_else(|| panic!("aucune ligne {i} de cette liste"))
}

#[test]
fn le_focus_suit_la_ligne_choisie_pour_le_lecteur_d_ecran() {
    use slint::platform::Key;
    // Le Narrateur lit ce qui a le focus : la flèche doit déplacer le focus, pas seulement la couleur.
    let f = fenetre(&pleine());
    f.set_onglet(1);
    tab_jusqu_a(&f, FenetrePlisur::get_recu_focus, "des reçus");
    assert_eq!((f.get_recu_focus(), f.get_recu_choisi()), (0, 0), "la première ligne prend le focus et est choisie");
    touche(&f, Key::DownArrow);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (1, 1), "le focus suit la flèche");
    let l = ligne_de_liste(&f, ", reçu le ", 1);
    assert_eq!((l.accessible_item_selected(), l.accessible_item_count()), (Some(true), Some(3)));
    assert_eq!(ligne_de_liste(&f, ", reçu le ", 0).accessible_item_selected(), Some(false));
    touche(&f, Key::DownArrow);
    touche(&f, Key::DownArrow);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (2, 2), "s'arrête au dernier, le focus aussi");
    touche(&f, Key::UpArrow);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (1, 1));
    touche(&f, Key::Tab);
    assert_eq!(f.get_recu_focus(), -1, "un seul Tab sort de la liste");
    touche(&f, Key::Backtab);
    assert_eq!((f.get_recu_focus(), f.get_recu_choisi()), (1, 1), "Maj+Tab revient sur la ligne choisie");
    // Un clic choisit la ligne et lui donne le focus.
    ligne_de_liste(&f, ", reçu le ", 2).mock_single_click(slint::platform::PointerEventButton::Left);
    slint::platform::update_timers_and_animations();
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (2, 2));

    f.set_onglet(2);
    tab_jusqu_a(&f, FenetrePlisur::get_envoi_focus, "des envoyés");
    touche(&f, Key::DownArrow);
    assert_eq!((f.get_envoi_choisi(), f.get_envoi_focus()), (1, 1));
    assert_eq!(ligne_de_liste(&f, ", envoyé le ", 1).accessible_item_count(), Some(4));

    f.set_onglet(4);
    tab_jusqu_a(&f, FenetrePlisur::get_contact_focus, "des contacts");
    assert_eq!(f.get_contact_detail(), 0);
    touche(&f, Key::DownArrow);
    assert_eq!((f.get_contact_detail(), f.get_contact_focus()), (1, 1));
}

/// La liste des reçus elle-même (le cadre qui montre les lignes).
fn liste_des_recus(f: &FenetrePlisur) -> ElementHandle {
    ElementQuery::from_root(f)
        .match_predicate(|e| {
            e.accessible_role() == Some(AccessibleRole::List)
                && e.accessible_label().is_some_and(|l| l.starts_with("Fichiers reçus"))
        })
        .find_first()
        .expect("la liste des reçus")
}

/// La ligne `i` des reçus, créée comme à l'affichage, est entière dans le cadre de la liste.
fn ligne_visible(f: &FenetrePlisur, i: usize) {
    let (cadre, l) = (liste_des_recus(f), ligne_de_liste(f, ", reçu le ", i));
    let (c, p) = (cadre.absolute_position(), l.absolute_position());
    let haut_cadre = c.y - 0.5;
    let bas_cadre = c.y + cadre.size().height + 0.5;
    assert!(
        p.y >= haut_cadre && p.y + l.size().height <= bas_cadre,
        "ligne {i} hors de la vue : {} à {}, cadre {} à {}",
        p.y,
        p.y + l.size().height,
        c.y,
        c.y + cadre.size().height
    );
}

#[test]
fn liste_longue_la_ligne_choisie_defile_et_prend_le_focus() {
    use slint::platform::Key;
    // La liste ne crée que les lignes qu'elle montre ; avec 60 reçus, la flèche doit faire défiler la vue,
    // et la ligne choisie, créée alors, prendre le focus (sinon le lecteur d'écran se tait).
    let v = Vue { recus: (1..=60).map(|i| recu(i, false, false)).collect(), ..prete() };
    let f = fenetre(&v);
    f.set_onglet(1);
    tab_jusqu_a(&f, FenetrePlisur::get_recu_focus, "des reçus");
    for k in 1..=40usize {
        touche(&f, Key::DownArrow);
        ligne_visible(&f, k);
        let k = i32::try_from(k).unwrap();
        assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (k, k), "flèche vers le bas, ligne {k}");
    }
    touche(&f, Key::UpArrow);
    ligne_visible(&f, 39);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (39, 39), "flèche vers le haut");
    touche(&f, Key::End);
    ligne_visible(&f, 59);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (59, 59), "Fin");
    touche(&f, Key::Home);
    ligne_visible(&f, 0);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (0, 0), "Début");
    touche(&f, Key::PageDown);
    let page = usize::try_from(f.get_recu_choisi()).unwrap();
    assert!(page > 1, "Page suivante avance de plus d'une ligne ({page})");
    ligne_visible(&f, page);
    assert_eq!(f.get_recu_focus(), f.get_recu_choisi(), "Page suivante");
    touche(&f, Key::PageUp);
    ligne_visible(&f, 0);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus()), (0, 0), "Page précédente");
}

#[test]
fn focus_rendu_au_contact_accuses_au_clavier_et_messages_annonces() {
    use slint::platform::Key;
    let f = fenetre(&pleine());
    // Après « Marquer vérifié » ou « Ajouter la carte » réussis, le programme demande le focus pour le contact choisi.
    f.set_onglet(4);
    f.set_contact_detail(2);
    f.set_focus_contact_voulu(true);
    slint::platform::update_timers_and_animations();
    let _ = ligne_de_liste(&f, "Carole", 2);
    slint::platform::update_timers_and_animations();
    assert_eq!((f.get_contact_focus(), f.get_focus_contact_voulu()), (2, false));
    // Le focus quitte la liste ; la liste est remplacée (l'écran rafraîchi après l'action) : le contact le reprend.
    touche(&f, Key::Tab);
    assert_eq!(f.get_contact_focus(), -1);
    montrer(&f, &pleine());
    f.set_focus_contact_voulu(true);
    slint::platform::update_timers_and_animations();
    let _ = ligne_de_liste(&f, "Carole", 2); // les lignes se recréent quand l'écran les parcourt
    slint::platform::update_timers_and_animations();
    assert_eq!(
        (f.get_contact_focus(), f.get_focus_contact_voulu()),
        (2, false),
        "le focus ne tombe pas sur la fenêtre"
    );

    // Les accusés : une vraie liste, parcourue au clavier comme les autres.
    f.set_onglet(3);
    par_libelle(&f, "Accusés : flèches haut et bas pour parcourir");
    tab_jusqu_a(&f, FenetrePlisur::get_accuse_focus, "des accusés");
    assert_eq!(f.get_accuse_choisi(), 0);
    touche(&f, Key::DownArrow);
    assert_eq!((f.get_accuse_choisi(), f.get_accuse_focus()), (1, 1));
    let l = ligne_de_liste(&f, "envoi_2.pdf, Remis à cabinet", 1);
    assert_eq!((l.accessible_item_selected(), l.accessible_item_count()), (Some(true), Some(2)));

    // Messages d'état et avis de connexion lente : régions « live », lues d'elles-mêmes quand elles changent.
    f.set_message("Contact « Dora » ajouté".into());
    f.set_avis_lent("Connexion lente : branchez un câble".into());
    for debut in ["Contact « Dora » ajouté", "Connexion lente : branchez un câble"] {
        let e = par_libelle(&f, debut);
        assert_eq!(format!("{:?}", e.accessible_live_region()), "Some(Polite)", "{debut}");
    }
}

/// Un caractère tapé au clavier.
fn taper(f: &FenetrePlisur, c: &str) {
    f.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: c.into() });
    f.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: c.into() });
    slint::platform::update_timers_and_animations();
}

#[test]
fn debut_et_fin_dans_la_barre_d_onglets_et_pas_ailleurs() {
    use slint::platform::{Key, PointerEventButton};
    let dossier = tempfile::tempdir().unwrap();
    let f = fenetre(&pleine());
    plisur_interface::brancher(&f, dossier.path());

    // La barre d'onglets est la première à prendre le focus ; flèche puis Espace le prouve.
    touche(&f, Key::Tab);
    touche(&f, Key::RightArrow);
    touche(&f, Key::Space);
    assert_eq!(f.get_onglet(), 1, "la barre d'onglets a le focus");

    // Fin et Début visent, comme les flèches ; Espace ouvre.
    touche(&f, Key::End);
    assert_eq!(f.get_onglet(), 1, "Fin vise sans ouvrir");
    touche(&f, Key::Space);
    assert_eq!(f.get_onglet(), 5, "Fin vise le dernier onglet");
    touche(&f, Key::Home);
    touche(&f, Key::Space);
    assert_eq!(f.get_onglet(), 0, "Début vise le premier onglet");
    // La flèche repart de l'onglet visé, pas de celui d'avant.
    touche(&f, Key::End);
    touche(&f, Key::LeftArrow);
    touche(&f, Key::Space);
    assert_eq!(f.get_onglet(), 4, "la flèche repart du dernier onglet");

    // Un champ de saisie garde Début et Fin : le curseur va au bout du texte, l'onglet ne change pas.
    f.set_onglet(0);
    f.set_fichier("bc".into());
    let champ = ElementQuery::from_root(&f)
        .match_predicate(|e| {
            e.accessible_role() == Some(AccessibleRole::TextInput) && e.accessible_value().is_some_and(|v| v == "bc")
        })
        .find_first()
        .expect("champ du fichier à envoyer");
    champ.mock_single_click(PointerEventButton::Left);
    touche(&f, Key::Home);
    taper(&f, "a");
    assert_eq!(f.get_fichier(), "abc", "Début dans le champ");
    touche(&f, Key::Home);
    touche(&f, Key::End);
    taper(&f, "d");
    assert_eq!((f.get_fichier().as_str(), f.get_onglet()), ("abcd", 0), "Fin dans le champ");

    // Une liste aussi, et l'onglet montré reste le même.
    f.set_onglet(1);
    tab_jusqu_a(&f, FenetrePlisur::get_recu_focus, "des reçus");
    touche(&f, Key::End);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus(), f.get_onglet()), (2, 2, 1), "Fin dans la liste");
    touche(&f, Key::Home);
    assert_eq!((f.get_recu_choisi(), f.get_recu_focus(), f.get_onglet()), (0, 0, 1), "Début dans la liste");

    // Sur un bouton (après la liste), Début et Fin ne font rien, comme avant.
    touche(&f, Key::Tab);
    assert_eq!(f.get_recu_focus(), -1);
    touche(&f, Key::End);
    touche(&f, Key::Home);
    assert_eq!((f.get_recu_choisi(), f.get_onglet()), (0, 1), "rien ne bouge depuis un bouton");
    touche(&f, Key::Backtab);
    assert_eq!(f.get_recu_focus(), 0, "le focus n'a pas quitté le bouton");
    // C'était bien un bouton : Espace le presse.
    let presse = std::rc::Rc::new(std::cell::Cell::new(false));
    let p = presse.clone();
    f.on_ouvrir_recu(move || p.set(true));
    touche(&f, Key::Tab);
    touche(&f, Key::Space);
    assert!(presse.get(), "le bouton « Ouvrir le fichier » a le focus");
}

#[test]
fn fichier_glisse_sur_la_fenetre() {
    let f = fenetre(&prete());
    f.set_onglet(1);
    plisur_interface::fichier_depose(&f, std::path::Path::new("/tmp/bilan.pdf"));
    assert_eq!((f.get_onglet(), f.get_fichier().as_str()), (0, "/tmp/bilan.pdf"));
    f.set_onglet(4);
    plisur_interface::fichier_depose(&f, std::path::Path::new("/tmp/carte_plisur_Bob.txt"));
    assert_eq!((f.get_onglet(), f.get_carte_a_ajouter().as_str()), (4, "/tmp/carte_plisur_Bob.txt"));
    assert_eq!(f.get_fichier().as_str(), "/tmp/bilan.pdf", "le fichier à envoyer ne change pas");
    f.set_page(3);
    plisur_interface::fichier_depose(&f, std::path::Path::new("/media/cle/kit.txt"));
    assert_eq!((f.get_page(), f.get_kit_a_verifier().as_str()), (3, "/media/cle/kit.txt"));
    // Sur l'accueil : au coffre tant qu'aucun serveur n'est choisi, à envoyer sinon.
    let au_coffre = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let vus = au_coffre.clone();
    f.on_deposer_au_coffre(move |c| vus.borrow_mut().push(c.to_string()));
    f.invoke_aller(0);
    plisur_interface::fichier_depose(&f, std::path::Path::new("/tmp/devis.pdf"));
    assert_eq!((f.get_page(), f.get_onglet(), f.get_fichier().as_str()), (2, 0, "/tmp/devis.pdf"));
    f.set_fichier("/tmp/bilan.pdf".into());
    montrer(&f, &Vue { serveur: String::new(), ..prete() });
    f.invoke_aller(0);
    plisur_interface::fichier_depose(&f, std::path::Path::new("/tmp/photo.jpg"));
    assert_eq!((f.get_page(), au_coffre.borrow().as_slice()), (1, ["/tmp/photo.jpg".to_owned()].as_slice()));
    f.set_page(2);
    // Sur Reçus, champ de copie ouvert : le dossier du fichier lâché devient la destination.
    let dossier = tempfile::tempdir().unwrap();
    let dedans = dossier.path().join("note.txt");
    std::fs::write(&dedans, "x").unwrap();
    f.set_onglet(1);
    f.set_enregistrement_ouvert(true);
    plisur_interface::fichier_depose(&f, &dedans);
    assert_eq!(f.get_destination().as_str(), dossier.path().display().to_string());
    plisur_interface::fichier_depose(&f, dossier.path());
    assert_eq!((f.get_onglet(), f.get_destination().as_str()), (1, dossier.path().display().to_string().as_str()));
    assert_eq!(f.get_fichier().as_str(), "/tmp/bilan.pdf");
}

#[test]
fn theme_sombre_et_clair_imposes_sans_perdre_un_libelle() {
    for theme in ["sombre", "clair"] {
        let f = fenetre(&pleine());
        f.invoke_imposer_theme(theme.into());
        for onglet in 0..7 {
            f.set_onglet(onglet);
            sans_libelle(&f, &format!("thème {theme}, onglet {onglet}"));
        }
        f.set_onglet(1);
        assert_eq!(libelles(&f, BANDEAU).len(), 2, "thème {theme} : bandeaux présents");
    }
}

#[test]
fn copie_ouverture_et_kit_sur_le_poste() {
    let t = tempfile::tempdir().unwrap();
    let alice = t.path().join("alice");
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    let v = plisur_interface::vue(&alice).unwrap();
    let kit = alice.join(plisur_client::kit::FICHIER);
    assert_eq!(v.kit_sur_le_poste.as_deref(), Some(kit.as_path()), "le kit né avec l'identité est signalé");
    assert_eq!(v.cles_protegees, cfg!(windows));
    assert!(v.envois.is_empty() && v.envois_illisibles == 0);
    assert!(plisur_interface::ranger_accuses(&alice, "un an").unwrap_err().to_string().contains("nombre de jours"));
    let m = plisur_interface::verifier_kit(&alice, &kit).unwrap();
    assert!(m.starts_with("Kit valide : il appartient à « Alice »") && m.contains("fichier d'origine"), "{m}");
    assert_eq!(plisur_interface::vue(&alice).unwrap().kit_verifie_le, None, "l'original ne vaut pas une copie");
    let copie = t.path().join("copie_du_kit.txt");
    std::fs::copy(&kit, &copie).unwrap();
    assert!(plisur_interface::verifier_kit(&alice, &copie).unwrap().ends_with("Rangez-le loin de ce poste."));
    assert!(plisur_interface::vue(&alice).unwrap().kit_verifie_le.is_some());
    let bob = t.path().join("bob");
    plisur_client::identite::Identite::creer(&bob, "Bob").unwrap();
    assert!(plisur_interface::verifier_kit(&alice, &bob.join(plisur_client::kit::FICHIER)).is_err(), "pas le sien");

    // Copie ailleurs : jamais d'écrasement.
    let recu = t.path().join("bilan, 2026.pdf");
    std::fs::write(&recu, "contenu").unwrap();
    let vers = t.path().join("classeur");
    assert!(plisur_interface::enregistrer_copie(&recu, &vers).is_err(), "dossier absent");
    std::fs::create_dir(&vers).unwrap();
    let c1 = plisur_interface::enregistrer_copie(&recu, &vers).unwrap();
    let c2 = plisur_interface::enregistrer_copie(&recu, &vers).unwrap();
    assert_eq!((c1, c2.clone()), (vers.join("bilan, 2026.pdf"), vers.join("bilan, 2026 (2).pdf")));
    assert_eq!(std::fs::read_to_string(c2).unwrap(), "contenu");
    // Un nom de la longueur permise se copie aussi, deux fois.
    let long = t.path().join(format!("{}.pdf", "a".repeat(251)));
    std::fs::write(&long, "long").unwrap();
    let ailleurs = t.path().join("ailleurs");
    std::fs::create_dir(&ailleurs).unwrap();
    for _ in 0..2 {
        assert!(plisur_interface::enregistrer_copie(&long, &ailleurs).unwrap().exists());
    }
    assert_eq!(std::fs::read_dir(&ailleurs).unwrap().count(), 2);
    let restes: Vec<_> = std::fs::read_dir(&vers).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(restes.len(), 2, "aucune copie provisoire laissée : {restes:?}");
    #[cfg(windows)]
    {
        let mut flux = vers.join("bilan, 2026.pdf").into_os_string();
        flux.push(":Zone.Identifier");
        assert!(
            std::fs::read_to_string(flux).unwrap().contains("ZoneId=3"),
            "la copie garde la marque « venu d'Internet »"
        );
    }
    assert!(plisur_interface::enregistrer_copie(&t.path().join("absent.pdf"), &vers).is_err());

    // Ouvrir : rien n'est lancé pour un fichier absent, un dossier ou un programme.
    let absent = plisur_interface::ouvrir_avec_le_systeme(&t.path().join("absent.pdf"), false).unwrap_err();
    assert!(absent.to_string().contains("introuvable"), "{absent}");
    assert!(plisur_interface::ouvrir_avec_le_systeme(&vers, false).is_err());
    let programme = t.path().join("Facture.PDF.exe");
    std::fs::write(&programme, "MZ").unwrap();
    let e = plisur_interface::ouvrir_avec_le_systeme(&programme, false).unwrap_err().to_string();
    assert!(e.contains("peut lancer un programme"), "{e}");
    for (nom, lance) in
        [("a.exe", true), ("b.LNK", true), ("c.ps1", true), ("d.sh", true), ("e.pdf", false), ("f", false)]
    {
        assert_eq!(plisur_interface::peut_lancer_un_programme(nom), lance, "{nom}");
    }

    // La commande, sans shell ; sous Windows, le chemin entre guillemets (une virgule ne le coupe pas).
    let l = plisur_interface::lancement(&recu, false).unwrap();
    let d = plisur_interface::lancement(&recu, true).unwrap();
    if cfg!(windows) {
        assert!(l.programme.ends_with("explorer.exe") && l.programme.is_absolute());
        assert_eq!(l.arguments, vec![std::ffi::OsString::from(format!("\"{}\"", recu.display()))]);
        assert_eq!(d.arguments, vec![std::ffi::OsString::from(format!("/select,\"{}\"", recu.display()))]);
    } else if cfg!(target_os = "macos") {
        assert_eq!(d.arguments.first().map(std::ffi::OsString::as_os_str), Some(std::ffi::OsStr::new("-R")));
    } else {
        assert_eq!(
            (l.programme.as_os_str(), l.arguments.clone()),
            (std::ffi::OsStr::new("xdg-open"), vec![recu.clone().into_os_string()])
        );
        assert_eq!(d.arguments, vec![t.path().as_os_str().to_owned()]);
    }
    assert!(plisur_interface::lancement(std::path::Path::new("relatif.pdf"), false).is_err());
}

/// Poste perdu : les clés chez l'administrateur et les contacts d'abord, le kit ensuite. Dans l'autre ordre, rien ne
/// s'ouvre : le serveur ne connaît pas encore ce poste.
#[test]
fn poste_perdu_dit_dans_le_bon_ordre() {
    let f = fenetre(&pleine());
    f.set_page(3);
    agrandir(&f);
    let t = par_libelle(&f, "1. Poste perdu ou volé").accessible_label().unwrap().to_string();
    let ordre = [
        "nouvelle identité",
        "nouvelles clés à l'administrateur",
        "Choisissez votre serveur",
        "vos contacts",
        "avec un kit",
    ];
    let places: Vec<usize> = ordre.iter().map(|m| t.find(m).unwrap_or_else(|| panic!("{m} absent : {t}"))).collect();
    assert!(places.is_sorted(), "{places:?} : {t}");
}

/// Le kit, de l'écran : copie sur une clé, vérification, effacement (relecture du 23/12, M3).
#[test]
fn kit_copie_verifie_puis_efface_de_l_ecran() {
    let t = tempfile::tempdir().unwrap();
    let (alice, cle) = (t.path().join("alice"), t.path().join("cle"));
    std::fs::create_dir(&cle).unwrap();
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    let f = fenetre(&plisur_interface::vue(&alice).unwrap());
    plisur_interface::brancher(&f, &alice);
    f.set_page(3);
    agrandir(&f);
    f.set_kit_vers(cle.display().to_string().into());
    f.invoke_enregistrer_kit();
    let copie = cle.join(plisur_client::kit::FICHIER);
    assert_eq!(f.get_kit_a_verifier().as_str(), copie.display().to_string(), "{}", f.get_message());
    f.invoke_effacer_kit();
    assert!(f.get_message_erreur() && alice.join(plisur_client::kit::FICHIER).exists(), "pas avant la vérification");
    f.invoke_verifier_kit();
    assert_eq!(par_libelle(&f, "Effacer le kit de ce poste").accessible_enabled(), Some(true));
    f.invoke_effacer_kit();
    assert!(!f.get_message_erreur() && !alice.join(plisur_client::kit::FICHIER).exists() && copie.exists());
}

/// Une copie longue ne fige pas la fenêtre (relecture du 24/12, point 12) : l'action rend la main aussitôt, la fenêtre
/// se dit occupée, et la copie se fait à côté.
#[test]
fn copie_faite_hors_de_la_fenetre() {
    let t = tempfile::tempdir().unwrap();
    let alice = t.path().join("alice");
    plisur_client::identite::Identite::creer(&alice, "Alice").unwrap();
    let recu_ici = Recu { chemin: t.path().join("bilan.pdf"), ..recu(1, false, false) };
    std::fs::write(&recu_ici.chemin, "contenu").unwrap();
    plisur_client::historique::noter(&alice, std::slice::from_ref(&recu_ici)).unwrap();
    let f = fenetre(&plisur_interface::vue(&alice).unwrap());
    plisur_interface::brancher(&f, &alice);
    f.set_recu_choisi(0);
    let vers = t.path().join("classeur");
    std::fs::create_dir(&vers).unwrap();
    f.set_destination(vers.display().to_string().into());
    f.invoke_enregistrer_recu();
    assert!(f.get_en_cours(), "faite dans la fenêtre, elle serait déjà finie et la fenêtre figée entre-temps");
    let debut = std::time::Instant::now();
    while plisur_client::historique::ouverts(&alice).unwrap().is_empty() {
        assert!(debut.elapsed() < std::time::Duration::from_secs(20), "copie jamais faite");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(vers.join("bilan.pdf")).unwrap(), "contenu");
}

/// La ligne `i` de la liste dont le libellé commence par `liste` est entière dans la vue de cette liste.
fn ligne_visible_dans(f: &FenetrePlisur, liste: &str, i: usize) {
    let nom = liste.to_owned();
    let cadre = ElementQuery::from_root(f)
        .match_predicate(move |e| {
            e.accessible_role() == Some(AccessibleRole::List)
                && e.accessible_label().is_some_and(|l| l.starts_with(&nom))
        })
        .find_first()
        .unwrap_or_else(|| panic!("aucune liste « {liste} »"));
    let l = cadre
        .query_descendants()
        .match_predicate(move |e| {
            e.accessible_role() == Some(AccessibleRole::ListItem) && e.accessible_item_index() == Some(i)
        })
        .find_first()
        .unwrap_or_else(|| panic!("{liste} : aucune ligne {i}"));
    let (c, p) = (cadre.absolute_position(), l.absolute_position());
    assert!(
        p.y >= c.y - 0.5 && p.y + l.size().height <= c.y + cadre.size().height + 0.5,
        "{liste} : ligne {i} hors de la vue : {} à {}, cadre {} à {}",
        p.y,
        p.y + l.size().height,
        c.y,
        c.y + cadre.size().height
    );
}

/// Pour une liste de `n` lignes : flèches, Début, Fin et pages font défiler la vue vers la ligne choisie, qui
/// prend le focus (la liste ne crée que les lignes qu'elle montre ; sans focus, le lecteur d'écran se tait).
fn liste_longue_au_clavier(
    f: &FenetrePlisur,
    liste: &str,
    n: usize,
    choisi: fn(&FenetrePlisur) -> i32,
    focus: fn(&FenetrePlisur) -> i32,
) {
    use slint::platform::Key;
    tab_jusqu_a(f, focus, liste);
    let attendu = |k: usize| -> (i32, i32) { (i32::try_from(k).unwrap(), i32::try_from(k).unwrap()) };
    for k in 1..=40usize {
        touche(f, Key::DownArrow);
        ligne_visible_dans(f, liste, k);
        assert_eq!((choisi(f), focus(f)), attendu(k), "{liste} : flèche vers le bas, ligne {k}");
    }
    touche(f, Key::UpArrow);
    ligne_visible_dans(f, liste, 39);
    assert_eq!((choisi(f), focus(f)), attendu(39), "{liste} : flèche vers le haut");
    touche(f, Key::End);
    ligne_visible_dans(f, liste, n - 1);
    assert_eq!((choisi(f), focus(f)), attendu(n - 1), "{liste} : Fin");
    touche(f, Key::Home);
    ligne_visible_dans(f, liste, 0);
    assert_eq!((choisi(f), focus(f)), attendu(0), "{liste} : Début");
    touche(f, Key::PageDown);
    let page = usize::try_from(choisi(f)).unwrap();
    assert!(page > 1, "{liste} : Page suivante avance de plus d'une ligne ({page})");
    ligne_visible_dans(f, liste, page);
    assert_eq!(focus(f), choisi(f), "{liste} : Page suivante");
    touche(f, Key::PageUp);
    ligne_visible_dans(f, liste, 0);
    assert_eq!((choisi(f), focus(f)), attendu(0), "{liste} : Page précédente");
}

#[test]
fn listes_longues_envois_accuses_contacts_au_clavier() {
    let v = Vue {
        envois: (1..=60).map(|i| envoi(i, true)).collect(),
        accuses: (1..=60).map(|i| accuse(i, false)).collect(),
        contacts: (1..=60u32)
            .map(|i| ContactVu { nom: format!("Contact {i:02}"), verifie: i.is_multiple_of(2), cle_changee: false })
            .collect(),
        ..prete()
    };
    let f = fenetre(&v);
    f.set_onglet(2);
    liste_longue_au_clavier(
        &f,
        "Fichiers envoyés",
        60,
        FenetrePlisur::get_envoi_choisi,
        FenetrePlisur::get_envoi_focus,
    );
    f.set_onglet(3);
    liste_longue_au_clavier(&f, "Accusés :", 60, FenetrePlisur::get_accuse_choisi, FenetrePlisur::get_accuse_focus);
    f.set_onglet(4);
    liste_longue_au_clavier(&f, "Contacts :", 60, FenetrePlisur::get_contact_detail, FenetrePlisur::get_contact_focus);
}

#[test]
fn listes_longues_au_clavier_apres_les_animations() {
    // Le défilement animé de Slint au focus ne doit rien défaire : même parcours, horloge avancée après chaque touche.
    let v = Vue {
        accuses: (1..=60).map(|i| accuse(i, false)).collect(),
        recus: (1..=60).map(|i| recu(i, i.is_multiple_of(3), i.is_multiple_of(2))).collect(),
        ..prete()
    };
    let f = fenetre(&v);
    HORLOGE.with(|h| h.set(true));
    f.set_onglet(3);
    liste_longue_au_clavier(&f, "Accusés :", 60, FenetrePlisur::get_accuse_choisi, FenetrePlisur::get_accuse_focus);
    f.set_onglet(1);
    liste_longue_au_clavier(&f, "Fichiers reçus", 60, FenetrePlisur::get_recu_choisi, FenetrePlisur::get_recu_focus);
    HORLOGE.with(|h| h.set(false));
}

#[test]
fn liste_longue_des_recus_aux_lignes_melangees_au_clavier() {
    // Des reçus de toutes sortes (mode A, dérogation) ; la liste les place avec leurs vraies hauteurs
    let v = Vue { recus: (1..=60).map(|i| recu(i, i.is_multiple_of(3), i.is_multiple_of(2))).collect(), ..prete() };
    let f = fenetre(&v);
    f.set_onglet(1);
    liste_longue_au_clavier(&f, "Fichiers reçus", 60, FenetrePlisur::get_recu_choisi, FenetrePlisur::get_recu_focus);
}

/// Les refus de la dernière relève sont dans Reçus, chacun avec « Mettre de côté », nommé pour un lecteur d'écran.
#[test]
fn refus_de_la_derniere_releve_a_mettre_de_cote() {
    let refus = |q: &str| plisur_client::ecart::RefusNote {
        quoi: q.to_owned(),
        raison: "expéditeur inconnu".to_owned(),
        fichiers: vec![format!("{q}.manifeste")],
    };
    let f = fenetre(&Vue { refus: vec![refus("e1"), refus("e2")], attentes: vec![refus("e3")], ..pleine() });
    f.set_onglet(1);
    let boutons: Vec<String> = actionnables(&f)
        .into_iter()
        .filter_map(|e| e.accessible_label().map(|l| l.to_string()))
        .filter(|l| l.starts_with("Mettre de côté le refus "))
        .collect();
    assert_eq!(boutons.len(), 2, "{boutons:?}");
    assert!(boutons[0].contains("e1") && boutons[0].contains("rien n'est détruit"), "{boutons:?}");
    // Un envoi en attente a le sien ; chaque bouton désigne le refus par un de ses fichiers.
    let ecartes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let e = ecartes.clone();
    f.on_ecarter_refus(move |n| e.borrow_mut().push(n.to_string()));
    par_libelle(&f, "Mettre de côté le refus e2").invoke_accessible_default_action();
    par_libelle(&f, "Mettre de côté l'envoi en attente e3").invoke_accessible_default_action();
    assert_eq!(*ecartes.borrow(), ["e2.manifeste", "e3.manifeste"]);
    montrer(&f, &Vue { refus: Vec::new(), attentes: Vec::new(), ..pleine() });
    assert!(
        !actionnables(&f).iter().any(|e| e.accessible_label().is_some_and(|l| l.starts_with("Mettre de côté"))),
        "plus de refus : plus de bouton"
    );
}

/// Au clavier, dans une petite fenêtre, ce qui prend le focus se montre : la zone défile, vers le bas puis vers le
/// haut.
#[test]
fn le_focus_fait_defiler_jusqu_au_champ_ou_au_bouton() {
    use slint::platform::Key;
    for (page, haut, bas) in [
        (2, "Dossier où écrire vos deux fichiers", "Enregistrer ce serveur"),
        (3, "Dossier où enregistrer une copie lisible du kit", "Vérifier que ce kit est bien le vôtre"),
    ] {
        let f = fenetre(&pleine());
        // La page du kit montre tout l'essentiel sans défiler : il faut une fenêtre encore plus basse.
        f.window().set_size(slint::LogicalSize::new(800.0, if page == 3 { 260.0 } else { 400.0 }));
        f.set_page(page);
        f.set_onglet(5);
        f.set_serveur_adresse("sftp.exemple.fr".into());
        f.set_serveur_compte("alice".into());
        f.set_serveur_empreinte("SHA256:".into());
        f.set_kit_a_verifier("kit.txt".into());
        assert!(libelles(&f, bas).is_empty(), "page {page} : le bas est caché au départ");
        let jusqu_a = |quoi: &str, k: Key| {
            (0..15).any(|_| {
                touche(&f, k);
                !libelles(&f, quoi).is_empty()
            })
        };
        assert!(jusqu_a(bas, Key::Tab), "page {page} : « {bas} » se montre quand le focus y arrive");
        assert!(jusqu_a(haut, Key::Backtab), "page {page} : « {haut} » aussi, en remontant");
    }
}

/// Le nombre de lignes est porté par la liste la plus proche des lignes : c'est là que le lecteur d'écran le cherche
/// pour dire « 2 sur 3 » (NVDA sans cela ne donnait aucune position). Une seule liste par onglet, donc une seule annonce.
#[test]
fn chaque_liste_dit_combien_de_lignes_elle_a() {
    let f = fenetre(&pleine());
    for (onglet, nom) in [(1, "Fichiers reçus"), (2, "Fichiers envoyés"), (3, "Accusés"), (4, "Contacts")] {
        f.set_onglet(onglet);
        let listes: Vec<_> = ElementQuery::from_root(&f)
            .match_predicate(|e| e.accessible_role() == Some(AccessibleRole::List))
            .find_all();
        assert_eq!(listes.len(), 1, "{nom} : une seule liste, pas une liste dans une liste");
        let liste = &listes[0];
        assert!(liste.accessible_label().is_some_and(|l| l.starts_with(nom)), "{nom} : liste sans son nom");
        let lignes = liste
            .query_descendants()
            .match_predicate(|e| e.accessible_role() == Some(AccessibleRole::ListItem))
            .find_all()
            .len();
        assert!(lignes > 0, "{nom} : aucune ligne");
        assert_eq!(liste.accessible_item_count(), Some(lignes), "{nom} : nombre de lignes");
    }
}

#[test]
fn la_fenetre_tient_au_dessus_de_la_barre_des_taches() {
    use plisur_interface::{Cadre, tenir_a_l_ecran};
    let c = |x, y, largeur, hauteur| Cadre { x, y, largeur, hauteur };
    // Un portable à 1280 × 720 points : 732 de haut n'y tiennent pas, la fenêtre se réduit et remonte.
    assert_eq!(tenir_a_l_ecran(c(0, 0, 1280, 720), c(52, 52, 1114, 739), 48), Some(c(52, 0, 1114, 672)));
    // 1366 × 768 : trop bas de quelques points, elle remonte et se réduit à peine.
    assert_eq!(tenir_a_l_ecran(c(0, 0, 1366, 768), c(26, 26, 1114, 739), 48), Some(c(26, 0, 1114, 720)));
    // Grand écran : posée trop bas, elle remonte sans changer de taille ; bien placée, on n'y touche pas.
    assert_eq!(tenir_a_l_ecran(c(0, 0, 1920, 1080), c(300, 400, 1114, 739), 48), Some(c(300, 293, 1114, 739)));
    assert_eq!(tenir_a_l_ecran(c(0, 0, 1920, 1080), c(300, 100, 1114, 739), 48), None);
    // Deuxième écran, à gauche du premier : elle reste sur le sien.
    assert_eq!(tenir_a_l_ecran(c(-1280, 0, 1280, 720), c(-100, 10, 900, 600), 48), Some(c(-900, 10, 900, 600)));
    // Écran inconnu : on ne touche à rien.
    assert_eq!(tenir_a_l_ecran(c(0, 0, 0, 0), c(0, 0, 900, 600), 48), None);
}

/// À la flèche, un lecteur d'écran ne lit que le libellé de la ligne : ce que l'écran signale en couleur doit y être.
#[test]
fn les_avertissements_se_disent_avec_la_ligne() {
    let mut v = pleine();
    let programme = v.recus.last_mut().expect("un reçu");
    programme.chemin = PathBuf::from("mise_a_jour.exe");
    let f = fenetre(&v);
    f.set_onglet(1);
    let ligne = |i| ligne_de_liste(&f, ", reçu le ", i).accessible_label().unwrap().to_string();
    // Le plus récent en haut : le programme (D9), recu_2 (D9, sans le client, envoyé 92 jours avant), recu_1 (rien).
    assert!(ligne(0).contains("reçu sans protection post-quantique") && ligne(0).contains("peut lancer un programme"));
    assert!(ligne(1).contains("reçu sans protection post-quantique"), "{}", ligne(1));
    assert!(ligne(1).contains("sans signature de l'expéditeur"), "{}", ligne(1));
    assert!(ligne(1).contains("envoyé longtemps avant d'être reçu"), "{}", ligne(1));
    assert!(!ligne(2).contains("attention") && !ligne(2).contains("sans signature"), "{}", ligne(2));
    f.set_onglet(3);
    let accuses: Vec<_> = ElementQuery::from_root(&f)
        .match_predicate(|e| e.accessible_role() == Some(AccessibleRole::ListItem))
        .find_all()
        .iter()
        .filter_map(|e| e.accessible_label().map(|l| l.to_string()))
        .collect();
    let dits = accuses.iter().filter(|l| l.contains("sans protection post-quantique")).count();
    assert_eq!(dits, v.accuses.iter().filter(|a| a.classique).count(), "{accuses:?}");
    assert!(dits > 0);
}
