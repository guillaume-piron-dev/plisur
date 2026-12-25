//! Mon coffre, dans la fenêtre : ce que font ses boutons, sur `plisur_client::coffre`. Aucun serveur, aucun réseau.

use std::path::{Path, PathBuf};

use plisur_client::Erreur;
use plisur_client::coffre::Coffre;
use plisur_client::identite::Identite;

use crate::{maintenant, ouvrir_avec_le_systeme, peut_lancer_un_programme};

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

/// Range chaque fichier de `sources` ; un refus n'empêche pas les autres. L'erreur dit ce qui est rangé et ce qui ne
/// l'est pas.
pub fn ranger_au_coffre(
    dossier: &Path,
    sources: &[PathBuf],
    suivi: &mut dyn FnMut(u64, u64),
) -> Result<String, Erreur> {
    let identite = Identite::lire(dossier)?;
    let coffre = coffre(dossier);
    let (mut ranges, mut refus) = (Vec::new(), Vec::new());
    for s in sources {
        match coffre.ranger(&identite, s, maintenant(), suivi) {
            Ok(e) => ranges.push(e.nom),
            Err(e) => refus.push(format!("{} : {e}", nom(s))),
        }
    }
    let fait = match ranges.as_slice() {
        [] => String::new(),
        [un] => format!("« {un} » est au coffre : chiffré, relu et identique à l'original. L'original n'a pas bougé."),
        plusieurs => format!(
            "{} fichiers sont au coffre : chiffrés, relus et identiques aux originaux. Les originaux n'ont pas bougé.",
            plusieurs.len()
        ),
    };
    if refus.is_empty() {
        return Ok(fait);
    }
    let mut t = format!("Pas rangé : {}", refus.join("\n"));
    if !fait.is_empty() {
        t.push_str(&format!("\n{fait}"));
    }
    Err(Erreur::new(t))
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

/// Enregistre une copie en clair de l'élément `id` dans `vers`.
pub fn sortir_du_coffre(dossier: &Path, id: &str, vers: &Path) -> Result<String, Erreur> {
    let copie = coffre(dossier).sortir(&Identite::lire(dossier)?, id, vers)?;
    Ok(format!("Copie enregistrée : {}. Elle est en clair ; le fichier reste au coffre.", copie.display()))
}

/// Retire l'élément `id` du coffre, pour de bon.
pub fn retirer_du_coffre(dossier: &Path, id: &str) -> Result<String, Erreur> {
    coffre(dossier).retirer(id)?;
    Ok("Fichier effacé du coffre. Vos autres copies n'ont pas bougé.".to_owned())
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
