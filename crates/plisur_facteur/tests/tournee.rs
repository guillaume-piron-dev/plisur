//! Tournées réelles sur disque : des dépôts écrits par le vrai stockage de `plisur-sftp`, remis, déchiffrés par le
//! destinataire, avec accusé vérifié et journal chaîné ; reprise après coupure, relation retirée, journal altéré,
//! liens symboliques.
//!
//! Linux seulement, comme le crate essayé.
#![cfg(target_os = "linux")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    missing_docs
)]

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use plisur_facteur::accuse;
use plisur_facteur::cle::Cle;
use plisur_facteur::journal;
use plisur_facteur::tournee::{Chemins, tournee};
use plisur_sftp::{Depot as _, DepotTermine as _, Manifeste, Stockage as _, Zone};
use plisur_stockage::{Configuration, StockageDisque, Transport};
use sha2::{Digest as _, Sha256};

struct Banc {
    _dossier: tempfile::TempDir,
    chemins: Chemins,
    identite: age::pq::Identity,
    cle: Cle,
}

impl Banc {
    fn new() -> Self {
        let dossier = tempfile::tempdir().unwrap();
        let config = dossier.path().join("config");
        let comptes = dossier.path().join("comptes");
        for d in ["relations", "destinataires", "comptes"] {
            std::fs::create_dir_all(config.join(d)).unwrap();
        }
        std::fs::write(
            config.join("comptes/dupont.txt"),
            "reception = non\nplisur = non\ntaille_max_depot = 1048576\n",
        )
        .unwrap();
        std::fs::write(
            config.join("comptes/cabinet.txt"),
            "reception = oui\nplisur = oui\ntaille_max_depot = 1048576\n",
        )
        .unwrap();
        std::fs::write(config.join("relations/dupont.txt"), "cabinet\n").unwrap();
        let identite = age::pq::Identity::generate();
        std::fs::write(config.join("destinataires/cabinet.txt"), format!("{}\n", identite.to_public())).unwrap();
        for d in ["dupont/sortie/cabinet", "dupont/accuses", "cabinet/entree", "cabinet/accuses"] {
            std::fs::create_dir_all(comptes.join(d)).unwrap();
        }
        let journal = dossier.path().join("journal.txt");
        Banc {
            _dossier: dossier,
            chemins: Chemins { config, comptes, journal },
            identite,
            cle: Cle::depuis_graines(&[7; 32], Some(&[8; 32])).unwrap(),
        }
    }

    fn sortie(&self) -> PathBuf {
        self.chemins.comptes.join("dupont/sortie/cabinet")
    }
    fn entree(&self) -> PathBuf {
        self.chemins.comptes.join("cabinet/entree")
    }
    fn accuses(&self) -> PathBuf {
        self.chemins.comptes.join("dupont/accuses")
    }

    /// Un dépôt en mode A par le vrai stockage de `plisur-sftp` ; rend son identifiant.
    fn deposer(&self, clair: &[u8], nom: &str) -> String {
        self.deposer_par(clair, nom, Transport::PostQuantique)
    }

    fn deposer_par(&self, clair: &[u8], nom: &str, transport: Transport) -> String {
        let avant = noms(&self.sortie());
        let mut s = StockageDisque::new("dupont", &self.chemins.comptes, Configuration::new(&self.chemins.config))
            .unwrap()
            .avec_transport(transport);
        let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
        d.ecrire(clair).unwrap();
        let t = d.terminer().unwrap();
        t.remettre(&Manifeste { nom: nom.into(), taille: clair.len() as u64, date_modification: None }).unwrap();
        let nouveaux: Vec<String> = noms(&self.sortie()).difference(&avant).cloned().collect();
        let attendus = if transport == Transport::Classique { 3 } else { 2 };
        assert_eq!(nouveaux.len(), attendus, "{nouveaux:?}");
        nouveaux.iter().find_map(|n| n.strip_suffix(".manifeste.age")).unwrap().to_owned()
    }

