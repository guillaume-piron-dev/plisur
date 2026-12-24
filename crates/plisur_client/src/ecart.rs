//! Mettre de côté un envoi refusé.
//!
//! Un envoi refusé (signature fausse, expéditeur inconnu, morceau modifié, nom dangereux, en-tête trop long…) reste
//! chiffré dans la boîte du poste : sans rien d'autre, il serait réessayé et signalé à chaque réception, et un
//! expéditeur malveillant pourrait en laisser qui reviennent sans fin. Chaque réception note donc les refus et les
//! fichiers qui les composent ([`FICHIER_REFUS`], dans le dossier du client, à côté de la boîte : dans la boîte, tout
//! fichier est lu comme un reçu) ; `plisur ecarter <ce qui est refusé>` range ces
//! fichiers, toujours chiffrés, dans [`DOSSIER_ECARTES`] : rien n'est détruit, c'est une pièce. Un fichier écarté n'est
//! plus rouvert ni retéléchargé ; la réception suivante l'efface du serveur comme un envoi ouvert (sauf avec
//! `--garder`), et sa copie chiffrée reste entière sur le poste.
//!
//! Seul l'utilisateur écarte : ni l'agent ni le serveur MCP n'ont cette commande, pour qu'une consigne glissée dans un
//! document ne fasse pas disparaître un avertissement. Un refus qui peut se lever (un expéditeur pas encore vérifié)
//! n'est jamais écarté de lui-même.
//!
//! Un envoi incomplet dont la suite ne viendra pas (expéditeur qui a abandonné, morceaux effacés du serveur) s'écarte
//! de la même façon ; la réception note ceux qui attendent dans [`FICHIER_ATTENTES`].

use std::path::Path;

use crate::Erreur;
use crate::dossier;
use crate::nom::{affichable, nom_de_fichier_valide};
use crate::ouverture::Ouverture;

/// Sous-dossier de la boîte où vont les fichiers des envois mis de côté.
pub const DOSSIER_ECARTES: &str = "ecartes";
/// Les refus de la dernière ouverture de la boîte, et leurs fichiers : à côté de la boîte (dans le dossier du client),
/// remplacé à chaque réception.
pub const FICHIER_REFUS: &str = "refus_recus.txt";
/// Les envois incomplets de la dernière ouverture de la boîte, notés comme les refus.
pub const FICHIER_ATTENTES: &str = "attentes_recus.txt";
/// Taille du fichier des refus, au plus, à la lecture : 64 Mio, de quoi noter les quatre fichiers par morceau d'un
/// envoi refusé du plus grand nombre de morceaux (100 000).
const TAILLE_MAX_REFUS: u64 = 1 << 26;

/// La note `fichier` de `boite` : dans son dossier parent, jamais dans la boîte elle-même.
fn chemin_note(boite: &Path, fichier: &str) -> Result<std::path::PathBuf, Erreur> {
    boite.parent().map(|p| p.join(fichier)).ok_or_else(|| Erreur::new("boîte sans dossier parent : refus pas notés"))
}

/// Un refus noté : ce qui est refusé, pourquoi, et les noms de ses fichiers dans la boîte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusNote {
    /// Ce que la réception affiche après « REFUSÉ » (caractères de contrôle remplacés par `?`).
    pub quoi: String,
    /// Pourquoi (de même).
    pub raison: String,
    /// Les noms de ses fichiers, directement dans la boîte.
    pub fichiers: Vec<String>,
}

