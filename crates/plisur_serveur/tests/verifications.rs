//! Vérifications de lancement (D8) et ouverture de session jusqu'au disque, sans privilèges.
//!
//! Linux seulement, comme le crate essayé.
#![cfg(target_os = "linux")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use plisur_protocole::drapeaux_ouverture::{CREATION, ECRITURE, TRONCATURE};
use plisur_protocole::{Attributs, Requete};
use plisur_serveur::*;
use plisur_sftp::servir;
use std::ffi::OsStr;
use std::io::{Cursor, Read};
use std::path::Path;

fn sftp() -> Option<&'static OsStr> {
    Some(OsStr::new(SOUS_SYSTEME_SFTP))
}

#[test]
fn seul_l_appel_de_sshd_pour_sftp_est_accepte() {
    assert_eq!(verifier_appel(["plisur-sftp", "-c", COMMANDE_FORCEE], sftp()), Ok(()));
    // Le nom sous lequel sshd lance le shell (« -plisur-sftp » pour un shell de connexion) n'a pas d'importance.
    assert_eq!(verifier_appel(["-plisur-sftp", "-c", COMMANDE_FORCEE], sftp()), Ok(()));
}

#[test]
fn shell_et_commandes_refuses() {
    let appels: [&[&str]; 8] = [
        &[],
        &["plisur-sftp"],
        &["-plisur-sftp"],
        &["plisur-sftp", "-c"],
        &["plisur-sftp", "-c", "/bin/sh"],
        &["plisur-sftp", "-c", "/usr/libexec/plisur/plisur-sftp; sh"],
        &["plisur-sftp", "-c", COMMANDE_FORCEE, "en-trop"],
        &["plisur-sftp", "-i", COMMANDE_FORCEE],
    ];
    for args in appels {
        assert_eq!(verifier_appel(args.iter(), sftp()), Err(Refus::Appel), "{args:?}");
    }
    for origine in [None, Some("ls -la"), Some("internal-sftp "), Some("/usr/lib/openssh/sftp-server"), Some("")] {
        assert_eq!(
            verifier_appel(["plisur-sftp", "-c", COMMANDE_FORCEE], origine.map(OsStr::new)),
            Err(Refus::PasSftp),
            "{origine:?}"
        );
    }
}

fn status(uids: &str) -> String {
    format!("Name:\tplisur-sftp\nUmask:\t0077\nState:\tR (running)\nUid:\t{uids}\nGid:\t1001\t1001\t1001\t1001\n")
}

#[test]
fn identite_du_processus() {
    assert_eq!(uid_depuis_status(&status("1001\t1001\t1001\t1001")), Ok(1001));
    assert_eq!(uid_depuis_status(&status("0\t0\t0\t0")), Err(Refus::Root));
    for uids in
        ["1001\t0\t1001\t1001", "0\t1001\t1001\t1001", "1001\t1001\t1001", "1001\t1001\t1001\t1001\t1", "x\t1\t1\t1"]
    {
        assert_eq!(uid_depuis_status(&status(uids)), Err(Refus::Identite), "{uids:?}");
    }
    assert_eq!(uid_depuis_status("Name:\tplisur-sftp\n"), Err(Refus::Identite));
}

#[test]
fn compte_d_apres_passwd() {
    let passwd = "root:x:0:0:root:/root:/bin/bash\n\
                  dupont:x:1001:1001::/srv/plisur/comptes/dupont:/usr/libexec/plisur/plisur-sftp\n\
                  ligne abimee\n\
                  double:x:1003:1003::/:/usr/sbin/nologin\n\
                  double2:x:1003:1003::/:/usr/sbin/nologin\n\
                  :x:1004:1004::/:/usr/sbin/nologin\n";
    assert_eq!(compte_depuis_passwd(passwd, 1001), Ok("dupont".to_owned()));
    assert_eq!(compte_depuis_passwd(passwd, 1002), Err(Refus::CompteInconnu));
    assert_eq!(compte_depuis_passwd(passwd, 1003), Err(Refus::CompteInconnu));
    assert_eq!(compte_depuis_passwd(passwd, 1004), Err(Refus::CompteInconnu));
}

struct Banc {
    _dossier: tempfile::TempDir,
    chemins: Chemins,
    identite: age::pq::Identity,
}

impl Banc {
    fn new() -> Self {
        let dossier = tempfile::tempdir().unwrap();
        let chemins = Chemins { config: dossier.path().join("etc"), comptes: dossier.path().join("comptes") };
        for sous in ["comptes", "relations", "destinataires"] {
            std::fs::create_dir_all(chemins.config.join(sous)).unwrap();
        }
        std::fs::create_dir_all(chemins.comptes.join("dupont/sortie/cabinet")).unwrap();
        let ecrire = |chemin: &str, texte: &str| std::fs::write(chemins.config.join(chemin), texte).unwrap();
        ecrire("comptes/dupont.txt", "# déposant\nreception = non\nplisur = non\ntaille_max_depot = 1048576\n");
        ecrire("relations/dupont.txt", "cabinet\n");
        ecrire("comptes/abime.txt", "reception = oui\n");
        let identite = age::pq::Identity::generate();
        ecrire("destinataires/cabinet.txt", &format!("{}\n", identite.to_public()));
        Banc { _dossier: dossier, chemins, identite }
    }
}

