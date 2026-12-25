//! Le client en ligne de commande, de bout en bout : deux personnes créent leur identité, échangent leurs cartes,
//! comparent le même numéro de sécurité, se vérifient ; une clé qui change bloque l'envoi.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs)]

use std::path::Path;
use std::process::Command;

fn plisur(dossier: &Path, args: &[&str]) -> (bool, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_plisur"))
        .arg("--dossier")
        .arg(dossier)
        .args(args)
        .env_remove("PLISUR_DOSSIER")
        .output()
        .expect("plisur");
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn numero(sortie: &str) -> String {
    sortie.lines().nth(1).unwrap_or_default().to_owned()
}

#[test]
fn la_version_se_demande() {
    let d = tempfile::tempdir().unwrap();
    let (ok, sortie, _) = plisur(d.path(), &["--version"]);
    assert!(ok && sortie == format!("plisur {}\n", env!("CARGO_PKG_VERSION")), "{sortie}");
}

#[test]
fn deux_personnes_se_verifient_puis_une_cle_change() {
    let d = tempfile::tempdir().unwrap();
    let (alice, bob) = (d.path().join("alice"), d.path().join("bob"));
    assert!(plisur(&alice, &["identite", "creer", "--nom", "Alice Martin"]).0);
    let (ok, sortie, _) = plisur(&bob, &["identite", "creer", "--nom", "Cabinet Bob"]);
    assert!(ok && sortie.contains("Empreinte : "), "{sortie}");
    let (ok, _, e) = plisur(&bob, &["identite", "creer", "--nom", "Autre"]);
    assert!(!ok && e.contains("jamais remplacée"), "{e}");

    // Échange des cartes.
    for (moi, autre, fichier) in [(&alice, &bob, "carte_bob"), (&bob, &alice, "carte_alice")] {
        let (ok, carte, _) = plisur(autre, &["identite", "carte"]);
        assert!(ok && carte.starts_with("plisur-carte v1\n"), "{carte}");
        let f = d.path().join(fichier);
        std::fs::write(&f, carte).unwrap();
        let (ok, sortie, e) = plisur(moi, &["contact", "ajouter", f.to_str().unwrap()]);
        assert!(ok && sortie.contains("pas encore vérifié"), "{sortie}{e}");
    }

    // Le même numéro des deux côtés.
    let n_alice = numero(&plisur(&alice, &["contact", "numero", "Cabinet Bob"]).1);
    let n_bob = numero(&plisur(&bob, &["contact", "numero", "Alice Martin"]).1);
    assert_eq!(n_alice, n_bob);
    assert_eq!(n_alice.chars().filter(char::is_ascii_digit).count(), 60);

    // Un mauvais numéro est refusé ; le bon, lu par l'autre, vérifie.
    let faux = format!("1{}", n_bob.get(1..).unwrap());
    if faux != n_bob {
        let (ok, _, e) = plisur(&alice, &["contact", "verifier", "Cabinet Bob", &faux]);
        assert!(!ok && e.contains("ne correspond pas"), "{e}");
    }
    assert!(plisur(&alice, &["contact", "verifier", "Cabinet Bob", &n_bob]).0);
    let liste = plisur(&alice, &["contact", "lister"]).1;
    assert!(liste.starts_with("Cabinet Bob") && liste.contains("vérifié"), "{liste}");

    // Alice envoie un fichier à Bob ; Bob, qui a vérifié Alice, l'ouvre à l'identique.
    assert!(plisur(&bob, &["contact", "verifier", "Alice Martin", &n_alice]).0);
    let fichier = d.path().join("relevé décembre.pdf");
    std::fs::write(&fichier, b"%PDF-1.7 releve").unwrap();
    let boite = d.path().join("boite");
    let (ok, sortie, e) = plisur(
        &alice,
        &["envoyer", "Cabinet Bob", fichier.to_str().unwrap(), "--vers-dossier", boite.to_str().unwrap()],
    );
    assert!(ok && sortie.contains("envoi complet"), "{sortie}{e}");
    let recus = d.path().join("recus");
    let (ok, sortie, e) =
        plisur(&bob, &["ouvrir", "--depuis", boite.to_str().unwrap(), "--vers", recus.to_str().unwrap()]);
    assert!(ok && sortie.contains("OUVERT") && sortie.contains("de Alice Martin"), "{sortie}{e}");
    assert_eq!(std::fs::read(recus.join("relevé décembre.pdf")).unwrap(), b"%PDF-1.7 releve");
    assert!(plisur(&alice, &["envois"]).1.is_empty());

    // Bob change de poste (nouvelle identité) : la nouvelle carte bloque l'envoi chez Alice.
    let bob2 = d.path().join("bob2");
    assert!(plisur(&bob2, &["identite", "creer", "--nom", "Cabinet Bob"]).0);
    let f = d.path().join("carte_bob2");
    std::fs::write(&f, plisur(&bob2, &["identite", "carte"]).1).unwrap();
    let (ok, sortie, _) = plisur(&alice, &["contact", "ajouter", f.to_str().unwrap()]);
    assert!(ok && sortie.contains("ATTENTION"), "{sortie}");
    assert!(plisur(&alice, &["contact", "lister"]).1.contains("CLÉ CHANGÉE"));
    // L'ancien numéro ne vaut plus.
    let (ok, _, _) = plisur(&alice, &["contact", "verifier", "Cabinet Bob", &n_bob]);
    assert!(!ok);
}

#[test]
fn erreurs_dites_avec_quoi_faire() {
    let d = tempfile::tempdir().unwrap();
    let (ok, _, e) = plisur(d.path(), &["identite", "carte"]);
    assert!(!ok && e.contains("plisur identite creer"), "{e}");
    let (ok, _, e) = plisur(d.path(), &["n'importe", "quoi"]);
    assert!(!ok && e.contains("usage"), "{e}");
    assert!(plisur(d.path(), &["identite", "creer", "--nom", "Zoé"]).0);
    let (ok, _, e) = plisur(d.path(), &["contact", "numero", "Inconnu"]);
    assert!(!ok && e.contains("ajoutez d'abord sa carte"), "{e}");
}