fn sans_controle(texte: &str) -> String {
    texte.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

fn ligne(n: &RefusNote) -> String {
    let mut t = format!("{}\t{}", n.quoi, n.raison);
    for f in &n.fichiers {
        t.push('\t');
        t.push_str(f);
    }
    t.push('\n');
    t
}

/// Les refus de cette ouverture de `boite`, avec ceux de leurs fichiers qui sont directement dans la boîte et dont le
/// nom est sûr. Un refus sans un tel fichier n'est pas noté : il n'y a rien à mettre de côté.
pub fn refus_de(boite: &Path, ouverture: &Ouverture) -> Vec<RefusNote> {
    a_noter(boite, &ouverture.refuses)
}

fn a_noter(boite: &Path, refus: &[crate::ouverture::Refus]) -> Vec<RefusNote> {
    refus
        .iter()
        .filter_map(|r| {
            let fichiers: Vec<String> = r
                .fichiers
                .iter()
                .filter(|f| f.parent() == Some(boite))
                .filter_map(|f| f.file_name()?.to_str().map(str::to_owned))
                .filter(|n| nom_de_fichier_valide(n))
                .collect();
            let quoi = sans_controle(&r.quoi);
            (!fichiers.is_empty() && !quoi.is_empty()).then_some(RefusNote {
                quoi,
                raison: sans_controle(&r.raison),
                fichiers,
            })
        })
        .collect()
}

/// Relit le fichier des refus (`<quoi>`, `<raison>`, puis les noms des fichiers, séparés par des tabulations). Une
/// ligne illisible (sans fichier, ou avec un nom qui n'est pas sûr) est sautée, jamais devinée.
pub fn refus_depuis_texte(texte: &str) -> Vec<RefusNote> {
    texte
        .lines()
        .filter_map(|l| {
            let mut champs = l.split('\t');
            let quoi = champs.next()?.to_owned();
            let raison = champs.next()?.to_owned();
            let fichiers: Vec<String> = champs.map(str::to_owned).collect();
            let lisible = !quoi.is_empty() && !fichiers.is_empty() && fichiers.iter().all(|n| nom_de_fichier_valide(n));
            lisible.then_some(RefusNote { quoi, raison, fichiers })
        })
        .collect()
}

/// Le texte du fichier des refus pour ces refus, une ligne chacun.
pub fn texte_des_notes(notes: &[RefusNote]) -> String {
    notes.iter().map(ligne).collect()
}

/// Note les refus et les envois incomplets de cette ouverture de la boîte, à la place des notes précédentes.
pub fn noter_refus(boite: &Path, ouverture: &Ouverture) -> Result<(), Erreur> {
    for (fichier, refus) in [(FICHIER_REFUS, &ouverture.refuses), (FICHIER_ATTENTES, &ouverture.attentes)] {
        let texte = texte_des_notes(&a_noter(boite, refus));
        dossier::ecrire_prive(&chemin_note(boite, fichier)?, texte.as_bytes(), false)?;
    }
    Ok(())
}

/// Les refus notés à la dernière réception (aucun si la note n'existe pas).
pub fn refus_notes(boite: &Path) -> Result<Vec<RefusNote>, Erreur> {
    notes(boite, FICHIER_REFUS)
}

/// Les envois incomplets notés à la dernière réception (aucun si la note n'existe pas).
pub fn attentes_notees(boite: &Path) -> Result<Vec<RefusNote>, Erreur> {
    notes(boite, FICHIER_ATTENTES)
}

fn notes(boite: &Path, fichier: &str) -> Result<Vec<RefusNote>, Erreur> {
    let f = chemin_note(boite, fichier)?;
    if std::fs::symlink_metadata(&f).is_err() {
        return Ok(Vec::new());
    }
    Ok(refus_depuis_texte(&dossier::lire_au_plus(&f, TAILLE_MAX_REFUS)?))
}

/// Met de côté le refus ou l'envoi incomplet `quoi` (ce que la réception affiche après « REFUSÉ » ou « ATTENTE », ou le
/// nom d'un de ses fichiers) : ses
/// fichiers encore dans la boîte vont dans `<boîte>/ecartes/`, sans rien écraser ni détruire, et le refus sort de la
/// note. Rend les noms déplacés. Seul ce que la dernière réception a refusé ou laissé en attente s'écarte : un envoi
/// ouvert, jamais.
pub fn ecarter(boite: &Path, quoi: &str) -> Result<Vec<String>, Erreur> {
    let quoi = quoi.strip_prefix("envoi ").unwrap_or(quoi);
    let refus = refus_notes(boite)?;
    let connu = |n: &RefusNote| n.quoi == quoi || n.fichiers.iter().any(|f| f == quoi);
    let (fichier, notes) =
        if refus.iter().any(connu) { (FICHIER_REFUS, refus) } else { (FICHIER_ATTENTES, attentes_notees(boite)?) };
    let par_quoi: Vec<usize> = (0..notes.len()).filter(|&i| notes.get(i).is_some_and(|n| n.quoi == quoi)).collect();
    let choisis = if par_quoi.is_empty() {
        (0..notes.len()).filter(|&i| notes.get(i).is_some_and(|n| n.fichiers.iter().any(|f| f == quoi))).collect()
    } else {
        par_quoi
    };
    let ([i], Some(note)) = (choisis.as_slice(), choisis.first().and_then(|&i| notes.get(i))) else {
        return Err(Erreur::new(if choisis.is_empty() {
            format!(
                "« {} » n'est ni un refus ni un envoi en attente de la dernière réception : rien n'est mis de côté",
                affichable(quoi)
            )
        } else {
            format!(
                "{} refus répondent à « {} » : donnez le nom d'un de leurs fichiers (dans {})",
                choisis.len(),
                affichable(quoi),
                chemin_note(boite, fichier)?.display()
            )
        }));
    };
    let rangement = boite.join(DOSSIER_ECARTES);
    dossier::preparer(&rangement)?;
    let mut deplaces = Vec::new();
    for nom in &note.fichiers {
        let (source, cible) = (boite.join(nom), rangement.join(nom));
        // Déjà rangé (ouvert ou écarté) ou disparu : rien à faire. Un nom déjà pris dans `ecartes/` n'est pas écrasé.
        if !std::fs::symlink_metadata(&source).is_ok_and(|m| m.is_file()) || std::fs::symlink_metadata(&cible).is_ok() {
            continue;
        }
        std::fs::rename(&source, &cible).map_err(|e| Erreur::new(format!("{} : {e}", source.display())))?;
        deplaces.push(nom.clone());
    }
    if deplaces.is_empty() {
        return Err(Erreur::new(format!(
            "rien à mettre de côté pour « {} » : ses fichiers ne sont plus dans {}",
            affichable(quoi),
            boite.display()
        )));
    }
    let reste: String = notes.iter().enumerate().filter(|(j, _)| j != i).map(|(_, n)| ligne(n)).collect();
    dossier::ecrire_prive(&chemin_note(boite, fichier)?, reste.as_bytes(), false)?;
    Ok(deplaces)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
    use std::path::PathBuf;

    use super::*;
    use crate::ouverture::Refus;

    fn refus(quoi: &str, fichiers: &[PathBuf]) -> Refus {
        Refus { quoi: quoi.to_owned(), raison: "signature fausse".to_owned(), fichiers: fichiers.to_vec() }
    }

    #[test]
    fn note_relue_et_lignes_douteuses_sautees() {
        let d = tempfile::tempdir().unwrap();
        let b = &d.path().join("recus");
        std::fs::create_dir(b).unwrap();
        let ailleurs = tempfile::tempdir().unwrap();
        let o = Ouverture {
            refuses: vec![
                refus("e1", &[b.join("a.manifeste"), b.join("a.000001.morceau")]),
                // Rien dans la boîte même : pas noté.
                refus("e2", &[ailleurs.path().join("x.manifeste")]),
                refus("dépôt\n42", &[b.join("42.age")]),
            ],
            ..Ouverture::default()
        };
        let notes = refus_de(b, &o);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].quoi, "dépôt?42", "un saut de ligne ne casse pas la note");
        assert_eq!(refus_depuis_texte(&texte_des_notes(&notes)), notes);
        let douteux = "e3\tr\t../../etc/passwd\ne4\tr\n\tr\ta.age\ne5\tr\tb.age\tc/d.age\nmanifeste\tr\tm.manifeste\n";
        let relus = refus_depuis_texte(douteux);
        assert_eq!(relus.len(), 1, "{relus:?}");
        assert_eq!((relus[0].quoi.as_str(), relus[0].raison.as_str()), ("manifeste", "r"));
    }

    #[test]
    fn ecarte_ce_qui_est_refuse_et_rien_d_autre() {
        let d = tempfile::tempdir().unwrap();
        let b = &d.path().join("recus");
        std::fs::create_dir(b).unwrap();
        for n in ["a.manifeste", "a.000001.morceau", "m1.manifeste", "m2.manifeste", "ouvert.manifeste"] {
            std::fs::write(b.join(n), b"chiffre").unwrap();
        }
        let o = Ouverture {
            refuses: vec![
                refus("e1", &[b.join("a.manifeste"), b.join("a.000001.morceau")]),
                refus("manifeste", &[b.join("m1.manifeste")]),
                refus("manifeste", &[b.join("m2.manifeste")]),
            ],
            ..Ouverture::default()
        };
        assert_eq!(refus_notes(b).unwrap(), Vec::new(), "pas encore de note");
        assert!(ecarter(b, "e1").is_err(), "rien n'est noté : rien ne s'écarte");
        noter_refus(b, &o).unwrap();
        assert!(ecarter(b, "ouvert.manifeste").is_err());
        assert!(ecarter(b, "manifeste").unwrap_err().to_string().contains("2 refus"), "ambigu : refusé");
        assert_eq!(ecarter(b, "m2.manifeste").unwrap(), ["m2.manifeste"], "par le nom d'un fichier");
        assert_eq!(ecarter(b, "manifeste").unwrap(), ["m1.manifeste"], "le seul qui reste");
        // Un nom déjà pris dans ecartes/ n'est pas écrasé.
        std::fs::write(b.join(DOSSIER_ECARTES).join("a.000001.morceau"), b"plus ancien").unwrap();
        assert_eq!(ecarter(b, "e1").unwrap(), ["a.manifeste"]);
        assert_eq!(std::fs::read(b.join(DOSSIER_ECARTES).join("a.000001.morceau")).unwrap(), b"plus ancien");
        assert!(b.join("a.000001.morceau").exists());
        assert!(b.join("ouvert.manifeste").exists(), "ce qui n'est pas refusé ne bouge pas");
        assert_eq!(
            std::fs::read(b.join(DOSSIER_ECARTES).join("m1.manifeste")).unwrap(),
            b"chiffre",
            "rien n'est détruit"
        );
        assert!(refus_notes(b).unwrap().is_empty());
        assert!(ecarter(b, "e1").is_err(), "déjà mis de côté");
    }
}
