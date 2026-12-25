//! Images des écrans de Plisur **sans fenêtre ni affichage** : le rendu logiciel de Slint dessine la vraie interface
//! dans une image, avec les polices du système, sur un poste de démonstration (aucun fichier lu, aucun réseau). Pour
//! vérifier la mise en page (texte coupé, débordement, colonnes) à plusieurs tailles et échelles, en clair et en
//! sombre, sans toucher à l'écran de personne.
//!
//! ```text
//! cargo run -p plisur_interface --example rendu_ecrans -- <dossier de sortie> [largeur hauteur échelle]…
//! ```
//!
//! Sans taille : 1100 × 700 à 100 % et 800 × 600 à 150 %. Une image par onglet, par taille et par thème :
//! `<onglet>_<largeur>x<hauteur>_<échelle>_<thème>.png`.
// Outil de développement, jamais livré : tailles d'images bornées par ce qu'on lui demande.
#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, missing_docs)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use plisur_client::accuses::Remise;
use plisur_client::envoi::Resume;
use plisur_client::historique::Recu;
use plisur_interface::{AccuseVu, ContactVu, FenetrePlisur, Vue, montrer};
use slint::ComponentHandle as _;
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};

struct Plateforme {
    fenetre: Rc<MinimalSoftwareWindow>,
}

impl Platform for Plateforme {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.fenetre.clone())
    }
}

/// Les écrans : nom, page, onglet, coffre rempli.
const ECRANS: [(&str, i32, i32, bool); 13] = [
    ("accueil", 0, 0, true),
    ("coffre_vide", 1, 0, false),
    ("coffre", 1, 0, true),
    ("envoyer", 2, 0, true),
    ("recus", 2, 1, true),
    ("envoyes", 2, 2, true),
    ("accuses", 2, 3, true),
    ("contacts", 2, 4, true),
    ("serveur", 2, 5, true),
    ("cle", 3, 0, true),
    ("premier_lancement", 0, 0, false),
    ("echanger_sans_serveur", 2, 0, false),
    ("envoyer_sans_serveur", 2, 0, false),
];

fn contenu() -> plisur_client::coffre::Contenu {
    let element = |i: u64, nom: &str, taille: u64| plisur_client::coffre::Element {
        id: format!("{i:032x}"),
        nom: nom.into(),
        taille,
        dossier: String::new(),
        range_le: 1_798_000_000 + i * 7_300,
        sha256: String::new(),
    };
    plisur_client::coffre::Contenu {
        elements: vec![
            element(4, "Contrat de location signé.pdf", 482_113),
            element(3, "Photos de famille 2026.zip", 734_003_200),
            element(2, "Relevé bancaire novembre.pdf", 96_400),
            element(1, "Passeport.jpg", 2_310_144),
        ],
        dossiers: vec!["Factures".into(), "Factures/2026".into(), "Voyages".into()],
        illisibles: 0,
    }
}

/// Un poste de démonstration : des reçus nouveaux et ouverts, un reçu sans protection post-quantique, un programme
/// reçu, des envois dans chaque état, des accusés, des contacts, le kit encore sur le poste.
fn demonstration() -> Vue {
    let recu = |i: u64, nom: &str, de: &str, mode_a: bool, classique: bool| Recu {
        le: 1_798_000_000 + i * 5_400,
        chemin: PathBuf::from(format!("C:\\Users\\cabinet\\Documents\\Plisur - reçus\\{nom}")),
        de: de.into(),
        taille: 420_000 * i,
        envoi: format!("{i:032x}"),
        mode_a,
        classique,
        envoye_le: Some(1_797_990_000 + i * 5_400),
    };
    let envoi = |i: u64, nom: &str, deposes: u64, morceaux: u64, termine: bool| Resume {
        id: format!("{:032x}", 100 + i),
        pour: if i.is_multiple_of(2) { "Atelier Dupont".into() } else { "Cabinet Morel".into() },
        nom: nom.into(),
        taille: 1_300_000 * i,
        cree_le: 1_798_000_000 + i * 3_600,
        deposes,
        morceaux,
        termine,
        compte: Some("dupont".into()),
    };
    Vue {
        nom: Some("Cabinet Martin".into()),
        empreinte: "40213 77810 19254 66032 81147 50998".into(),
        serveur: "sftp.transports-martin.example:22, compte comptabilite".into(),
        serveur_choisi: plisur_client::ssh::Serveur::nouveau(
            "sftp.transports-martin.example",
            22,
            "comptabilite",
            "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU",
        )
        .ok(),
        verifies: vec!["Atelier Dupont".into(), "Cabinet Morel".into()],
        a_verifier: 1,
        contacts: vec![
            ContactVu { nom: "Atelier Dupont".into(), verifie: true, cle_changee: false },
            ContactVu { nom: "Cabinet Morel".into(), verifie: true, cle_changee: false },
            ContactVu { nom: "Logistique Sud".into(), verifie: false, cle_changee: false },
        ],
        recus: vec![
            recu(1, "avenant-contrat.pdf", "Cabinet Morel", false, false),
            recu(2, "plans-entrepot-v4.dwg", "Cabinet Morel", false, false),
            recu(3, "commande-0193.xml", "Atelier Dupont", true, false),
            recu(4, "releve-livraisons-semaine-3.csv", "Logistique Sud", true, true),
            recu(5, "mise_a_jour_logiciel_comptable.exe", "Atelier Dupont", false, false),
            recu(6, "facture-fournisseur-2027-01-avec-un-nom-de-fichier-tres-long.pdf", "Atelier Dupont", false, false),
        ],
        ouverts: (1..=3).map(|i| format!("{i:032x}")).collect::<BTreeSet<_>>(),
        dossier_recus: PathBuf::from("C:\\Users\\cabinet\\Documents\\Plisur - reçus"),
        envois: vec![
            envoi(4, "bilan-2026.xlsx", 2, 5, false),
            envoi(3, "devis-signe.pdf", 2, 2, true),
            envoi(2, "photos-chantier.zip", 7, 7, true),
            envoi(1, "attestation.pdf", 1, 1, true),
        ],
        accuses: vec![
            AccuseVu {
                envoi: format!("{:032x}", 102),
                fichier: "photos-chantier.zip".into(),
                destinataire: "dupont".into(),
                deposes: 8,
                remis: 8,
                classique: false,
                remise: Remise::Complete,
            },
            AccuseVu {
                envoi: format!("{:032x}", 103),
                fichier: "devis-signe.pdf".into(),
                destinataire: "morel".into(),
                deposes: 3,
                remis: 1,
                classique: true,
                remise: Remise::EnAttente,
            },
        ],
        cle_accuses: true,
        cles_protegees: true,
        kit_sur_le_poste: Some(PathBuf::from("C:\\Users\\cabinet\\AppData\\Roaming\\Plisur\\kit_de_recuperation.txt")),
        ..Vue::default()
    }
}

