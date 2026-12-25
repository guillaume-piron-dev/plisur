//! Mon coffre, dans la fenêtre : ce que font ses boutons, sur `plisur_client::coffre`. Aucun serveur, aucun réseau.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use plisur_client::Erreur;
use plisur_client::coffre::{Cible, Coffre, Contenu};
use plisur_client::identite::Identite;
use plisur_client::nom::affichable;
use slint::{ComponentHandle as _, Model as _, SharedString};

use crate::{
    FenetrePlisur, LigneCoffre, PasDuCoffre, date, dire, en_arriere_plan_puis, maintenant, modele,
    ouvrir_avec_le_systeme, peut_lancer_un_programme, taille,
};

/// Ce qu'a fait une action : ce qu'on en dit, et les lignes à montrer choisies ensuite.
pub type Fait = (String, Vec<String>);

/// Le dossier du coffre s'il n'en a pas été choisi d'autre : `Documents/Plisur - coffre`, à côté des reçus ; `coffre`
/// dans le dossier du client quand la fenêtre est lancée sur un autre dossier (essai, second profil).
pub fn dossier_coffre(dossier_client: &Path) -> PathBuf {
    let recus = crate::dossier_recus(dossier_client);
    match recus.parent() {
        Some(p) if p != dossier_client => p.join("Plisur - coffre"),
        _ => dossier_client.join("coffre"),
    }
}

/// Le coffre de ce poste.
pub fn coffre(dossier_client: &Path) -> Coffre {
    Coffre::du_poste(dossier_client, &dossier_coffre(dossier_client))
}

