//! Tests du stockage sur disque : le clair ne touche jamais le disque, les dépôts incomplets ne laissent rien, le
//! mode B refuse tout fichier qui n'est pas chiffré uniquement pour des clés post-quantiques.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    missing_docs
)]

use plisur_protocole::drapeaux_ouverture::{CREATION, ECRITURE, TRONCATURE};
use plisur_protocole::{Attributs, CodeStatut, Requete};
use plisur_sftp::{Depot, DepotTermine, Droits, Lecture, Manifeste, Session, Stockage, Zone, servir};
use plisur_stockage::*;
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

const MARQUE: &[u8] = b"SECRET-EN-CLAIR-QUI-NE-DOIT-JAMAIS-TOUCHER-LE-DISQUE";

struct Banc {
    _dossier: tempfile::TempDir,
    comptes: PathBuf,
    config: PathBuf,
    identite: age::pq::Identity,
}

impl Banc {
    fn new() -> Self {
        let dossier = tempfile::tempdir().unwrap();
        let comptes = dossier.path().join("comptes");
        let config = dossier.path().join("config");
        std::fs::create_dir_all(config.join("relations")).unwrap();
        std::fs::create_dir_all(config.join("destinataires")).unwrap();
        std::fs::create_dir_all(comptes.join("dupont/sortie/cabinet")).unwrap();
        std::fs::write(config.join("relations/dupont.txt"), "# relations de dupont\ncabinet\n").unwrap();
        let identite = age::pq::Identity::generate();
        std::fs::write(config.join("destinataires/cabinet.txt"), format!("{}\n", identite.to_public())).unwrap();
        Banc { _dossier: dossier, comptes, config, identite }
    }

    fn stockage(&self) -> StockageDisque {
        StockageDisque::new("dupont", &self.comptes, Configuration::new(&self.config)).unwrap()
    }

    fn sortie(&self) -> PathBuf {
        self.comptes.join("dupont/sortie/cabinet")
    }

    fn fichiers_sortie(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.sortie())
            .map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    fn dechiffrer(&self, chemin: &Path) -> Vec<u8> {
        let d = age::Decryptor::new(std::fs::File::open(chemin).unwrap()).unwrap();
        let mut r = d.decrypt(std::iter::once(&self.identite as &dyn age::Identity)).unwrap();
        let mut clair = Vec::new();
        r.read_to_end(&mut clair).unwrap();
        clair
    }
}

fn tous_les_fichiers(racine: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(racine).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            v.extend(tous_les_fichiers(&p));
        } else {
            v.push(p);
        }
    }
    v
}

fn contient(foin: &[u8], aiguille: &[u8]) -> bool {
    foin.windows(aiguille.len()).any(|w| w == aiguille)
}

fn manifeste(nom: &str, taille: u64) -> Manifeste {
    Manifeste { nom: nom.into(), taille, date_modification: Some(1_798_156_800) }
}

#[test]
fn mode_a_chiffre_au_fil_de_l_eau_et_ecrit_le_manifeste() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    assert!(s.relation_active(Zone::Envoyer, "cabinet").unwrap());
    assert!(!s.relation_active(Zone::Envoyer, "autre").unwrap());
    let mut clair = Vec::new();
    for i in 0..50u8 {
        clair.extend_from_slice(MARQUE);
        clair.push(i);
    }
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    for morceau in clair.chunks(37) {
        d.ecrire(morceau).unwrap();
    }
    let t = d.terminer().unwrap();
    assert_eq!(banc.fichiers_sortie().len(), 1, "seul le contenu partiel existe avant la remise");
    t.remettre(&manifeste("bilan.pdf", clair.len() as u64)).unwrap();

    let fichiers = banc.fichiers_sortie();
    assert_eq!(fichiers.len(), 2, "{fichiers:?}");
    let contenu = fichiers.iter().find(|f| !f.contains("manifeste")).unwrap();
    let id = contenu.strip_suffix(".age").unwrap();
    assert_eq!(id.len(), 32, "identifiant aléatoire de 128 bits");
    assert!(fichiers.contains(&format!("{id}.manifeste.age")));

    assert_eq!(banc.dechiffrer(&banc.sortie().join(contenu)), clair);
    let texte = String::from_utf8(banc.dechiffrer(&banc.sortie().join(format!("{id}.manifeste.age")))).unwrap();
    let empreinte: String = Sha256::digest(&clair).iter().map(|o| format!("{o:02x}")).collect();
    assert!(texte.starts_with(MANIFESTE_VERSION), "{texte}");
    for attendu in [
        "mode: A".to_owned(),
        "nom: bilan.pdf".to_owned(),
        format!("taille: {}", clair.len()),
        format!("sha256: {empreinte}"),
        "deposant: dupont".to_owned(),
        "destinataire: cabinet".to_owned(),
        "modifie_le: 1798156800".to_owned(),
    ] {
        assert!(texte.lines().any(|l| l == attendu), "{attendu} absent de\n{texte}");
    }
    // Le clair ne touche jamais le disque, ni le nom d'origine.
    for f in tous_les_fichiers(&banc.comptes) {
        let octets = std::fs::read(&f).unwrap();
        assert!(!contient(&octets, MARQUE), "clair trouvé dans {f:?}");
        assert!(!contient(&octets, b"bilan.pdf"), "nom d'origine trouvé dans {f:?}");
    }
}

