//! `plisur-interface` : le client Plisur à l'écran (Windows, Linux, macOS).
//!
//! ```text
//! plisur-interface [--dossier <d>]
//! ```
//!
//! Dossier : `--dossier`, sinon `PLISUR_DOSSIER`, sinon le dossier de données du compte (le même que `plisur`).
//!
//! Sous Windows, programme fenêtré (pas de console) : une erreur au lancement est dite dans une boîte de message de la
//! fenêtre si elle peut s'ouvrir, et toujours écrite dans `erreur_au_lancement.txt` du dossier de données.
//!
//! Thème : celui du système (clair ou sombre), ou celui que `PLISUR_THEME=clair|sombre` impose.
//!
//! Sous Windows, programme fenêtré (pas de console). Si le dossier ne se lit pas (identité d'un autre compte Windows,
//! fichier abîmé), la fenêtre s'ouvre quand même et le dit ; si la fenêtre elle-même ne s'ouvre pas, la raison est
//! écrite dans `erreur_au_lancement.txt` du dossier de données.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use plisur_interface::{Cadre, FenetrePlisur, brancher, montrer, tenir_a_l_ecran, vue};
use slint::ComponentHandle as _;
use slint::winit_030::{EventResult, WinitWindowAccessor as _, winit};

fn dossier() -> Result<PathBuf, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => plisur_client::dossier::par_defaut()
            .ok_or_else(|| "dossier du client introuvable : précisez --dossier".into()),
        [option, d] if option == "--dossier" => Ok(PathBuf::from(d)),
        _ => Err("usage : plisur-interface [--dossier <d>]".into()),
    }
}

/// Tenu tant que la fenêtre de ce dossier est ouverte.
const VERROU: &str = "fenetre.verrou";
/// Posé par un second lancement : la fenêtre déjà ouverte passe devant.
const APPEL: &str = "fenetre.montrer";

/// Une seule fenêtre par dossier : deux montreraient chacune son état, dont un périmé. `None` : elle est déjà ouverte, et
/// prévenue. Un verrou impossible à prendre pour une autre raison (disque en lecture seule) n'empêche pas d'ouvrir.
fn seule(dossier: &std::path::Path) -> Option<Option<std::fs::File>> {
    let ouvrir = || {
        plisur_client::dossier::preparer(dossier).ok()?;
        std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(dossier.join(VERROU)).ok()
    };
    let Some(f) = ouvrir() else { return Some(None) };
    match f.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => {
            let _ = std::fs::write(dossier.join(APPEL), b"");
            None
        }
        _ => {
            let _ = std::fs::remove_file(dossier.join(APPEL));
            Some(Some(f))
        }
    }
}

/// Passe devant quand un second lancement le demande.
fn repondre_aux_appels(fenetre: &FenetrePlisur, dossier: &std::path::Path) -> slint::Timer {
    let (faible, appel) = (fenetre.as_weak(), dossier.join(APPEL));
    let t = slint::Timer::default();
    t.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(400), move || {
        if std::fs::remove_file(&appel).is_ok()
            && let Some(f) = faible.upgrade()
        {
            f.window().set_minimized(false);
            f.window().with_winit_window(|w| {
                w.focus_window();
                w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
            });
        }
    });
    t
}

fn lancer(dossier: &std::path::Path) -> Result<(), String> {
    let Some(_verrou) = seule(dossier) else { return Ok(()) };
    let fenetre = FenetrePlisur::new().map_err(|e| format!("fenêtre impossible à ouvrir : {e}"))?;
    // PLISUR_THEME=clair|sombre impose un thème (essais, captures) ; sinon, celui du système.
    if let Some(theme) = std::env::var_os("PLISUR_THEME").and_then(|t| t.into_string().ok()) {
        fenetre.invoke_imposer_theme(theme.into());
    }
    match vue(dossier) {
        Ok(v) => montrer(&fenetre, &v),
        Err(e) => {
            fenetre.set_message_erreur(true);
            fenetre.set_message(format!("Le dossier {} ne se lit pas : {e}", dossier.display()).into());
        }
    }
    brancher(&fenetre, dossier);
    let _appels = repondre_aux_appels(&fenetre, dossier);
    // Glisser-déposer : le chemin du fichier lâché sur la fenêtre remplit le champ, rien de plus.
    let faible = fenetre.as_weak();
    fenetre.window().on_winit_window_event(move |_, e| match e {
        winit::event::WindowEvent::DroppedFile(chemin) => {
            if let Some(f) = faible.upgrade() {
                plisur_interface::fichier_depose(&f, chemin);
            }
            EventResult::PreventDefault
        }
        winit::event::WindowEvent::HoveredFile(_) | winit::event::WindowEvent::HoveredFileCancelled => {
            if let Some(f) = faible.upgrade() {
                f.set_survol(matches!(e, winit::event::WindowEvent::HoveredFile(_)));
            }
            EventResult::PreventDefault
        }
        _ => EventResult::Propagate,
    });
    let faible = fenetre.as_weak();
    slint::spawn_local(async move {
        let Some(f) = faible.upgrade() else { return };
        if let Ok(w) = f.window().winit_window().await {
            placer(&w);
        }
    })
    .map_err(|e| format!("fenêtre : {e}"))?;
    fenetre.run().map_err(|e| format!("fenêtre : {e}"))
}

/// Hauteur de la barre des tâches de Windows, en points (winit ne donne que la taille de l'écran entier).
const BARRE_DES_TACHES: f64 = 48.0;

/// Remonte ou réduit la fenêtre si elle déborde de l'écran. Là où la fenêtre ne connaît pas sa place (Wayland), le
/// système la place lui-même : on ne fait rien.
fn placer(w: &winit::window::Window) {
    let (Some(ecran), Ok(place)) = (w.current_monitor(), w.outer_position()) else { return };
    let entier = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    let (dehors, dedans) = (w.outer_size(), w.inner_size());
    let cadre =
        |x, y, t: winit::dpi::PhysicalSize<u32>| Cadre { x, y, largeur: entier(t.width), hauteur: entier(t.height) };
    let barre = winit::dpi::LogicalUnit::new(BARRE_DES_TACHES).to_physical::<i32>(ecran.scale_factor()).0;
    let origine = ecran.position();
    let voulu = tenir_a_l_ecran(cadre(origine.x, origine.y, ecran.size()), cadre(place.x, place.y, dehors), barre);
    let Some(v) = voulu else { return };
    // La taille demandée est celle du contenu : on ôte la bordure et la barre de titre.
    let contenu = winit::dpi::PhysicalSize::new(
        v.largeur.saturating_sub(entier(dehors.width.saturating_sub(dedans.width))),
        v.hauteur.saturating_sub(entier(dehors.height.saturating_sub(dedans.height))),
    );
    if (v.largeur, v.hauteur) != (entier(dehors.width), entier(dehors.height)) {
        let _ = w.request_inner_size(contenu);
    }
    w.set_outer_position(winit::dpi::PhysicalPosition::new(v.x, v.y));
}

fn main() -> ExitCode {
    let r = dossier().and_then(|d| {
        lancer(&d).map_err(|e| (e, d)).map_err(|(e, d)| {
            // Sans console, la raison va dans le dossier de données (s'il s'écrit).
            let _ = plisur_client::dossier::preparer(&d).and_then(|()| {
                plisur_client::dossier::ecrire_prive(&d.join("erreur_au_lancement.txt"), e.as_bytes(), false)
            });
            e
        })
    });
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "plisur-interface : {e}");
            ExitCode::FAILURE
        }
    }
}