    fn tournee(&self) -> plisur_facteur::tournee::Bilan {
        tournee(&self.chemins, &self.cle, 1_798_000_000).unwrap()
    }

    fn dechiffrer(&self, chemin: &Path) -> Vec<u8> {
        let d = age::Decryptor::new(std::fs::File::open(chemin).unwrap()).unwrap();
        let mut r = d.decrypt(std::iter::once(&self.identite as &dyn age::Identity)).unwrap();
        let mut clair = Vec::new();
        r.read_to_end(&mut clair).unwrap();
        clair
    }

    fn journal(&self) -> Vec<journal::Maillon> {
        journal::verifier(&std::fs::read_to_string(&self.chemins.journal).unwrap_or_default()).unwrap()
    }
}

fn noms(dossier: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dossier)
        .map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
        .unwrap_or_default()
}

fn sha256(chemin: &Path) -> String {
    Sha256::digest(std::fs::read(chemin).unwrap()).iter().map(|o| format!("{o:02x}")).collect()
}

#[test]
fn remise_complete_dechiffrable_avec_accuse_et_journal() {
    let banc = Banc::new();
    let clair = b"bilan 2026, confidentiel".repeat(500);
    let id = banc.deposer(&clair, "bilan.pdf");

    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 1, "{:?} {:?}", bilan.erreurs, bilan.retenus);
    assert!(bilan.erreurs.is_empty() && bilan.retenus.is_empty());
    assert!(noms(&banc.sortie()).is_empty(), "la sortie est vidée");
    assert_eq!(noms(&banc.entree()), BTreeSet::from([format!("{id}.age"), format!("{id}.manifeste.age")]));

    // Le destinataire déchiffre ; le facteur n'a jamais eu la clé.
    let contenu = banc.entree().join(format!("{id}.age"));
    assert_eq!(banc.dechiffrer(&contenu), clair);
    let manifeste = String::from_utf8(banc.dechiffrer(&banc.entree().join(format!("{id}.manifeste.age")))).unwrap();
    assert!(manifeste.contains("nom: bilan.pdf") && manifeste.contains("deposant: dupont"), "{manifeste}");

    // Accusé signé, qui cite le maillon du journal et l'empreinte du chiffré remis.
    let texte = std::fs::read_to_string(banc.accuses().join(format!("{id}.accuse"))).unwrap();
    let a = accuse::verifier(&texte, &[banc.cle.publique()]).unwrap().accuse;
    assert_eq!((a.id.as_str(), a.deposant.as_str(), a.destinataire.as_str()), (id.as_str(), "dupont", "cabinet"));
    assert_eq!(a.sha256, sha256(&contenu));
    assert_eq!(a.taille, std::fs::metadata(&contenu).unwrap().len());
    let maillons = banc.journal();
    assert_eq!(maillons.len(), 1);
    assert_eq!((a.maillon, a.empreinte_maillon.as_str()), (1, maillons[0].empreinte.as_str()));
    assert_eq!(bilan.tete, (1, maillons[0].empreinte.clone()));

    // Le journal ne contient ni le nom d'origine ni le clair.
    let brut = std::fs::read_to_string(&banc.chemins.journal).unwrap();
    assert!(!brut.contains("bilan.pdf") && !brut.contains("confidentiel"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for f in [&contenu, &banc.accuses().join(format!("{id}.accuse"))] {
            assert_eq!(std::fs::metadata(f).unwrap().permissions().mode() & 0o777, 0o644, "{}", f.display());
        }
    }

    // Une deuxième tournée ne refait rien.
    let encore = banc.tournee();
    assert!(encore.remis.is_empty() && encore.erreurs.is_empty());
    assert_eq!(banc.journal().len(), 1);
}