fn nom(chemin: &Path) -> String {
    chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// « 1 fichier », « 3 fichiers ».
fn compte(n: usize, un: &str, plusieurs: &str) -> String {
    format!("{n} {}", if n == 1 { un } else { plusieurs })
}

/// Range `sources` (fichiers et dossiers entiers) dans le dossier `vers` du coffre ; un refus n'empêche pas les autres.
/// L'erreur dit ce qui est rangé et ce qui ne l'est pas.
pub fn ranger_au_coffre(
    dossier: &Path,
    sources: &[PathBuf],
    vers: &str,
    suivi: &mut dyn FnMut(u64, u64),
) -> Result<Fait, Erreur> {
    let b = coffre(dossier).importer(&Identite::lire(dossier)?, sources, vers, maintenant(), suivi)?;
    let mut faits = Vec::new();
    match b.ranges.as_slice() {
        [] => {}
        [un] => faits.push(format!(
            "« {} » est au coffre : chiffré, relu et identique à l'original. L'original n'a pas bougé.",
            un.nom
        )),
        plusieurs => faits.push(format!(
            "{} fichiers sont au coffre : chiffrés, relus et identiques aux originaux. Les originaux n'ont pas bougé.",
            plusieurs.len()
        )),
    }
    if b.dossiers > 0 {
        faits.push(format!("{}.", compte(b.dossiers, "dossier créé", "dossiers créés")));
    }
    if b.deja > 0 {
        faits.push(format!(
            "{} : rien en double.",
            compte(b.deja, "fichier était déjà là, identique", "fichiers étaient déjà là, identiques")
        ));
    }
    let fait = faits.join(" ");
    if b.refus.is_empty() {
        // Montrer ce qui vient d'arriver ici : les fichiers, et les dossiers importés.
        let mut lignes: Vec<String> = b.ranges.iter().filter(|e| e.dossier == vers).map(|e| e.id.clone()).collect();
        let noms = sources.iter().filter(|s| s.is_dir()).map(|s| nom(s));
        lignes.extend(noms.map(|n| if vers.is_empty() { n } else { format!("{vers}/{n}") }));
        return Ok((fait, lignes));
    }
    let mut refus = b.refus.iter().take(5).cloned().collect::<Vec<_>>().join("\n");
    if let Some(reste) = b.refus.len().checked_sub(5).filter(|r| *r > 0) {
        refus.push_str(&format!("\n… et {reste} autre(s)"));
    }
    Err(Erreur::new(format!("Pas rangé : {refus}{}{fait}", if fait.is_empty() { "" } else { "\n" })))
}

/// Ouvre l'élément `id` avec son programme habituel ; ce qui peut lancer un programme est seulement montré dans son
/// dossier.
pub fn ouvrir_du_coffre(dossier: &Path, id: &str) -> Result<String, Erreur> {
    let copie = coffre(dossier).ouvrir(&Identite::lire(dossier)?, dossier, id)?;
    let n = nom(&copie);
    let montrer = peut_lancer_un_programme(&n);
    ouvrir_avec_le_systeme(&copie, montrer)?;
    Ok(if montrer {
        format!("« {n} » peut lancer un programme : Plisur vous le montre dans son dossier, sans l'ouvrir.")
    } else {
        format!("« {n} » ouvert. C'est une copie : si vous la modifiez, rangez-la de nouveau pour garder la nouvelle.")
    })
}

/// Enregistre une copie en clair de `cibles` dans `vers`.
pub fn sortir_du_coffre(dossier: &Path, cibles: &[Cible], vers: &Path) -> Result<String, Erreur> {
    let faits = coffre(dossier).sortir_tous(&Identite::lire(dossier)?, cibles, vers)?;
    Ok(match faits.as_slice() {
        [un] => format!("Copie enregistrée : {}. Elle est en clair ; l'original reste au coffre.", un.display()),
        _ => format!(
            "{} copies enregistrées dans {}. Elles sont en clair ; les originaux restent au coffre.",
            faits.len(),
            vers.display()
        ),
    })
}

/// Retire `cibles` du coffre, pour de bon.
pub fn retirer_du_coffre(dossier: &Path, cibles: &[Cible]) -> Result<Fait, Erreur> {
    let n = coffre(dossier).retirer_tous(&Identite::lire(dossier)?, cibles, maintenant())?;
    let fait = match n {
        0 => "Dossier vide effacé du coffre.".to_owned(),
        1 => "Fichier effacé du coffre. Vos autres copies n'ont pas bougé.".to_owned(),
        n => format!("{n} fichiers effacés du coffre. Vos autres copies n'ont pas bougé."),
    };
    Ok((fait, Vec::new()))
}

/// Efface les copies ouvertes restées identiques à ce que garde le coffre.
pub fn effacer_copies(dossier: &Path) -> Result<String, Erreur> {
    let (effacees, restent) = coffre(dossier).effacer_copies(&Identite::lire(dossier)?, dossier)?;
    let mut t = format!("{effacees} copie(s) en clair effacée(s).");
    if let Some(premiere) = restent.first() {
        t.push_str(&format!(
            " {} gardée(s), parce que modifiée(s), ouverte(s) dans un programme, ou absente(s) du coffre : {}",
            restent.len(),
            premiere.parent().unwrap_or(premiere).display()
        ));
    }
    Ok(t)
}

/// Prend `racine` comme coffre de ce poste ; dit ce qui s'y trouve.
pub fn choisir_coffre(dossier: &Path, racine: &Path) -> Result<String, Erreur> {
    let c = Coffre::choisir(dossier, racine)?.lister(&Identite::lire(dossier)?)?;
    Ok(format!(
        "Votre coffre est maintenant dans {} ({} fichier(s)). L'ancien dossier n'a pas bougé.",
        racine.display(),
        c.elements.len()
    ))
}

/// Reprend un ancien coffre avec le kit de l'ordinateur perdu.
pub fn reprendre_coffre(
    dossier: &Path,
    ancien: &Path,
    kit: &Path,
    suivi: &mut dyn FnMut(u64, u64),
) -> Result<String, Erreur> {
    let kit = plisur_client::kit::Kit::lire(kit)?;
    let (repris, refuses) = coffre(dossier).reprendre(&Identite::lire(dossier)?, ancien, &kit, suivi)?;
    let t = format!("{repris} fichier(s) repris de l'ancien coffre, vérifiés et rangés dans le vôtre.");
    if refuses > 0 {
        return Err(Erreur::new(format!("{t}\n{refuses} élément(s) abîmé(s) ou incomplet(s) n'ont pas pu l'être.")));
    }
    Ok(t)
}

// ----- L'écran : ce que montre le dossier ouvert, et ce qui y est choisi.

/// Ce que vise une ligne.
fn cible(l: &LigneCoffre) -> Cible {
    if l.dossier { Cible::Dossier(l.id.to_string()) } else { Cible::Fichier(l.id.to_string()) }
}

/// Ce qui est choisi dans la liste.
pub fn choisis(f: &FenetrePlisur) -> Vec<Cible> {
    f.get_coffre().iter().filter(|l| l.choisi).map(|l| cible(&l)).collect()
}

/// Le contenu du coffre en lignes, tous dossiers confondus.
pub fn montrer_coffre(f: &FenetrePlisur, c: &Contenu) {
    let separer = |d: &str| d.rsplit_once('/').map_or((String::new(), d.to_owned()), |(p, n)| (p.into(), n.into()));
    let dossiers = c.dossiers.iter().map(|d| {
        let (parent, nom) = separer(d);
        let fichiers = c.elements.iter().filter(|e| est_dans(&e.dossier, d)).count();
        LigneCoffre {
            id: d.as_str().into(),
            nom: affichable(&nom).into(),
            parent: parent.into(),
            dossier: true,
            taille: if fichiers == 0 { "vide".into() } else { compte(fichiers, "fichier", "fichiers").into() },
            ..LigneCoffre::default()
        }
    });
    let fichiers = c.elements.iter().map(|e| LigneCoffre {
        id: e.id.as_str().into(),
        nom: affichable(&e.nom).into(),
        quand: date(e.range_le).into(),
        taille: taille(e.taille).into(),
        parent: e.dossier.as_str().into(),
        cle_quand: format!("{:020}", e.range_le).into(),
        cle_taille: format!("{:020}", e.taille).into(),
        ..LigneCoffre::default()
    });
    f.set_coffre_tout(modele(dossiers.chain(fichiers).collect()));
    f.set_coffre_fichiers(i32::try_from(c.elements.len()).unwrap_or(i32::MAX));
    lister(f, None);
}

/// `dossier` est-il `d` ou dedans ?
fn est_dans(dossier: &str, d: &str) -> bool {
    dossier.strip_prefix(d).is_some_and(|reste| reste.is_empty() || reste.starts_with('/'))
}

/// Montre le dossier ouvert : les dossiers d'abord, puis les fichiers dans l'ordre voulu. `choisir` : les lignes à
/// choisir ; sinon celles qui l'étaient le restent.
pub fn lister(f: &FenetrePlisur, choisir: Option<&[String]>) {
    let tout: Vec<LigneCoffre> = f.get_coffre_tout().iter().collect();
    // Un dossier disparu (effacé, autre coffre) : on remonte jusqu'à un qui existe.
    let mut ou = f.get_coffre_ou().to_string();
    while !ou.is_empty() && !tout.iter().any(|l| l.dossier && l.id == ou.as_str()) {
        ou = ou.rsplit_once('/').map_or(String::new(), |(p, _)| p.to_owned());
    }
    let avant: BTreeSet<SharedString> = f.get_coffre().iter().filter(|l| l.choisi).map(|l| l.id).collect();
    let coupes = COUPES.with(|c| c.borrow().clone());
    let mut lignes: Vec<LigneCoffre> = tout
        .into_iter()
        .filter(|l| l.parent == ou.as_str())
        .map(|mut l| {
            l.choisi = choisir.map_or_else(|| avant.contains(&l.id), |v| v.iter().any(|i| l.id == i.as_str()));
            l.coupe = coupes.contains(&cible(&l));
            l
        })
        .collect();
    let (tri, inverse) = (f.get_coffre_tri(), f.get_coffre_tri_inverse());
    let nom = |l: &LigneCoffre| (l.nom.to_lowercase(), l.id.clone());
    lignes.sort_by(|a, b| {
        let ordre = match tri {
            _ if a.dossier && b.dossier && tri != 0 => return nom(a).cmp(&nom(b)),
            1 => a.cle_quand.cmp(&b.cle_quand),
            2 => a.cle_taille.cmp(&b.cle_taille),
            _ => nom(a).cmp(&nom(b)),
        };
        let ordre = if inverse { ordre.reverse() } else { ordre };
        b.dossier.cmp(&a.dossier).then(ordre).then_with(|| nom(a).cmp(&nom(b)))
    });
    let mut fil = vec![PasDuCoffre { nom: "Mon coffre".into(), chemin: "".into() }];
    let mut chemin = String::new();
    for n in ou.split('/').filter(|n| !n.is_empty()) {
        if !chemin.is_empty() {
            chemin.push('/');
        }
        chemin.push_str(n);
        fil.push(PasDuCoffre { nom: affichable(n).into(), chemin: chemin.as_str().into() });
    }
    f.set_coffre_fil(modele(fil));
    f.set_coffre_ou(ou.into());
    let ancienne = f.get_coffre_choisi();
    let dernier = i32::try_from(lignes.len()).unwrap_or(i32::MAX).saturating_sub(1);
    let premiere = lignes.iter().position(|l| l.choisi).and_then(|i| i32::try_from(i).ok());
    // Plus rien de choisi (effacé) : le curseur reste à la même hauteur, pour que le clavier ne reparte pas du haut.
    let curseur = premiere.unwrap_or(if choisir.is_some() { ancienne.min(dernier) } else { -1 });
    f.set_coffre(modele(lignes));
    f.set_coffre_choisi(curseur);
    f.set_coffre_ancre(curseur);
    resumer(f);
}

/// Dit ce qui est choisi, pour les boutons et la question d'effacement.
fn resumer(f: &FenetrePlisur) {
    let v: Vec<LigneCoffre> = f.get_coffre().iter().filter(|l| l.choisi).collect();
    let (choix, detail) = match v.as_slice() {
        [un] if un.dossier => {
            (un.nom.to_string(), format!("le dossier « {} » et tout ce qu'il contient ({})", un.nom, un.taille))
        }
        [un] => (un.nom.to_string(), format!("« {} »", un.nom)),
        plusieurs => {
            let t = compte(plusieurs.len(), "élément", "éléments");
            let avec = if plusieurs.iter().any(|l| l.dossier) { ", contenu des dossiers compris," } else { "" };
            (t.clone(), format!("{t}{avec}"))
        }
    };
    f.set_coffre_nb_choisis(i32::try_from(v.len()).unwrap_or(i32::MAX));
    f.set_coffre_choix(choix.into());
    f.set_coffre_choix_detail(detail.into());
    f.set_coffre_choix_dossier(matches!(v.as_slice(), [un] if un.dossier));
    f.set_retrait_demande(false);
}

/// Choisit dans la liste comme un explorateur : `mode` 0 cette ligne seule, 1 l'ajoute ou l'ôte, 2 de l'ancre jusqu'à
/// elle, 3 tout, 4 rien, 5 elle seule sauf si elle est déjà du lot.
pub fn viser(f: &FenetrePlisur, i: i32, mode: i32) {
    let m = f.get_coffre();
    let n = i32::try_from(m.row_count()).unwrap_or(i32::MAX);
    let dedans = (0..n).contains(&i);
    if !dedans && mode != 3 && mode != 4 {
        return;
    }
    let deja = usize::try_from(i).ok().and_then(|i| m.row_data(i)).is_some_and(|l| l.choisi);
    let ancre = if (0..n).contains(&f.get_coffre_ancre()) { f.get_coffre_ancre() } else { i };
    let voulu = |k: i32, choisi: bool| match mode {
        0 => k == i,
        1 => choisi != (k == i),
        2 => (ancre.min(i)..=ancre.max(i)).contains(&k),
        3 => true,
        4 => false,
        _ => {
            if deja {
                choisi
            } else {
                k == i
            }
        }
    };
    for (k, mut l) in m.iter().enumerate().collect::<Vec<_>>() {
        let choisi = voulu(i32::try_from(k).unwrap_or(i32::MAX), l.choisi);
        if choisi != l.choisi {
            l.choisi = choisi;
            m.set_row_data(k, l);
        }
    }
    match mode {
        0 | 1 | 5 => {
            f.set_coffre_choisi(i);
            f.set_coffre_ancre(i);
        }
        2 => {
            f.set_coffre_choisi(i);
            f.set_coffre_ancre(ancre);
        }
        _ => {}
    }
    resumer(f);
}

fn aller(f: &FenetrePlisur, ou: &str, choisir: &[String]) {
    f.set_coffre_ou(ou.into());
    f.set_coffre_choisi(-1);
    f.set_coffre_saisie(0);
    lister(f, Some(choisir));
    f.set_focus_coffre_voulu(true);
}

thread_local! {
    /// Coupés, en attente d'un « Coller » dans un autre dossier du coffre.
    static COUPES: RefCell<Vec<Cible>> = const { RefCell::new(Vec::new()) };
    /// Le presse-papiers du système. Gardé ouvert : sous Linux, ce qu'on y met disparaît avec lui.
    static PRESSE_PAPIERS: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}

fn presse_papiers<T>(
    faire: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    PRESSE_PAPIERS.with(|p| {
        let mut p = p.borrow_mut();
        if p.is_none() {
            *p = Some(arboard::Clipboard::new()?);
        }
        p.as_mut().map_or(Err(arboard::Error::ClipboardNotSupported), faire)
    })
}

/// Oublie dans le presse-papiers les copies qui viennent d'être effacées : l'Explorateur dirait qu'elles n'existent plus.
pub(crate) fn oublier_les_copies(dossier: &Path) {
    let ouverts = dossier.join(plisur_client::coffre::OUVERTS);
    let perdues = |v: Vec<PathBuf>| v.iter().any(|f| f.starts_with(&ouverts) && !f.exists());
    if presse_papiers(|p| p.get().file_list()).is_ok_and(perdues) {
        let _ = presse_papiers(arboard::Clipboard::clear);
    }
}

/// Fait une action longue sur le coffre, puis montre le résultat, ses lignes choisies.
pub(crate) fn agir(
    f: &FenetrePlisur,
    dossier: &Path,
    action: impl FnOnce(&Path) -> Result<Fait, Erreur> + Send + 'static,
) {
    let lignes = Arc::new(Mutex::new(None));
    let ecrites = lignes.clone();
    en_arriere_plan_puis(
        f,
        dossier.to_path_buf(),
        move |d| {
            let (dit, v) = action(d)?;
            if let Ok(mut l) = ecrites.lock() {
                *l = Some(v);
            }
            Ok(dit)
        },
        |_| {},
        move |f| {
            if let Some(v) = lignes.lock().ok().and_then(|mut l| l.take()) {
                lister(f, Some(&v));
            }
            f.set_focus_coffre_voulu(true);
        },
    );
}

/// Montre le résultat d'une action courte, ses lignes choisies.
fn agir_ici(f: &FenetrePlisur, dossier: &Path, r: Result<Fait, Erreur>) {
    let (r, lignes) = match r {
        Ok((dit, v)) => (Ok(dit), Some(v)),
        Err(e) => (Err(e), None),
    };
    crate::sur_le_poste(f, dossier, r);
    if let Some(v) = lignes {
        lister(f, Some(&v));
    }
    f.set_focus_coffre_voulu(true);
}

/// Met la sélection dans le presse-papiers, pour l'Explorateur, le Finder ou un autre dossier du coffre.
fn copier(f: &FenetrePlisur, dossier: &Path) {
    let cibles = choisis(f);
    if cibles.is_empty() {
        return;
    }
    COUPES.with(|c| c.borrow_mut().clear());
    let n = cibles.len();
    let copies = Arc::new(Mutex::new(Vec::new()));
    let ecrites = copies.clone();
    en_arriere_plan_puis(
        f,
        dossier.to_path_buf(),
        move |d| {
            let v = coffre(d).copier(&Identite::lire(d)?, d, &cibles)?;
            if let Ok(mut c) = ecrites.lock() {
                *c = v;
            }
            Ok(format!(
                "{} : collez (Ctrl+V) dans un dossier de votre ordinateur. Ces copies sont en clair ; une fois collées, \
                 « Effacer ces copies ».",
                compte(n, "élément copié", "éléments copiés")
            ))
        },
        |_| {},
        move |f| {
            let v = copies.lock().map(|c| c.clone()).unwrap_or_default();
            if !v.is_empty() && presse_papiers(|p| p.set().file_list(&v)).is_err() {
                dire(f, Err(Erreur::new("presse-papiers indisponible : utilisez « Enregistrer une copie dans… »")));
            }
            lister(f, None);
            f.set_focus_coffre_voulu(true);
        },
    );
}

/// Marque la sélection pour la déplacer au prochain « Coller » dans le coffre.
fn couper(f: &FenetrePlisur) {
    let cibles = choisis(f);
    if cibles.is_empty() {
        return;
    }
    // Vidé : un « Coller » ne reprendra pas un ancien fichier copié ailleurs. Échec sans conséquence : on déplacera.
    let _ = presse_papiers(arboard::Clipboard::clear);
    let n = cibles.len();
    COUPES.with(|c| *c.borrow_mut() = cibles);
    lister(f, None);
    dire(
        f,
        Ok(format!(
            "{} : ouvrez un autre dossier du coffre, puis Coller (Ctrl+V).",
            compte(n, "élément coupé", "éléments coupés")
        )),
    );
}

/// Colle ici : les fichiers copiés dans l'Explorateur entrent au coffre ; ce qui a été coupé dans le coffre s'y déplace.
fn coller(f: &FenetrePlisur, dossier: &Path) {
    let fichiers = presse_papiers(|p| p.get().file_list()).unwrap_or_default();
    let vers = f.get_coffre_ou().to_string();
    if !fichiers.is_empty() {
        COUPES.with(|c| c.borrow_mut().clear());
        return ranger(f, dossier, fichiers);
    }
    let coupes = COUPES.with(|c| std::mem::take(&mut *c.borrow_mut()));
    if coupes.is_empty() {
        return dire(
            f,
            Err(Erreur::new("Rien à coller : copiez d'abord des fichiers, dans l'Explorateur ou dans le coffre.")),
        );
    }
    deplacer(f, dossier, &coupes, &vers);
}

/// Déplace `cibles` dans le dossier `vers` du coffre.
fn deplacer(f: &FenetrePlisur, dossier: &Path, cibles: &[Cible], vers: &str) {
    if cibles.is_empty() {
        return;
    }
    let deplace = |i: Identite| coffre(dossier).deplacer(&i, cibles, vers, maintenant());
    let r = Identite::lire(dossier).and_then(deplace).map(|n| {
        let ou = if vers.is_empty() { "Mon coffre" } else { vers };
        (format!("{} dans « {ou} ».", compte(n, "élément déplacé", "éléments déplacés")), Vec::new())
    });
    agir_ici(f, dossier, r);
}

/// Range `sources` dans le dossier ouvert, hors de la fenêtre.
pub(crate) fn ranger(f: &FenetrePlisur, dossier: &Path, sources: Vec<PathBuf>) {
    let mut suivi = crate::suivi_coffre(f);
    let vers = f.get_coffre_ou().to_string();
    agir(f, dossier, move |d| ranger_au_coffre(d, &sources, &vers, &mut suivi));
}

/// Fait ce que demande le bandeau de saisie : créer un dossier, renommer, déplacer.
fn valider(f: &FenetrePlisur, dossier: &Path) {
    let (saisie, nom) = (f.get_coffre_saisie(), f.get_coffre_nom_saisi().to_string());
    let ou = f.get_coffre_ou().to_string();
    let cibles = choisis(f);
    match saisie {
        1 => {
            let cree = |i: Identite| coffre(dossier).creer_dossier(&i, &ou, &nom, maintenant());
            let r = Identite::lire(dossier).and_then(cree);
            let ok = r.is_ok();
            agir_ici(f, dossier, r.map(|c| (format!("Dossier « {} » créé.", nom.trim()), vec![c])));
            if !ok {
                return; // le nom reste à l'écran, à corriger
            }
        }
        2 => {
            let Some(cible) = cibles.into_iter().next() else { return };
            let renomme = |i: Identite| coffre(dossier).renommer(&i, &cible, &nom, maintenant());
            let r = Identite::lire(dossier).and_then(renomme);
            let ok = r.is_ok();
            let nom = nom.trim();
            let ligne = match &cible {
                Cible::Fichier(id) => id.clone(),
                Cible::Dossier(_) if ou.is_empty() => nom.to_owned(),
                Cible::Dossier(_) => format!("{ou}/{nom}"),
            };
            agir_ici(f, dossier, r.map(|()| (format!("Renommé en « {nom} »."), vec![ligne])));
            if !ok {
                return;
            }
        }
        3 => {
            let i = usize::try_from(f.get_coffre_destination()).unwrap_or(0);
            let tout = f.get_coffre_tout();
            let vers = tout.iter().filter(|l| l.dossier).map(|l| l.id.to_string());
            let vers = std::iter::once(String::new()).chain(vers).nth(i).unwrap_or_default();
            deplacer(f, dossier, &cibles, &vers);
        }
        _ => return,
    }
    f.set_coffre_saisie(0);
}

/// Branche la liste du coffre : choisir, naviguer, trier, copier, coller, nommer, déplacer, retirer.
pub(crate) fn brancher(f: &FenetrePlisur, dossier: &Path) {
    let dossier: Rc<Path> = Rc::from(dossier);
    /// Une action de la fenêtre, avec elle et le dossier du client.
    macro_rules! sur {
        ($quand:ident, |$f:ident, $d:ident $(, $a:ident)*| $corps:expr) => {{
            let (faible, $d) = (f.as_weak(), dossier.clone());
            f.$quand(move |$($a),*| {
                let Some($f) = faible.upgrade() else { return };
                let _ = &$d;
                $corps
            });
        }};
    }
    f.on_coffre_paquet(|t| t.into());
    sur!(on_coffre_viser, |f, _d, i, mode| viser(&f, i, mode));
    sur!(on_coffre_aller, |f, _d, ou| aller(&f, &ou, &[]));
    sur!(on_coffre_remonter, |f, _d| {
        // Le dossier d'où l'on vient reste choisi.
        let ici = f.get_coffre_ou().to_string();
        if !ici.is_empty() {
            let parent = ici.rsplit_once('/').map_or("", |(p, _)| p).to_owned();
            aller(&f, &parent, &[ici]);
        }
    });
    sur!(on_coffre_trier, |f, _d, par| {
        let deja = f.get_coffre_tri() == par;
        // Un premier clic : les noms de A à Z, le plus récent ou le plus gros d'abord.
        f.set_coffre_tri_inverse(if deja { !f.get_coffre_tri_inverse() } else { par != 0 });
        f.set_coffre_tri(par);
        lister(&f, None);
    });
    sur!(on_coffre_ouvrir, |f, d| match choisis(&f).as_slice() {
        [Cible::Dossier(c)] => aller(&f, c, &[]),
        [Cible::Fichier(id)] => {
            let id = id.clone();
            crate::en_arriere_plan(&f, d.to_path_buf(), move |d| ouvrir_du_coffre(d, &id));
        }
        _ => {}
    });
    sur!(on_coffre_apercu, |f, d| {
        let v = choisis(&f);
        let [Cible::Fichier(id)] = v.as_slice() else { return };
        match Identite::lire(&d).and_then(|i| coffre(&d).texte(&i, id)) {
            Ok(t) => {
                f.set_apercu_texte(t.into());
                f.set_apercu_titre(f.get_coffre_choix());
            }
            Err(e) => dire(&f, Err(e)),
        }
    });
    sur!(on_coffre_copier, |f, d| copier(&f, &d));
    sur!(on_coffre_couper, |f, _d| couper(&f));
    sur!(on_coffre_coller, |f, d| coller(&f, &d));
    sur!(on_coffre_deplacer, |f, d, vers| deplacer(&f, &d, &choisis(&f), &vers));
    sur!(on_coffre_nouveau_dossier, |f, _d| {
        f.set_coffre_nom_saisi("Nouveau dossier".into());
        f.set_coffre_saisie(1);
    });
    sur!(on_coffre_renommer, |f, _d| {
        f.set_coffre_nom_saisi(f.get_coffre_choix());
        f.set_coffre_saisie(2);
    });
    sur!(on_coffre_vers_ou, |f, _d| {
        let dossiers =
            f.get_coffre_tout().iter().filter(|l| l.dossier).map(|l| affichable(&l.id).into()).collect::<Vec<_>>();
        f.set_coffre_destinations(modele(std::iter::once("Mon coffre".into()).chain(dossiers).collect()));
        f.set_coffre_destination(0);
        f.set_coffre_saisie(3);
    });
    sur!(on_coffre_valider, |f, d| valider(&f, &d));
    sur!(on_coffre_retirer, |f, d| {
        let cibles = choisis(&f);
        if !cibles.is_empty() {
            agir_ici(&f, &d, retirer_du_coffre(&d, &cibles));
        }
    });
}