#[test]
fn depot_par_la_derogation_marque_pour_le_facteur_et_le_destinataire() {
    let banc = Banc::new();
    // Port principal : aucune marque, aucune ligne de transport.
    let mut s = banc.stockage();
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(b"pq").unwrap();
    d.terminer().unwrap().remettre(&manifeste("pq.txt", 2)).unwrap();
    assert!(banc.fichiers_sortie().iter().all(|f| !f.ends_with(SUFFIXE_TRANSPORT)));
    for f in banc.fichiers_sortie().iter().filter(|f| f.ends_with(".manifeste.age")) {
        let texte = String::from_utf8(banc.dechiffrer(&banc.sortie().join(f))).unwrap();
        assert!(!texte.contains("transport"), "{texte}");
    }
    // Dérogation D9 : la marque en clair pour le facteur, la ligne dans le manifeste chiffré pour le destinataire.
    let avant = banc.fichiers_sortie();
    let mut s = banc.stockage().avec_transport(Transport::Classique);
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(b"classique").unwrap();
    d.terminer().unwrap().remettre(&manifeste("c.txt", 9)).unwrap();
    let nouveaux: Vec<String> = banc.fichiers_sortie().into_iter().filter(|f| !avant.contains(f)).collect();
    assert_eq!(nouveaux.len(), 3, "{nouveaux:?}");
    let marque = nouveaux.iter().find(|f| f.ends_with(SUFFIXE_TRANSPORT)).unwrap();
    let id = marque.strip_suffix(SUFFIXE_TRANSPORT).unwrap();
    assert_eq!(std::fs::read_to_string(banc.sortie().join(marque)).unwrap(), MARQUE_CLASSIQUE);
    let texte = String::from_utf8(banc.dechiffrer(&banc.sortie().join(format!("{id}.manifeste.age")))).unwrap();
    assert!(texte.lines().any(|l| l == "transport: classique"), "{texte}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(banc.sortie().join(marque)).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o640, "lisible par le facteur seul");
    }
}

#[test]
fn depot_abandonne_ou_supprime_ne_laisse_rien() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(MARQUE).unwrap();
    d.abandonner();
    assert!(banc.fichiers_sortie().is_empty());
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(MARQUE).unwrap();
    d.terminer().unwrap().abandonner();
    assert!(banc.fichiers_sortie().is_empty());
}

/// Relecture par IA du 23/12, H3 : tant qu'une session tient un dépôt, en cours ou complet en attente de sa
/// remise, son `.age.partiel` porte un verrou partagé ; le facteur ne balaie que sous verrou exclusif.
#[cfg(unix)]
#[test]
fn depot_tenu_par_la_session_porte_un_verrou() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    let libre = || {
        let nom = banc.fichiers_sortie().into_iter().find(|n| n.ends_with(".age.partiel")).unwrap();
        let f = std::fs::File::open(banc.sortie().join(nom)).unwrap();
        f.try_lock().is_ok()
    };
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(MARQUE).unwrap();
    assert!(!libre(), "dépôt en cours : verrouillé");
    let termine = d.terminer().unwrap();
    assert!(!libre(), "dépôt complet qui attend sa remise : toujours verrouillé");
    termine.remettre(&manifeste("x", u64::try_from(MARQUE.len()).unwrap())).unwrap();
    assert!(banc.fichiers_sortie().iter().all(|n| !n.ends_with(".partiel")), "{:?}", banc.fichiers_sortie());
}

/// Relecture par IA du 23/12, B2 : une boîte créée par la session, sans le groupe du facteur, garderait le dépôt pour
/// toujours alors que le client a lu « OK ».
#[test]
fn sans_boite_de_relation_le_depot_est_refuse() {
    let banc = Banc::new();
    std::fs::remove_dir(banc.sortie()).unwrap();
    let mut s = banc.stockage();
    assert!(s.ouvrir_depot(Zone::Envoyer, "cabinet").is_err());
    assert!(!banc.sortie().exists(), "la session n'en crée pas");
}

#[test]
fn taille_incoherente_refusee() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    let mut d = s.ouvrir_depot(Zone::Envoyer, "cabinet").unwrap();
    d.ecrire(b"abc").unwrap();
    assert!(d.terminer().unwrap().remettre(&manifeste("x", 4)).is_err());
    assert!(banc.fichiers_sortie().is_empty());
}