#[test]
fn depot_par_la_derogation_remis_et_marque_au_journal_et_dans_l_accuse() {
    let banc = Banc::new();
    let pq = banc.deposer(b"par le port principal", "a.txt");
    let classique = banc.deposer_par(b"par la derogation", "b.txt", Transport::Classique);
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 2, "{:?}", bilan.erreurs);
    assert!(noms(&banc.sortie()).is_empty(), "sortie vidée, marque comprise");
    let publique = [banc.cle.publique()];
    for (id, attendu) in [(&pq, false), (&classique, true)] {
        let texte = std::fs::read_to_string(banc.accuses().join(format!("{id}.accuse"))).unwrap();
        assert_eq!(accuse::verifier(&texte, &publique).unwrap().accuse.classique, attendu, "{texte}");
        let m = banc.journal().into_iter().find(|m| &m.remise.id == id).unwrap();
        assert_eq!(m.remise.classique, attendu);
    }
    // Le destinataire le lit aussi dans le manifeste.
    let manifeste =
        String::from_utf8(banc.dechiffrer(&banc.entree().join(format!("{classique}.manifeste.age")))).unwrap();
    assert!(manifeste.lines().any(|l| l == "transport: classique"), "{manifeste}");
}

#[test]
fn marque_de_transport_inattendue_le_depot_reste_en_place() {
    let banc = Banc::new();
    let id = banc.deposer(b"x", "x.txt");
    std::fs::write(banc.sortie().join(format!("{id}.transport")), "post-quantique\n").unwrap();
    let bilan = banc.tournee();
    assert!(bilan.remis.is_empty());
    assert_eq!(bilan.erreurs.len(), 1);
    assert!(bilan.erreurs[0].1.contains("marque de transport"), "{:?}", bilan.erreurs);
    assert!(banc.journal().is_empty());
}

#[test]
fn plusieurs_depots_chaines_dans_l_ordre() {
    let banc = Banc::new();
    let ids: BTreeSet<String> = (0..3).map(|i| banc.deposer(format!("fichier {i}").as_bytes(), "f.txt")).collect();
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 3);
    let maillons = banc.journal();
    assert_eq!(maillons.iter().map(|m| m.remise.id.clone()).collect::<BTreeSet<_>>(), ids);
    assert_eq!(maillons.iter().map(|m| m.numero).collect::<Vec<_>>(), vec![1, 2, 3]);
}

#[test]
fn relation_retiree_le_depot_est_retenu() {
    let banc = Banc::new();
    let id = banc.deposer(b"contrat", "contrat.pdf");
    std::fs::write(banc.chemins.config.join("relations/dupont.txt"), "# plus personne\n").unwrap();
    let bilan = banc.tournee();
    assert!(bilan.remis.is_empty());
    assert_eq!(bilan.retenus.len(), 1);
    assert_eq!(bilan.retenus[0].1, "relation retirée");
    assert!(noms(&banc.sortie()).contains(&format!("{id}.age")), "rien n'est perdu");
    assert!(noms(&banc.entree()).is_empty());
    assert!(banc.journal().is_empty());

    // Relation rétablie : remis à la tournée suivante.
    std::fs::write(banc.chemins.config.join("relations/dupont.txt"), "cabinet\n").unwrap();
    assert_eq!(banc.tournee().remis.len(), 1);
}

/// EXG-16 : la boîte d'entrée a un plafond ; ce qui dépasse attend chez le déposant et part quand la place revient.
#[test]
fn boite_d_entree_pleine_le_depot_attend_puis_part() {
    let banc = Banc::new();
    let profil = "reception = oui\nplisur = oui\ntaille_max_depot = 1\nquota = 6000\n";
    std::fs::write(banc.chemins.config.join("comptes/cabinet.txt"), profil).unwrap();
    banc.deposer(b"un", "un.txt");
    banc.deposer(b"deux", "deux.txt");
    let bilan = banc.tournee();
    assert_eq!((bilan.remis.len(), bilan.retenus.len()), (1, 1), "{bilan:?}");
    assert!(bilan.retenus[0].1.contains("pleine"));
    assert_eq!(banc.tournee().retenus.len(), 1, "toujours pleine");
    for n in noms(&banc.entree()) {
        std::fs::remove_file(banc.entree().join(n)).unwrap();
    }
    assert_eq!(banc.tournee().remis.len(), 1);
    assert!(noms(&banc.sortie()).is_empty());
}