fn ecrire_png(chemin: &Path, l: u32, h: u32, pixels: &[PremultipliedRgbaColor]) -> Result<(), String> {
    let f = std::fs::File::create(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), l, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    let octets: Vec<u8> = pixels.iter().flat_map(|p| [p.red, p.green, p.blue, p.alpha]).collect();
    w.write_image_data(&octets).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (sortie, tailles) = args.split_first().ok_or("usage : rendu_ecrans <dossier> [largeur hauteur échelle]…")?;
    let mut formats: Vec<(u32, u32, f32)> = tailles
        .chunks(3)
        .map(|c| match c {
            [l, h, e] => Ok((
                l.parse().map_err(|_| "largeur")?,
                h.parse().map_err(|_| "hauteur")?,
                e.parse().map_err(|_| "échelle")?,
            )),
            _ => Err("largeur hauteur échelle, par trois"),
        })
        .collect::<Result<_, &str>>()?;
    if formats.is_empty() {
        formats = vec![(1100, 700, 1.0), (800, 600, 1.5)];
    }
    std::fs::create_dir_all(sortie).map_err(|e| e.to_string())?;
    let fenetre = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Plateforme { fenetre: fenetre.clone() })).map_err(|e| e.to_string())?;
    let f = FenetrePlisur::new().map_err(|e| e.to_string())?;
    let pleine = demonstration();
    for theme in ["clair", "sombre"] {
        f.invoke_imposer_theme(theme.into());
        for &(l, h, echelle) in &formats {
            // Taille logique l × h, dessinée à l'échelle de l'écran.
            let (lp, hp) = ((l as f32 * echelle).round() as u32, (h as f32 * echelle).round() as u32);
            fenetre.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: echelle });
            fenetre.set_size(slint::PhysicalSize::new(lp, hp));
            f.show().map_err(|e| e.to_string())?;
            for (ecran, page, onglet, rempli) in ECRANS {
                let mut v = pleine.clone();
                v.dossier_coffre = PathBuf::from("C:\\Users\\cabinet\\Documents\\Plisur - coffre");
                if rempli {
                    v.coffre = contenu();
                    v.copies_en_clair = 1;
                }
                // La mise en route n'est en cours que sur la page du kit.
                if page != 3 {
                    v.kit_verifie_le = Some(1_798_000_000);
                    v.kit_sur_le_poste = None;
                }
                if ecran == "premier_lancement" {
                    v = Vue::default();
                }
                if ecran.ends_with("_sans_serveur") {
                    (v.serveur, v.serveur_choisi, v.verifies) = (String::new(), None, Vec::new());
                }
                montrer(&f, &v);
                f.set_page(page);
                f.set_echange_explique(ecran == "echanger_sans_serveur");
                f.set_onglet(onglet);
                plisur_interface::coffre_ecran::viser(&f, 2, if rempli { 0 } else { 4 });
                plisur_interface::coffre_ecran::viser(&f, 3, if rempli { 2 } else { 4 });
                // Une ligne choisie : le détail s'affiche (Reçus : le fichier marqué ; Contacts : celui à vérifier).
                f.set_recu_choisi(2);
                f.set_contact_detail(2);
                f.set_numero_contact("40213 77810 19254 66032 81147 50998 12345 67890 11111 22222 33333 44444".into());
                slint::platform::update_timers_and_animations();
                fenetre.request_redraw();
                let mut pixels = vec![PremultipliedRgbaColor::default(); (lp * hp) as usize];
                fenetre.draw_if_needed(|r| {
                    r.render(&mut pixels, lp as usize);
                });
                let nom = format!("{ecran}_{l}x{h}_{}_{theme}.png", (echelle * 100.0).round() as u32);
                ecrire_png(&Path::new(sortie).join(&nom), lp, hp, &pixels)?;
                println!("{nom}");
            }
        }
    }
    Ok(())
}