#[test]
fn destinataire_sans_cle_ou_avec_cle_classique_refuse() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    assert!(s.ouvrir_depot(Zone::Envoyer, "inconnu").is_err());
    // Boîtes présentes : seul le fichier de clé peut faire refuser.
    for nom in ["classique", "vide"] {
        std::fs::create_dir(banc.comptes.join("dupont/sortie").join(nom)).unwrap();
    }
    std::fs::write(
        banc.config.join("destinataires/classique.txt"),
        "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p\n",
    )
    .unwrap();
    assert!(s.ouvrir_depot(Zone::Envoyer, "classique").is_err());
    std::fs::write(banc.config.join("destinataires/vide.txt"), "# rien\n").unwrap();
    assert!(s.ouvrir_depot(Zone::Envoyer, "vide").is_err());
    assert!(s.ouvrir_depot(Zone::Envoyer, "../dupont").is_err());
    assert!(!banc.comptes.join("dupont/sortie").join("inconnu").exists());
}

fn chiffre_pq(banc: &Banc, clair: &[u8]) -> Vec<u8> {
    let r = banc.identite.to_public();
    let e = age::Encryptor::with_recipients(std::iter::once(&r as &dyn age::Recipient)).unwrap();
    let mut sortie = Vec::new();
    let mut w = e.wrap_output(&mut sortie).unwrap();
    w.write_all(clair).unwrap();
    w.finish().unwrap();
    sortie
}

#[test]
fn mode_b_accepte_un_fichier_age_post_quantique_tel_quel() {
    let banc = Banc::new();
    let chiffre = chiffre_pq(&banc, MARQUE);
    assert!(matches!(verifier_entete_pq(&chiffre), EntetePq::Conforme(_)));
    let mut s = banc.stockage();
    let mut d = s.ouvrir_depot(Zone::Plisur, "cabinet").unwrap();
    for morceau in chiffre.chunks(7) {
        d.ecrire(morceau).unwrap();
    }
    d.terminer().unwrap().remettre(&manifeste("x.age", chiffre.len() as u64)).unwrap();
    let contenu = banc.fichiers_sortie().into_iter().find(|f| !f.contains("manifeste")).unwrap();
    assert_eq!(std::fs::read(banc.sortie().join(contenu)).unwrap(), chiffre);
}

#[test]
fn mode_b_refuse_un_fichier_classique_ou_qui_n_est_pas_age() {
    let banc = Banc::new();
    let mut s = banc.stockage();
    for faux in [
        b"age-encryption.org/v1\n-> X25519 abc\nYWJj\n--- xyz\npayload".as_slice(),
        b"age-encryption.org/v1\n-> scrypt abc 18\nYWJj\n--- xyz\npayload",
        b"age-encryption.org/v1\n-> abc-grease\n--- xyz\npayload",
        b"PK\x03\x04 ceci est un zip",
    ] {
        let mut d = s.ouvrir_depot(Zone::Plisur, "cabinet").unwrap();
        let mut refuse = false;
        for morceau in faux.chunks(5) {
            if let Err(e) = d.ecrire(morceau) {
                assert_eq!(e.code, CodeStatut::PermissionDenied);
                refuse = true;
                break;
            }
        }
        assert!(refuse, "accepté : {:?}", String::from_utf8_lossy(faux));
        d.abandonner();
    }
    // Un fichier coupé avant la fin de l'en-tête est refusé à la fermeture.
    let mut d = s.ouvrir_depot(Zone::Plisur, "cabinet").unwrap();
    d.ecrire(b"age-encryption.org/v1\n-> mlkem768x25519 abc\n").unwrap();
    assert!(d.terminer().is_err());
    assert!(banc.fichiers_sortie().is_empty());
}

#[test]
fn lecture_des_fichiers_recus() {
    let banc = Banc::new();
    let entree = banc.comptes.join("dupont/entree");
    std::fs::create_dir_all(&entree).unwrap();
    let donnees: Vec<u8> = (0..=255u8).cycle().take(100_000).collect();
    std::fs::write(entree.join("a1b2.age"), &donnees).unwrap();
    std::fs::write(entree.join("c3d4.age.partiel"), b"en cours").unwrap();
    std::fs::create_dir(entree.join("sous-dossier")).unwrap();
    let mut s = banc.stockage();
    let liste = s.lister(Zone::Recus).unwrap();
    assert_eq!(liste.iter().map(|f| f.nom.as_str()).collect::<Vec<_>>(), ["a1b2.age"]);
    assert_eq!(liste[0].taille, 100_000);
    assert!(s.lister(Zone::Accuses).unwrap().is_empty(), "dossier absent : liste vide");
    let (mut l, info) = s.ouvrir_lecture(Zone::Recus, "a1b2.age").unwrap();
    assert_eq!(info.taille, 100_000);
    let mut lu = Vec::new();
    loop {
        let morceau = l.lire(lu.len() as u64, 65_536).unwrap();
        if morceau.is_empty() {
            break;
        }
        lu.extend(morceau);
    }
    assert_eq!(lu, donnees);
    for nom in ["c3d4.age.partiel", "sous-dossier", "../entree/a1b2.age", "absent"] {
        assert!(s.ouvrir_lecture(Zone::Recus, nom).is_err(), "{nom}");
    }
    assert!(s.ouvrir_lecture(Zone::Envoyer, "a1b2.age").is_err());
}