#[test]
fn reprise_apres_une_coupure_a_chaque_etape() {
    // Coupure après la copie, avant le journal : la copie déjà faite est reconnue, pas refaite.
    let banc = Banc::new();
    let id = banc.deposer(b"releve de livraisons", "releve.csv");
    for n in [format!("{id}.manifeste.age"), format!("{id}.age")] {
        std::fs::copy(banc.sortie().join(&n), banc.entree().join(&n)).unwrap();
    }
    std::fs::write(banc.entree().join(format!("{id}.age.partiel")), b"reste d'une copie interrompue").unwrap();
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 1, "{:?}", bilan.erreurs);
    assert_eq!(banc.journal().len(), 1);

    // Coupure après le journal, avant l'accusé et l'effacement : pas de seconde inscription.
    for n in [format!("{id}.manifeste.age"), format!("{id}.age")] {
        std::fs::copy(banc.entree().join(&n), banc.sortie().join(&n)).unwrap();
    }
    std::fs::remove_file(banc.accuses().join(format!("{id}.accuse"))).unwrap();
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 1, "{:?}", bilan.erreurs);
    assert_eq!(banc.journal().len(), 1, "jamais inscrite deux fois");
    assert!(noms(&banc.sortie()).is_empty());
    let a = accuse::verifier(
        &std::fs::read_to_string(banc.accuses().join(format!("{id}.accuse"))).unwrap(),
        &[banc.cle.publique()],
    )
    .unwrap()
    .accuse;
    assert_eq!(a.maillon, 1);

    // Coupure entre l'effacement du manifeste et celui du contenu.
    std::fs::copy(banc.entree().join(format!("{id}.age")), banc.sortie().join(format!("{id}.age"))).unwrap();
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 1, "{:?}", bilan.erreurs);
    assert!(noms(&banc.sortie()).is_empty());
    assert_eq!(banc.journal().len(), 1);

    // Même coupure, mais le destinataire a retiré ses fichiers entre-temps : le nettoyage finit, rien n'est relivré.
    std::fs::rename(banc.entree().join(format!("{id}.age")), banc.sortie().join(format!("{id}.age"))).unwrap();
    std::fs::remove_file(banc.entree().join(format!("{id}.manifeste.age"))).unwrap();
    let bilan = banc.tournee();
    assert!(bilan.erreurs.is_empty(), "{:?}", bilan.erreurs);
    assert!(noms(&banc.sortie()).is_empty() && noms(&banc.entree()).is_empty());
    assert_eq!(banc.journal().len(), 1);
}

/// Un `plisur-sftp` détourné pose un fichier en clair, ou chiffré sans post-quantique : jamais remis, jamais accusé.
#[test]
fn depot_sans_enveloppe_post_quantique_retenu() {
    let classique = b"age-encryption.org/v1\n-> X25519 abc\nabc\n--- abc\nsuite".as_slice();
    for (contenu, raison) in
        [(b"bonjour, en clair".as_slice(), "pas un fichier age"), (classique, "non post-quantique")]
    {
        let banc = Banc::new();
        let id = banc.deposer(b"version du deposant", "a.txt");
        std::fs::write(banc.sortie().join(format!("{id}.age")), contenu).unwrap();
        let bilan = banc.tournee();
        assert!(bilan.remis.is_empty());
        assert!(bilan.retenus.iter().any(|(_, r)| r.contains(raison)), "{:?}", bilan.retenus);
        assert!(banc.journal().is_empty() && noms(&banc.entree()).is_empty() && noms(&banc.accuses()).is_empty());
    }
}

/// Le journal coupé en pleine écriture (disque plein, coupure) : réparé, dit, et la remise suivante passe.
#[test]
fn journal_coupe_repare_et_la_remise_suivante_passe() {
    let banc = Banc::new();
    banc.deposer(b"premier", "1.txt");
    assert_eq!(banc.tournee().remis.len(), 1);
    let bon = std::fs::read_to_string(&banc.chemins.journal).unwrap();
    std::fs::write(&banc.chemins.journal, format!("{bon}{}", &bon[..bon.len() / 2])).unwrap();
    banc.deposer(b"second", "2.txt");
    let bilan = banc.tournee();
    assert!(bilan.journal_repare.is_some());
    assert_eq!(bilan.remis.len(), 1, "{:?}", bilan.erreurs);
    assert_eq!(banc.journal().len(), 2);
    assert!(banc.tournee().journal_repare.is_none());
}