/// EXG-16 : au-delà de [`SESSIONS_MAX`] sessions ouvertes, le compte est refusé ; une session finie rend sa place.
#[test]
fn sessions_simultanees_limitees_par_compte() {
    let d = tempfile::tempdir().unwrap();
    let mut places: Vec<_> = (0..SESSIONS_MAX).map(|_| prendre_place(d.path()).unwrap()).collect();
    assert_eq!(prendre_place(d.path()).err(), Some(Refus::TropDeSessions));
    drop(places.remove(7));
    assert!(prendre_place(d.path()).is_ok());
    assert_eq!(prendre_place(&d.path().join("absent")).err(), Some(Refus::CompteInconnu));
}

#[test]
fn compte_sans_profil_ou_profil_abime_refuse() {
    let banc = Banc::new();
    for compte in ["inconnu", "abime", "../dupont", "dupont/..", ""] {
        assert_eq!(ouvrir_session(compte, &banc.chemins).err(), Some(Refus::CompteInconnu), "{compte:?}");
    }
}

fn fichiers(dossier: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dossier)
        .map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// De la configuration écrite par `plisur-admin` jusqu'au chiffré sur disque, par le même chemin que le programme.
#[test]
fn depot_de_bout_en_bout_avec_le_profil_du_compte() {
    let banc = Banc::new();
    let session = ouvrir_session("dupont", &banc.chemins).unwrap();
    let h = 0u32.to_be_bytes().to_vec();
    let contenu = b"facture de decembre".to_vec();
    let requetes = [
        Requete::Init { version: 3, extensions: vec![] },
        Requete::Open {
            id: 1,
            chemin: b"/envoyer/cabinet/facture.pdf".to_vec(),
            drapeaux: ECRITURE | CREATION | TRONCATURE,
            attrs: Attributs::default(),
        },
        Requete::Write { id: 2, handle: h.clone(), decalage: 0, donnees: contenu.clone() },
        Requete::Close { id: 3, handle: h },
    ];
    let entree: Vec<u8> = requetes.iter().flat_map(|r| r.encoder().unwrap()).collect();
    let fin = servir(&mut Cursor::new(entree), &mut Vec::new(), session);
    assert!(fin.arret.is_none(), "{:?}", fin.arret);
    assert_eq!((fin.bilan.remis, fin.bilan.abandonnes, fin.bilan.en_echec), (1, 0, 0));
    let sortie = banc.chemins.comptes.join("dupont/sortie/cabinet");
    let noms = fichiers(&sortie);
    assert_eq!(noms.len(), 2, "{noms:?}");
    let chiffre = noms.iter().find(|n| !n.contains("manifeste")).unwrap();
    let octets = std::fs::read(sortie.join(chiffre)).unwrap();
    let d = age::Decryptor::new(&octets[..]).unwrap();
    let mut r = d.decrypt(std::iter::once(&banc.identite as &dyn age::Identity)).unwrap();
    let mut clair = Vec::new();
    r.read_to_end(&mut clair).unwrap();
    assert_eq!(clair, contenu);
}

/// Le profil fixe la taille maximale (1 Mio pour « dupont ») : un dépôt plus gros est refusé et ne laisse rien.
#[test]
fn taille_maximale_du_profil_appliquee() {
    let banc = Banc::new();
    let session = ouvrir_session("dupont", &banc.chemins).unwrap();
    const BLOC: u64 = 32 * 1024;
    let mut requetes = vec![
        Requete::Init { version: 3, extensions: vec![] },
        Requete::Open {
            id: 1,
            chemin: b"/envoyer/cabinet/gros.bin".to_vec(),
            drapeaux: ECRITURE | CREATION | TRONCATURE,
            attrs: Attributs::default(),
        },
    ];
    // 33 blocs de 32 Kio : le dernier dépasse 1 Mio.
    for (id, i) in (2u32..).zip(0..33u64) {
        requetes.push(Requete::Write {
            id,
            handle: 0u32.to_be_bytes().to_vec(),
            decalage: i * BLOC,
            donnees: vec![0x5a; 32 * 1024],
        });
    }
    requetes.push(Requete::Close { id: 99, handle: 0u32.to_be_bytes().to_vec() });
    let entree: Vec<u8> = requetes.iter().flat_map(|r| r.encoder().unwrap()).collect();
    let fin = servir(&mut Cursor::new(entree), &mut Vec::new(), session);
    assert_eq!((fin.bilan.remis, fin.bilan.abandonnes), (0, 1), "{:?}", fin.bilan);
    let restes = fichiers(&banc.chemins.comptes.join("dupont/sortie/cabinet"));
    assert!(restes.is_empty(), "{restes:?}");
}

#[test]
fn transport_lu_dans_l_environnement_pose_par_sshd() {
    assert_eq!(transport_depuis_env(None), Ok(Transport::PostQuantique));
    assert_eq!(transport_depuis_env(Some(OsStr::new("classique"))), Ok(Transport::Classique));
    assert_eq!(transport_depuis_env(Some(OsStr::new("post-quantique"))), Ok(Transport::PostQuantique));
    for inconnu in ["", "Classique", "classique ", "pq"] {
        assert_eq!(transport_depuis_env(Some(OsStr::new(inconnu))), Err(Refus::Transport), "{inconnu:?}");
    }
}