#[cfg(unix)]
#[test]
fn lien_symbolique_ni_liste_ni_ouvert() {
    let banc = Banc::new();
    let entree = banc.comptes.join("dupont/entree");
    std::fs::create_dir_all(&entree).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", entree.join("passwd")).unwrap();
    let mut s = banc.stockage();
    assert!(s.lister(Zone::Recus).unwrap().is_empty());
    assert!(s.ouvrir_lecture(Zone::Recus, "passwd").is_err());
}

/// De bout en bout : un client SFTP dépose à la façon de WinSCP, le destinataire déchiffre.
#[test]
fn session_sftp_complete_jusqu_au_disque() {
    let banc = Banc::new();
    let droits = Droits {
        compte: "dupont".into(),
        destinataires: BTreeSet::from(["cabinet".to_owned()]),
        reception: true,
        mode_plisur: true,
        taille_max_depot: 1 << 30,
    };
    let session = Session::new(banc.stockage(), droits);
    let h = 0u32.to_be_bytes().to_vec();
    let requetes = [
        Requete::Init { version: 3, extensions: vec![] },
        Requete::Open {
            id: 1,
            chemin: b"/envoyer/cabinet/bilan.pdf.filepart".to_vec(),
            drapeaux: ECRITURE | CREATION | TRONCATURE,
            attrs: Attributs::default(),
        },
        Requete::Write { id: 2, handle: h.clone(), decalage: 0, donnees: MARQUE.to_vec() },
        Requete::Close { id: 3, handle: h },
        Requete::Rename {
            id: 4,
            ancien: b"/envoyer/cabinet/bilan.pdf.filepart".to_vec(),
            nouveau: b"/envoyer/cabinet/bilan.pdf".to_vec(),
        },
    ];
    let entree: Vec<u8> = requetes.iter().flat_map(|r| r.encoder().unwrap()).collect();
    let fin = servir(&mut Cursor::new(entree), &mut Vec::new(), session);
    assert!(fin.arret.is_none(), "{:?}", fin.arret);
    assert_eq!(fin.bilan.remis, 1);
    let fichiers = banc.fichiers_sortie();
    let contenu = fichiers.iter().find(|f| !f.contains("manifeste")).unwrap();
    assert_eq!(banc.dechiffrer(&banc.sortie().join(contenu)), MARQUE);
    let id = contenu.strip_suffix(".age").unwrap();
    let texte = String::from_utf8(banc.dechiffrer(&banc.sortie().join(format!("{id}.manifeste.age")))).unwrap();
    assert!(texte.lines().any(|l| l == "nom: bilan.pdf"), "{texte}");
}

/// Un vrai fichier age post-quantique, calculé une fois pour toutes les itérations.
fn vrai_chiffre() -> &'static [u8] {
    static CHIFFRE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    CHIFFRE.get_or_init(|| {
        let r = age::pq::Identity::generate().to_public();
        let e = age::Encryptor::with_recipients(std::iter::once(&r as &dyn age::Recipient)).unwrap();
        let mut sortie = Vec::new();
        let mut w = e.wrap_output(&mut sortie).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        sortie
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// N'importe quels octets : jamais de panique, et un refus ou une attente, jamais une acceptation sans stanza
    /// post-quantique.
    #[test]
    fn entete_quelconque(octets in proptest::collection::vec(any::<u8>(), 0..512)) {
        if let EntetePq::Conforme(n) = verifier_entete_pq(&octets) {
            let entete = String::from_utf8_lossy(&octets[..n]);
            prop_assert!(entete.contains("-> mlkem768x25519"));
        }
    }

    /// Tout préfixe d'un vrai en-tête est « incomplet », jusqu'à l'en-tête entier.
    #[test]
    fn prefixes_d_un_vrai_entete(coupe in 0usize..8192) {
        let chiffre = vrai_chiffre();
        let EntetePq::Conforme(n) = verifier_entete_pq(chiffre) else { panic!("en-tête réel refusé") };
        let k = coupe % (n + 1);
        let attendu = if k == n { EntetePq::Conforme(n) } else { EntetePq::Incomplet };
        prop_assert_eq!(verifier_entete_pq(&chiffre[..k]), attendu);
    }
}