#[test]
fn autre_fichier_sous_le_meme_identifiant_jamais_ecrase() {
    let banc = Banc::new();
    let id = banc.deposer(b"version du deposant", "a.txt");
    std::fs::write(banc.entree().join(format!("{id}.age")), b"autre chose").unwrap();
    let bilan = banc.tournee();
    assert!(bilan.remis.is_empty());
    assert_eq!(bilan.erreurs.len(), 1);
    assert_eq!(std::fs::read(banc.entree().join(format!("{id}.age"))).unwrap(), b"autre chose");
    assert!(noms(&banc.sortie()).contains(&format!("{id}.age")), "le dépôt reste en sortie");
    assert!(banc.journal().is_empty());
}

#[test]
fn journal_altere_aucune_remise() {
    let banc = Banc::new();
    banc.deposer(b"premier", "1.txt");
    banc.deposer(b"second", "2.txt");
    assert_eq!(banc.tournee().remis.len(), 2);
    let texte = std::fs::read_to_string(&banc.chemins.journal).unwrap();
    let premiere = texte.lines().next().unwrap().to_owned();
    std::fs::write(&banc.chemins.journal, texte.replacen(&premiere, &premiere.replacen("dupont", "durand", 1), 1))
        .unwrap();
    let id = banc.deposer(b"troisieme", "3.txt");
    let e = tournee(&banc.chemins, &banc.cle, 1).unwrap_err().to_string();
    assert!(e.contains("altéré") && e.contains("ligne 1"), "{e}");
    assert!(noms(&banc.sortie()).contains(&format!("{id}.age")));
}

#[cfg(unix)]
#[test]
fn liens_symboliques_jamais_suivis() {
    let banc = Banc::new();
    let secret = banc._dossier.path().join("cle_accuses");
    std::fs::write(&secret, b"SECRET-DU-FACTEUR").unwrap();
    std::fs::create_dir_all(banc.sortie()).unwrap();
    // Un contenu qui est un lien : jamais vu comme un dépôt.
    let id1 = "11111111111111111111111111111111";
    std::os::unix::fs::symlink(&secret, banc.sortie().join(format!("{id1}.age"))).unwrap();
    std::fs::write(banc.sortie().join(format!("{id1}.manifeste.age")), b"x").unwrap();
    // Un manifeste qui est un lien : refusé avant toute copie.
    let id2 = "22222222222222222222222222222222";
    std::fs::write(banc.sortie().join(format!("{id2}.age")), b"x").unwrap();
    std::os::unix::fs::symlink(&secret, banc.sortie().join(format!("{id2}.manifeste.age"))).unwrap();
    let bilan = banc.tournee();
    assert!(bilan.remis.is_empty());
    assert_eq!(bilan.erreurs.len(), 1, "{:?}", bilan.erreurs);
    assert!(noms(&banc.entree()).is_empty(), "rien n'a été copié");
    assert!(banc.journal().is_empty());
}

/// Date de modification `secondes` avant l'heure des tournées du banc.
fn vieillir(chemin: &Path, secondes: u64) {
    let quand = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_798_000_000 - secondes);
    std::fs::File::options().write(true).open(chemin).unwrap().set_modified(quand).unwrap();
}

