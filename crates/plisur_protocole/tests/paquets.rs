//! Tests du protocole : aller-retour de chaque paquet, entrées hostiles, découpage du flux.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    missing_docs
)]

use plisur_protocole::*;
use proptest::prelude::*;

fn corps(paquet: &[u8]) -> &[u8] {
    &paquet[4..]
}

fn attrs_quelconques() -> impl Strategy<Value = Attributs> {
    (
        proptest::option::of(any::<u64>()),
        proptest::option::of((any::<u32>(), any::<u32>())),
        proptest::option::of(any::<u32>()),
        proptest::option::of((any::<u32>(), any::<u32>())),
        proptest::collection::vec(
            (proptest::collection::vec(any::<u8>(), 0..16), proptest::collection::vec(any::<u8>(), 0..16)),
            0..4,
        ),
    )
        .prop_map(|(taille, uid_gid, permissions, dates, extensions)| Attributs {
            taille,
            uid_gid,
            permissions,
            dates,
            extensions,
        })
}

fn octets(max: usize) -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(any::<u8>(), 0..max)
}

fn requete_quelconque() -> impl Strategy<Value = Requete> {
    prop_oneof![
        (any::<u32>(), octets(64), any::<u32>(), attrs_quelconques())
            .prop_map(|(id, chemin, drapeaux, attrs)| Requete::Open { id, chemin, drapeaux, attrs }),
        (any::<u32>(), octets(32)).prop_map(|(id, handle)| Requete::Close { id, handle }),
        (any::<u32>(), octets(32), any::<u64>(), any::<u32>())
            .prop_map(|(id, handle, decalage, longueur)| Requete::Read { id, handle, decalage, longueur }),
        (any::<u32>(), octets(32), any::<u64>(), octets(2048))
            .prop_map(|(id, handle, decalage, donnees)| Requete::Write { id, handle, decalage, donnees }),
        (any::<u32>(), octets(64)).prop_map(|(id, chemin)| Requete::Opendir { id, chemin }),
        (any::<u32>(), octets(64), attrs_quelconques()).prop_map(|(id, chemin, attrs)| Requete::Setstat {
            id,
            chemin,
            attrs
        }),
        (any::<u32>(), octets(64), octets(64)).prop_map(|(id, ancien, nouveau)| Requete::Rename {
            id,
            ancien,
            nouveau
        }),
        (any::<u32>(), octets(64)).prop_map(|(id, chemin)| Requete::Realpath { id, chemin }),
        (any::<u32>(), "[a-z@.]{1,30}", octets(64)).prop_map(|(id, nom, donnees)| Requete::Extended {
            id,
            nom,
            donnees
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn aller_retour_des_requetes(r in requete_quelconque()) {
        let paquet = r.encoder().unwrap();
        prop_assert_eq!(Requete::decoder(corps(&paquet)).unwrap(), r);
    }

    /// Aucune entrée, même aléatoire, ne fait paniquer le décodeur.
    #[test]
    fn decodeur_ne_panique_jamais(o in octets(512)) {
        let _ = Requete::decoder(&o);
        let _ = Reponse::decoder(&o);
        let _ = Requete::id_brut(&o);
        let _ = valider_chemin(&o);
    }

    /// Un paquet valide tronqué à n'importe quelle longueur est refusé proprement. (Les données d'une requête
    /// `EXTENDED` sont opaques et de longueur libre : seule sa partie structurée est concernée.)
    #[test]
    fn troncature_refusee(r in requete_quelconque(), coupe in 0usize..4096) {
        let paquet = r.encoder().unwrap();
        let c = corps(&paquet);
        let structure = match &r {
            Requete::Extended { nom, .. } => 1 + 4 + 4 + nom.len(),
            _ => c.len(),
        };
        if coupe < structure {
            prop_assert!(Requete::decoder(&c[..coupe]).is_err());
        }
    }

    #[test]
    fn chemins_valides_sans_remontee(o in octets(300)) {
        if let Ok(composants) = valider_chemin(&o) {
            for c in composants {
                prop_assert!(c != ".." && c != "." && !c.is_empty() && !c.contains('/'));
                prop_assert!(!c.chars().any(|x| x.is_control() || x == '\\'));
            }
        }
    }
}

#[test]
fn aller_retour_des_reponses() {
    let reponses = vec![
        Reponse::Version { version: VERSION_SFTP, extensions: vec![] },
        Reponse::statut(7, CodeStatut::PermissionDenied, "refusé"),
        Reponse::Handle { id: 1, handle: b"h1".to_vec() },
        Reponse::Data { id: 2, donnees: vec![1, 2, 3] },
        Reponse::Name {
            id: 3,
            entrees: vec![EntreeNom {
                nom: b"envoyer".to_vec(),
                nom_long: b"drwx------ envoyer".to_vec(),
                attrs: Attributs { permissions: Some(0o040700), ..Default::default() },
            }],
        },
        Reponse::Attrs { id: 4, attrs: Attributs { taille: Some(42), ..Default::default() } },
        Reponse::ExtendedReply { id: 5, donnees: vec![9] },
    ];
    for r in reponses {
        let p = r.encoder().unwrap();
        assert_eq!(Reponse::decoder(corps(&p)).unwrap(), r);
    }
}

#[test]
fn init_avec_extensions() {
    let r = Requete::Init { version: 3, extensions: vec![("posix-rename@openssh.com".into(), "1".into())] };
    let p = r.encoder().unwrap();
    assert_eq!(Requete::decoder(corps(&p)).unwrap(), r);
    assert_eq!(Requete::id_brut(corps(&p)), None);
}

#[test]
fn entrees_hostiles() {
    // Type inconnu : OP_UNSUPPORTED, pas de panique.
    assert_eq!(Requete::decoder(&[99, 0, 0, 0, 1]), Err(ErreurDecodage::TypeInconnu(99)));
    // Chaîne annoncée de 4 Gio : refusée sans allocation.
    assert_eq!(Requete::decoder(&[17, 0, 0, 0, 1, 0xff, 0xff, 0xff, 0xff]), Err(ErreurDecodage::ChaineTropLongue));
    // Octets en trop après le dernier champ.
    let mut p = Requete::Stat { id: 1, chemin: b"/a".to_vec() }.encoder().unwrap();
    p.push(0);
    assert_eq!(Requete::decoder(corps(&p)), Err(ErreurDecodage::OctetsEnTrop));
    // L'identifiant reste lisible pour répondre BAD_MESSAGE à la bonne requête.
    assert_eq!(Requete::id_brut(corps(&p)), Some(1));
    // Drapeaux d'attributs inconnus.
    let mut e = vec![14, 0, 0, 0, 2, 0, 0, 0, 1, b'x'];
    e.extend_from_slice(&0x4000_0000u32.to_be_bytes());
    assert_eq!(Requete::decoder(&e), Err(ErreurDecodage::DrapeauxAttributsInconnus(0x4000_0000)));
}

#[test]
fn chemins_hostiles() {
    assert_eq!(valider_chemin(b"/envoyer/cabinet/bilan.pdf").unwrap(), vec!["envoyer", "cabinet", "bilan.pdf"]);
    assert_eq!(valider_chemin(b"").unwrap(), Vec::<&str>::new());
    assert_eq!(valider_chemin(b"/./envoyer//cabinet/").unwrap(), vec!["envoyer", "cabinet"]);
    assert_eq!(valider_chemin(b"/envoyer/../../etc/passwd"), Err(CheminInvalide::RemonteeInterdite));
    // Octet nul (Wing FTP, CVE-2025-47812).
    assert_eq!(valider_chemin(b"/envoyer/a\0.lua"), Err(CheminInvalide::CaractereInterdit));
    assert_eq!(valider_chemin(b"/envoyer/a\\..\\b"), Err(CheminInvalide::CaractereInterdit));
    assert_eq!(valider_chemin(b"/envoyer/a\nb"), Err(CheminInvalide::CaractereInterdit));
    assert_eq!(valider_chemin(&[b'/', 0xff, 0xfe]), Err(CheminInvalide::NonUtf8));
    assert_eq!(valider_chemin(&vec![b'a'; 4097]), Err(CheminInvalide::TropLong));
    assert_eq!(valider_chemin(&vec![b'a'; 256]), Err(CheminInvalide::ComposantTropLong));
    // Caractère de contrôle Unicode (U+0085, NEL).
    assert_eq!(valider_chemin("/a\u{85}b".as_bytes()), Err(CheminInvalide::CaractereInterdit));
    assert_eq!(valider_composant(".."), Err(CheminInvalide::NomInvalide));
    assert_eq!(valider_composant("bilan.filepart").unwrap(), "bilan.filepart");
}

#[test]
fn decoupage_du_flux() {
    let a = Requete::Realpath { id: 1, chemin: b".".to_vec() }.encoder().unwrap();
    let b = Requete::Close { id: 2, handle: b"h".to_vec() }.encoder().unwrap();
    let mut flux: Vec<u8> = a.clone();
    flux.extend_from_slice(&b);
    let mut lecteur = flux.as_slice();
    assert_eq!(lire_paquet(&mut lecteur).unwrap().unwrap(), corps(&a));
    assert_eq!(lire_paquet(&mut lecteur).unwrap().unwrap(), corps(&b));
    assert!(lire_paquet(&mut lecteur).unwrap().is_none());

    // Paquet annoncé trop grand : refusé avant allocation.
    let mut trop = (u32::try_from(TAILLE_MAX_PAQUET).unwrap() + 1).to_be_bytes().to_vec();
    trop.push(1);
    assert!(matches!(lire_paquet(&mut trop.as_slice()), Err(ErreurTrame::TropGrand(_))));
    // Longueur nulle.
    assert!(matches!(lire_paquet(&mut [0u8, 0, 0, 0].as_slice()), Err(ErreurTrame::Vide)));
    // Coupure au milieu de l'en-tête ou du corps.
    assert!(matches!(lire_paquet(&mut [0u8, 0].as_slice()), Err(ErreurTrame::FinInattendue)));
    assert!(matches!(lire_paquet(&mut [0u8, 0, 0, 5, 1].as_slice()), Err(ErreurTrame::FinInattendue)));
}

#[test]
fn ecrire_un_paquet_trop_grand_est_refuse() {
    let r = Requete::Write { id: 1, handle: vec![], decalage: 0, donnees: vec![0; TAILLE_MAX_PAQUET] };
    assert_eq!(r.encoder(), Err(ErreurDecodage::Depassement));
}