#[test]
fn depot_interrompu_balaye_apres_une_heure_et_rien_d_autre() {
    let banc = Banc::new();
    let s = banc.sortie();
    // Un vrai dépôt terminé, vieux : remis, jamais balayé.
    let id = banc.deposer(b"facture", "facture.pdf");
    vieillir(&s.join(format!("{id}.manifeste.age")), 7200);
    vieillir(&s.join(format!("{id}.age")), 7200);
    let ecrire = |nom: &str, age: u64| {
        std::fs::write(s.join(nom), b"reste").unwrap();
        vieillir(&s.join(nom), age);
    };
    ecrire("11111111111111111111111111111111.age.partiel", 7200); // tué net : balayé
    ecrire("22222222222222222222222222222222.age.partiel", 60); // en cours : gardé
    ecrire("33333333333333333333333333333333.manifeste.age", 7200); // manifeste seul : balayé
    ecrire("33333333333333333333333333333333.transport", 7200); // marque seule : balayée
    ecrire("44444444444444444444444444444444.manifeste.age", 7200); // manifeste d'un dépôt qui finit : gardé
    ecrire("44444444444444444444444444444444.age.partiel", 10);
    ecrire("pas-un-identifiant.age.partiel", 7200); // nom inattendu : gardé
    std::fs::create_dir(s.join("55555555555555555555555555555555.age.partiel")).unwrap(); // dossier : gardé
    std::os::unix::fs::symlink("/etc/hostname", s.join("66666666666666666666666666666666.age.partiel")).unwrap();
    let bilan = banc.tournee();
    assert_eq!(bilan.remis.len(), 1);
    assert!(bilan.erreurs.is_empty() && bilan.dossiers_illisibles.is_empty(), "{bilan:?}");
    let balayes: Vec<&str> = bilan.balayes.iter().map(|(_, _, n)| n.as_str()).collect();
    assert_eq!(
        balayes,
        [
            "11111111111111111111111111111111.age.partiel",
            "33333333333333333333333333333333.manifeste.age",
            "33333333333333333333333333333333.transport"
        ]
    );
    assert!(bilan.balayes.iter().all(|(d, c, _)| d == "dupont" && c == "cabinet"));
    let restent = noms(&s);
    for garde in [
        "22222222222222222222222222222222.age.partiel",
        "44444444444444444444444444444444.manifeste.age",
        "44444444444444444444444444444444.age.partiel",
        "pas-un-identifiant.age.partiel",
        "55555555555555555555555555555555.age.partiel",
        "66666666666666666666666666666666.age.partiel",
    ] {
        assert!(restent.contains(garde), "{garde} effacé");
    }
    assert!(std::fs::read("/etc/hostname").is_ok(), "la cible du lien est intacte");
}

/// Relecture par IA du 23/12, H3 : un dépôt complet qui attend sa remise depuis des heures (client qui garde la
/// session ouverte) est tenu sous verrou partagé par sa session ; il n'est balayé qu'une fois la session partie.
#[test]
fn depot_tenu_par_une_session_jamais_balaye() {
    let banc = Banc::new();
    let s = banc.sortie();
    banc.deposer(b"facture", "facture.pdf"); // la boîte existe, comme sur un vrai serveur
    let nom = "77777777777777777777777777777777.age.partiel";
    std::fs::write(s.join(nom), b"complet, attend le renommage").unwrap();
    vieillir(&s.join(nom), 3 * 3600);
    let session = std::fs::File::open(s.join(nom)).unwrap();
    session.lock_shared().unwrap();
    let bilan = banc.tournee();
    assert!(bilan.balayes.is_empty(), "{:?}", bilan.balayes);
    assert!(noms(&s).contains(nom));
    drop(session);
    let bilan = banc.tournee();
    let balayes: Vec<&str> = bilan.balayes.iter().map(|(_, _, n)| n.as_str()).collect();
    assert_eq!(balayes, [nom]);
}

#[test]
fn depot_inacheve_ignore() {
    let banc = Banc::new();
    std::fs::create_dir_all(banc.sortie()).unwrap();
    std::fs::write(banc.sortie().join("33333333333333333333333333333333.age.partiel"), b"en cours").unwrap();
    std::fs::write(banc.sortie().join("pas-un-identifiant.age"), b"?").unwrap();
    let bilan = banc.tournee();
    assert!(bilan.remis.is_empty() && bilan.erreurs.is_empty() && bilan.retenus.is_empty());
}
