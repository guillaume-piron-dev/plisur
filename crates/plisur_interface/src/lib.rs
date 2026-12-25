//! Le client Plisur à l'écran (phase 3, doc 18) : une fenêtre Slint sur la bibliothèque `plisur_client`. Rien ici ne
//! chiffre, ne signe ni ne parle au réseau : tout passe par la bibliothèque, déjà essayée en ligne de commande et au
//! banc. Windows, Linux et macOS (doc 19 § 4).
//!
//! Un **accueil** à deux cartes : **Mon coffre** (ranger, voir, ouvrir, sans serveur : [`coffre_ecran`]) et
//! **Échanger**, dont les onglets sont **Envoyer** (à un contact vérifié seulement), **Reçus** (tableau de l'historique du poste, état « Nouveau /
//! Ouvert », détail, « Ouvrir le fichier », « Enregistrer déchiffré dans… », bandeau « Reçu sans protection
//! post-quantique »), **Envoyés** (les envois du poste et leur état), **Accusés** (accusés signés du facteur),
//! **Contacts** (ajouter une carte, comparer le numéro de sécurité, marquer vérifié), **Clé et récupération**
//! (protection de la clé, kit de récupération) ; création de l'identité au premier lancement. Heures à l'heure de ce
//! poste.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chrono::TimeZone as _;
use slint::ComponentHandle as _;

use plisur_client::Erreur;
use plisur_client::accuses::Remise;
use plisur_client::carnet::{Carnet, Etat};
use plisur_client::carte::Carte;
use plisur_client::envoi::{Avancement, Bilan, Envoi, Resume};
use plisur_client::historique::Recu;
use plisur_client::identite::Identite;
use plisur_client::ssh::{Connexion, DepotServeur, Serveur};

pub mod coffre_ecran;

/// Code produit par Slint depuis `ui/plisur.slint`.
#[allow(missing_docs, clippy::all, clippy::pedantic, clippy::nursery, clippy::restriction)]
mod ui {
    slint::include_modules!();
}

pub use ui::{FenetrePlisur, LigneAccuse, LigneCoffre, LigneContact, LigneEnvoi, LigneRecu, LigneRefus, PasDuCoffre};

/// Un envoi vu par ses accusés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccuseVu {
    /// Identifiant de l'envoi.
    pub envoi: String,
    /// Nom du fichier envoyé, s'il est connu du poste.
    pub fichier: String,
    /// Compte destinataire d'après les accusés.
    pub destinataire: String,
    /// Dépôts faits.
    pub deposes: u64,
    /// Dépôts dont la remise est prouvée par un accusé signé.
    pub remis: u64,
    /// Une partie a voyagé par la dérogation D9.
    pub classique: bool,
    /// Où en est la remise.
    pub remise: Remise,
}

/// Un contact du carnet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContactVu {
    /// Son nom.
    pub nom: String,
    /// Numéro de sécurité comparé et confirmé.
    pub verifie: bool,
    /// Sa clé a changé depuis la carte connue.
    pub cle_changee: bool,
}

/// Ce que la fenêtre montre du poste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vue {
    /// Nom de l'identité, s'il y en a une.
    pub nom: Option<String>,
    /// Empreinte de la carte, en chiffres.
    pub empreinte: String,
    /// Serveur choisi, en clair.
    pub serveur: String,
    /// Le même, champ par champ, pour l'onglet Serveur.
    pub serveur_choisi: Option<Serveur>,
    /// Contacts vérifiés (les seuls destinataires possibles).
    pub verifies: Vec<String>,
    /// Contacts encore à vérifier (ou dont la clé a changé).
    pub a_verifier: usize,
    /// Fichiers reçus et ouverts sur ce poste, du plus ancien au plus récent.
    pub recus: Vec<Recu>,
    /// Lignes illisibles de l'historique des reçus.
    pub recus_illisibles: usize,
    /// Envois des reçus déjà ouverts depuis la fenêtre (les autres sont « Nouveau »).
    pub ouverts: BTreeSet<String>,
    /// Refus de la dernière relève dont un fichier est encore dans la boîte : réessayés à chaque relève tant qu'ils ne
    /// sont pas mis de côté.
    pub refus: Vec<plisur_client::ecart::RefusNote>,
    /// Envois incomplets à la dernière relève, dont un fichier est encore dans la boîte : ils attendent leur suite, ou
    /// se mettent de côté si elle ne vient pas.
    pub attentes: Vec<plisur_client::ecart::RefusNote>,
    /// Envois de ce poste, du plus récent au plus ancien.
    pub envois: Vec<Resume>,
    /// États d'envoi illisibles, sautés.
    pub envois_illisibles: usize,
    /// L'identité est protégée par Windows (DPAPI).
    pub cles_protegees: bool,
    /// Le fichier du kit de récupération est encore dans le dossier du client.
    pub kit_sur_le_poste: Option<PathBuf>,
    /// Quand une copie du kit a été vérifiée sur ce poste (secondes depuis 1970, UTC), s'il y en a une.
    pub kit_verifie_le: Option<u64>,
    /// Dossier où vont les fichiers ouverts.
    pub dossier_recus: PathBuf,
    /// Envois et leurs accusés.
    pub accuses: Vec<AccuseVu>,
    /// Pourquoi les accusés du poste ne se lisent pas (vide s'ils se lisent, ou sans clé du facteur).
    pub accuses_illisibles: String,
    /// La clé publique du facteur est connue (sans elle, aucun accusé n'est cru).
    pub cle_accuses: bool,
    /// Les clés du facteur connues, par identifiant, avec la limite des anciennes.
    pub cles_facteur: Vec<String>,
    /// Tous les contacts, par nom.
    pub contacts: Vec<ContactVu>,
    /// Envois des reçus dont le fichier n'est plus là où il avait été écrit.
    pub absents: BTreeSet<String>,
    /// Ce que contient le coffre.
    pub coffre: plisur_client::coffre::Contenu,
    /// Dossier du coffre.
    pub dossier_coffre: PathBuf,
    /// Copies du coffre ouvertes, en clair, encore sur ce poste.
    pub copies_en_clair: usize,
}

/// Le dossier où vont les fichiers reçus : `Documents/Plisur - reçus` (ou le dossier de l'utilisateur s'il n'a pas de
/// Documents) pour le dossier de données du compte ; `fichiers_recus` dans le dossier du client quand l'écran est lancé
/// sur un autre dossier (`--dossier`, `PLISUR_DOSSIER` : un second profil, un essai), pour que deux profils ne mêlent
/// pas leurs fichiers et qu'un essai n'écrive pas dans les vrais Documents.
pub fn dossier_recus(dossier_client: &Path) -> PathBuf {
    let du_compte = plisur_client::dossier::du_compte().is_some_and(|d| d == dossier_client);
    match std::env::home_dir().filter(|m| m.is_absolute() && du_compte) {
        Some(m) => {
            let documents = m.join("Documents");
            if documents.is_dir() { documents } else { m }.join("Plisur - reçus")
        }
        None => dossier_client.join("fichiers_recus"),
    }
}

/// Lit l'état du dossier du client (rien n'est créé si l'identité manque).
pub fn vue(dossier: &Path) -> Result<Vue, Erreur> {
    let mut v = Vue { dossier_recus: dossier_recus(dossier), ..Vue::default() };
    if std::fs::symlink_metadata(plisur_client::identite::fichier(dossier)).is_err() {
        return Ok(v);
    }
    let identite = Identite::lire(dossier)?;
    v.nom = Some(identite.nom().to_owned());
    let carte = identite.carte()?;
    v.empreinte = carte.chiffres();
    v.kit_verifie_le = plisur_client::kit::copie_verifiee_le(dossier, &plisur_client::envoi::hex(&carte.empreinte()));
    v.serveur_choisi = Serveur::lire(dossier).ok();
    if let Some(s) = &v.serveur_choisi {
        v.serveur = format!("{}:{}, compte {}", s.hote, s.port, s.compte);
    }
    for c in Carnet::ouvrir(dossier)?.lister()? {
        let verifie = matches!(c.etat, Etat::Verifie { .. });
        if verifie {
            v.verifies.push(c.carte.nom.clone());
        } else {
            v.a_verifier = v.a_verifier.saturating_add(1);
        }
        v.contacts.push(ContactVu {
            nom: c.carte.nom,
            verifie,
            cle_changee: matches!(c.etat, Etat::CleChangee { .. }),
        });
    }
    v.verifies.sort();
    v.contacts.sort_by(|a, b| a.nom.cmp(&b.nom));
    // Un état d'envoi abîmé est compté et sauté : il ne cache ni les autres envois ni le reste de l'écran.
    (v.envois, v.envois_illisibles) = Envoi::resumes(dossier);
    let h = plisur_client::historique::lire(dossier)?;
    (v.recus, v.recus_illisibles) = (h.recus, h.illisibles);
    v.ouverts = plisur_client::historique::ouverts(dossier).unwrap_or_default();
    v.absents = v
        .recus
        .iter()
        .filter(|r| std::fs::symlink_metadata(&r.chemin).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
        .map(|r| r.envoi.clone())
        .collect();
    let coffre = coffre_ecran::coffre(dossier);
    v.dossier_coffre = coffre.racine().to_path_buf();
    // Un dossier de coffre absent (disque externe débranché) ne cache pas le reste de l'écran : il se montre vide.
    v.coffre = coffre.lister(&identite).unwrap_or_default();
    v.copies_en_clair = plisur_client::coffre::Coffre::copies_en_clair(dossier);
    let boite = dossier.join(plisur_client::ssh::DOSSIER_BOITE);
    let encore_la = |notes: Result<Vec<plisur_client::ecart::RefusNote>, Erreur>| -> Vec<_> {
        let notes = notes.unwrap_or_default().into_iter();
        notes.filter(|r| r.fichiers.iter().any(|n| boite.join(n).is_file())).collect()
    };
    v.refus = encore_la(plisur_client::ecart::refus_notes(&boite));
    v.attentes = encore_la(plisur_client::ecart::attentes_notees(&boite));
    v.cles_protegees = plisur_client::dossier::protege_par_windows(&plisur_client::identite::fichier(dossier));
    let kit = dossier.join(plisur_client::kit::FICHIER);
    v.kit_sur_le_poste = std::fs::symlink_metadata(&kit).is_ok().then_some(kit);
    match plisur_client::accuses::cles(dossier) {
        Ok(cles) => {
            v.cle_accuses = !cles.is_empty();
            v.cles_facteur = cles.iter().map(plisur_client::accuses::CleFacteur::nommee).collect();
        }
        Err(e) => v.accuses_illisibles = e.to_string(),
    }
    let noms: BTreeMap<String, String> = v.envois.iter().map(|e| (e.id.clone(), e.nom.clone())).collect();
    if v.cle_accuses {
        match plisur_client::accuses::releve(dossier) {
            Ok(r) => {
                v.accuses = r
                    .envois
                    .into_iter()
                    .map(|(envoi, b)| AccuseVu {
                        remise: b.remise(),
                        fichier: noms.get(&envoi).cloned().unwrap_or_default(),
                        envoi,
                        destinataire: b.destinataire,
                        deposes: b.deposes,
                        remis: b.remis,
                        classique: b.classique,
                    })
                    .collect();
            }
            Err(e) => v.accuses_illisibles = e.to_string(),
        }
    }
    Ok(v)
}

/// Une date (secondes depuis 1970, UTC) à l'heure de ce poste, heure d'été comprise, comme sur la maquette :
/// « 22/12/2026 15 h 40 ».
pub fn date(secondes: u64) -> String {
    let decalage = i64::try_from(secondes)
        .ok()
        .and_then(|t| chrono::Local.timestamp_opt(t, 0).single())
        .map_or(0, |d| d.offset().local_minus_utc());
    date_decalee(secondes, decalage)
}

/// Comme [`date`], avec `decalage` secondes d'écart sur le temps universel (essais, fuseau donné).
pub fn date_decalee(secondes: u64, decalage: i32) -> String {
    let ecart = u64::from(decalage.unsigned_abs());
    let secondes = if decalage < 0 { secondes.saturating_sub(ecart) } else { secondes.saturating_add(ecart) };
    let (annee, mois, jour, h, m, _) = plisur_client::date::civile(secondes);
    format!("{jour:02}/{mois:02}/{annee} {h} h {m:02}")
}

/// Une taille en clair : « 1,2 Mo ».
pub fn taille(octets: u64) -> String {
    const UNITES: [&str; 4] = ["Ko", "Mo", "Go", "To"];
    if octets < 1024 {
        return format!("{octets} octets");
    }
    let (mut base, mut unite) = (1024u64, 0usize);
    while unite < 3 && octets.checked_div(base).unwrap_or(0) >= 1024 {
        base = base.saturating_mul(1024);
        unite = unite.saturating_add(1);
    }
    // Arrondi au dixième le plus proche, en entiers (u128 : pas de débordement).
    let dixiemes = u128::from(octets)
        .saturating_mul(10)
        .saturating_add(u128::from(base / 2))
        .checked_div(u128::from(base))
        .unwrap_or(0);
    format!("{},{} {}", dixiemes / 10, dixiemes % 10, UNITES.get(unite).unwrap_or(&"To"))
}

/// Première lettre en capitale et point final : une phrase de la bibliothèque devient une phrase d'écran.
fn phrase(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or_else(String::new, |p| format!("{}{}.", p.to_uppercase(), c.as_str()))
}

/// Extensions des fichiers qui peuvent lancer un programme ou une commande : celles qu'Outlook bloque en pièce jointe
/// (niveau 1), et celles de Linux et macOS. « Ouvrir le fichier » ne les ouvre pas ; « Afficher dans le dossier »
/// reste possible, et Windows y vérifie le programme (marque « venu d'Internet », SmartScreen).
const LANCEURS: &[&str] = &[
    "ade",
    "adp",
    "app",
    "appcontent-ms",
    "application",
    "appref-ms",
    "appimage",
    "asp",
    "aspx",
    "asx",
    "bas",
    "bat",
    "bgi",
    "cab",
    "cer",
    "chm",
    "cmd",
    "cnt",
    "com",
    "command",
    "cpl",
    "crt",
    "csh",
    "der",
    "desktop",
    "diagcab",
    "dmg",
    "exe",
    "fxp",
    "gadget",
    "grp",
    "hlp",
    "hpj",
    "hta",
    "htc",
    "inf",
    "ins",
    "iso",
    "isp",
    "its",
    "jar",
    "jnlp",
    "js",
    "jse",
    "ksh",
    "library-ms",
    "lnk",
    "mad",
    "maf",
    "mag",
    "mam",
    "maq",
    "mar",
    "mas",
    "mat",
    "mau",
    "mav",
    "maw",
    "mcf",
    "mda",
    "mdb",
    "mde",
    "mdt",
    "mdw",
    "mdz",
    "msc",
    "msh",
    "msh1",
    "msh1xml",
    "msh2",
    "msh2xml",
    "mshxml",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "mst",
    "msu",
    "ops",
    "osd",
    "pcd",
    "pif",
    "pkg",
    "pl",
    "plg",
    "prf",
    "prg",
    "printerexport",
    "ps1",
    "ps1xml",
    "ps2",
    "ps2xml",
    "psc1",
    "psc2",
    "psd1",
    "psdm1",
    "psm1",
    "pst",
    "py",
    "pyc",
    "pyo",
    "pyw",
    "pyz",
    "pyzw",
    "reg",
    "run",
    "scf",
    "scr",
    "sct",
    "search-ms",
    "settingcontent-ms",
    "sh",
    "shb",
    "shs",
    "theme",
    "tmp",
    "url",
    "vb",
    "vbe",
    "vbp",
    "vbs",
    "vhd",
    "vhdx",
    "vsmacros",
    "vsw",
    "webpnp",
    "website",
    "ws",
    "wsb",
    "wsc",
    "wsf",
    "wsh",
    "xbap",
    "xll",
    "xnk",
];

/// Vrai si le fichier `nom` peut lancer un programme ou une commande (d'après son extension, sans casse).
pub fn peut_lancer_un_programme(nom: &str) -> bool {
    nom.rsplit_once('.').is_some_and(|(_, ext)| LANCEURS.contains(&ext.to_lowercase().as_str()))
}

/// La ligne d'un refus de la dernière relève, ou d'un envoi qui attend sa suite : ce qui vient de l'expéditeur est
/// rendu affichable.
pub fn ligne_refus(r: &plisur_client::ecart::RefusNote) -> LigneRefus {
    LigneRefus {
        quoi: plisur_client::nom::affichable(&r.quoi).into(),
        raison: plisur_client::nom::affichable(&r.raison).into(),
        fichier: r.fichiers.first().map(String::as_str).unwrap_or_default().into(),
    }
}

/// La ligne de l'écran Reçus pour un reçu ; `ouverts` : les envois déjà ouverts depuis la fenêtre.
pub fn ligne_recu(r: &Recu, ouverts: &BTreeSet<String>) -> LigneRecu {
    let titre = r.chemin.file_name().map_or_else(|| r.chemin.display().to_string(), |n| n.to_string_lossy().into());
    LigneRecu {
        nouveau: !ouverts.contains(&r.envoi),
        absent: false,
        ouvrable: !peut_lancer_un_programme(&titre),
        titre: titre.into(),
        de: r.de.as_str().into(),
        quand: date(r.le).into(),
        taille: taille(r.taille).into(),
        chemin: r.chemin.display().to_string().into(),
        envoi: r.envoi.as_str().into(),
        envoye: r.envoye_le.map(date).unwrap_or_default().into(),
        ancien: plisur_client::ouverture::avertissement_ancien(r.envoye_le, r.le)
            .map(|a| phrase(&a))
            .unwrap_or_default()
            .into(),
        sans_signature: r.mode_a,
        classique: r.classique,
        avertissement: plisur_client::ouverture::avertissement_classique(r.mode_a, r.classique)
            .map(phrase)
            .unwrap_or_default()
            .into(),
    }
}

/// La ligne de l'écran Accusés pour un envoi.
pub fn ligne_accuse(a: &AccuseVu) -> LigneAccuse {
    let titre = if a.fichier.is_empty() { format!("Envoi {}", a.envoi) } else { a.fichier.clone() };
    let remis = a.remise == Remise::Complete;
    let etat = match a.remise {
        Remise::Complete => {
            format!("Remis à {} : {} dépôt(s) sur {}, accusés signés vérifiés.", a.destinataire, a.remis, a.deposes)
        }
        Remise::Coupe => format!(
            "Coupé : {} dépôt(s) sur {} remis, mais l'envoi n'est pas complet : le destinataire ne peut pas encore \
             l'ouvrir. Reprenez-le dans l'onglet Envoyés.",
            a.remis, a.deposes
        ),
        Remise::AutreCompte => format!(
            "L'accusé est au nom du compte {}, pas de celui que vous aviez choisi : la remise n'est pas prouvée. \
             Demandez à l'administrateur.",
            a.destinataire
        ),
        Remise::EnAttente => format!(
            "En attente : {} dépôt(s) sur {} remis. Le facteur n'est pas encore passé, ou le destinataire ne reçoit \
             plus : demandez à l'administrateur.",
            a.remis, a.deposes
        ),
    };
    LigneAccuse {
        titre: titre.into(),
        etat: etat.into(),
        remis,
        classique: a.classique,
        avertissement: if a.classique {
            phrase(plisur_client::accuses::AVERTISSEMENT_CLASSIQUE)
        } else {
            String::new()
        }
        .into(),
    }
}

/// La ligne de l'écran Contacts pour un contact.
pub fn ligne_contact(c: &ContactVu) -> LigneContact {
    let etat = if c.verifie {
        "Vérifié : vous pouvez lui envoyer des fichiers."
    } else if c.cle_changee {
        "SA CLÉ A CHANGÉ : envoi bloqué. Appelez-le pour savoir pourquoi, puis comparez le nouveau numéro."
    } else {
        "À vérifier : comparez le numéro de sécurité avec lui, de vive voix."
    };
    LigneContact { nom: c.nom.as_str().into(), etat: etat.into(), verifie: c.verifie }
}

/// La ligne de l'écran Envoyés pour un envoi ; `accuses` : ce que les accusés signés en disent, par envoi ;
/// `cle_accuses` : la clé du facteur est connue.
pub fn ligne_envoi(e: &Resume, accuses: &BTreeMap<&str, &AccuseVu>, cle_accuses: bool) -> LigneEnvoi {
    let a = accuses.get(e.id.as_str());
    let remis = e.termine && a.is_some_and(|a| a.remise == Remise::Complete);
    let (court, etat) = if !e.termine {
        (
            "Coupé",
            format!(
                "Coupé : {} morceau(x) sur {} partis. Choisissez-le pour le reprendre ou l'abandonner.",
                e.deposes, e.morceaux
            ),
        )
    } else if let Some(a) = a.filter(|_| remis) {
        ("Remis", format!("Remis à {} : accusés signés vérifiés.", a.destinataire))
    } else if let Some(a) = a.filter(|a| a.remise == Remise::AutreCompte) {
        ("Déposé", format!("Déposé, mais l'accusé est au nom d'un autre compte ({}) : voir Accusés.", a.destinataire))
    } else if let Some(a) = a {
        ("Déposé", format!("Déposé ; {} dépôt(s) sur {} remis d'après les accusés signés.", a.remis, a.deposes))
    } else if e.compte.is_none() {
        ("Déposé", "Déposé dans un dossier, pas sur un serveur : la remise ne se prouve pas.".to_owned())
    } else if cle_accuses {
        let t =
            "Déposé sur le serveur. La remise se prouve par les accusés : « Relever les accusés » (onglet Accusés).";
        ("Déposé", t.to_owned())
    } else {
        let t = "Déposé sur le serveur. Sans la clé du facteur, la remise ne peut pas être prouvée (onglet Accusés).";
        ("Déposé", t.to_owned())
    };
    LigneEnvoi {
        titre: e.nom.as_str().into(),
        pour: e.pour.as_str().into(),
        quand: date(e.cree_le).into(),
        taille: taille(e.taille).into(),
        etat_court: court.into(),
        etat: etat.into(),
        remis,
        coupe: !e.termine,
        id: e.id.as_str().into(),
        compte: e.compte.as_deref().unwrap_or_default().into(),
    }
}

/// Ce que l'écran « Clé et récupération » dit de la protection des clés de ce poste.
pub fn protection_en_clair(protegees: bool) -> String {
    if protegees {
        "Clés protégées par Windows (DPAPI) : illisibles hors de votre session Windows sur ce poste.".into()
    } else if cfg!(windows) {
        "Clés pas encore protégées par Windows : elles le seront à la prochaine ouverture de Plisur.".into()
    } else {
        "Clés dans des fichiers réservés à votre compte (droits 600). Chiffrez le disque de ce poste (LUKS, \
         FileVault) : c'est lui qui les protège si le poste est volé."
            .into()
    }
}

/// La commande qui ouvre un fichier avec son programme habituel, ou le montre dans son dossier : un programme et ses
/// arguments, sans aucun shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lancement {
    /// Le programme (chemin complet sous Windows et macOS).
    pub programme: PathBuf,
    /// Ses arguments ; sous Windows, passés tels quels (déjà entre guillemets).
    pub arguments: Vec<OsString>,
}

/// La commande pour `chemin` : l'Explorateur sous Windows, `open` sous macOS, `xdg-open` ailleurs. Sous Windows, le
/// chemin est mis entre guillemets (un nom peut contenir une virgule, que l'Explorateur prendrait pour un séparateur) ;
/// un chemin qui contiendrait lui-même un guillemet est refusé.
pub fn lancement(chemin: &Path, dans_le_dossier: bool) -> Result<Lancement, Erreur> {
    if !chemin.is_absolute() || chemin.to_string_lossy().contains('"') {
        return Err(Erreur::new(format!("{} : chemin refusé", chemin.display())));
    }
    Ok(lancement_du_systeme(chemin, dans_le_dossier))
}

#[cfg(windows)]
fn lancement_du_systeme(chemin: &Path, dans_le_dossier: bool) -> Lancement {
    let racine = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut a = OsString::from(if dans_le_dossier { "/select,\"" } else { "\"" });
    a.push(chemin.as_os_str());
    a.push("\"");
    Lancement { programme: racine.join("explorer.exe"), arguments: vec![a] }
}

#[cfg(target_os = "macos")]
fn lancement_du_systeme(chemin: &Path, dans_le_dossier: bool) -> Lancement {
    let mut arguments: Vec<OsString> = if dans_le_dossier { vec!["-R".into()] } else { Vec::new() };
    arguments.push(chemin.as_os_str().to_owned());
    Lancement { programme: PathBuf::from("/usr/bin/open"), arguments }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn lancement_du_systeme(chemin: &Path, dans_le_dossier: bool) -> Lancement {
    let cible = if dans_le_dossier { chemin.parent().unwrap_or(chemin) } else { chemin };
    Lancement { programme: PathBuf::from("xdg-open"), arguments: vec![cible.as_os_str().to_owned()] }
}

/// Ouvre le fichier reçu `chemin` avec son programme habituel, ou (`dans_le_dossier`) le montre dans son dossier. Un
/// fichier qui peut lancer un programme n'est jamais ouvert ainsi ; un lien ou un dossier non plus.
pub fn ouvrir_avec_le_systeme(chemin: &Path, dans_le_dossier: bool) -> Result<(), Erreur> {
    let m = std::fs::symlink_metadata(chemin).map_err(|_| {
        Erreur::new(format!("{} : introuvable (déplacé ou effacé depuis qu'il a été reçu ?)", chemin.display()))
    })?;
    if !m.is_file() {
        return Err(Erreur::new(format!("{} : un fichier ordinaire est attendu", chemin.display())));
    }
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !dans_le_dossier && peut_lancer_un_programme(&nom) {
        return Err(Erreur::new(format!(
            "« {nom} » peut lancer un programme : Plisur ne l'ouvre pas lui-même. Vérifiez auprès de l'expéditeur \
             qu'il vous l'a bien envoyé avant de l'ouvrir depuis son dossier."
        )));
    }
    let l = lancement(chemin, dans_le_dossier)?;
    let mut commande = std::process::Command::new(&l.programme);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        for a in &l.arguments {
            commande.raw_arg(a);
        }
    }
    #[cfg(not(windows))]
    commande.args(&l.arguments);
    commande.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let mut enfant =
        commande.spawn().map_err(|e| Erreur::new(format!("{} ne se lance pas : {e}", l.programme.display())))?;
    // Attendu à part : ni processus zombie ni fenêtre bloquée.
    drop(std::thread::spawn(move || {
        let _ = enfant.wait();
    }));
    Ok(())
}

/// Enregistre une copie du fichier reçu `source` dans le dossier existant `vers`, sans jamais rien écraser (« nom (2)
/// »…), avec la marque « venu d'Internet » sous Windows, entière ou pas du tout ; rend le chemin écrit.
pub fn enregistrer_copie(source: &Path, vers: &Path) -> Result<PathBuf, Erreur> {
    let m = std::fs::symlink_metadata(source).map_err(|_| {
        Erreur::new(format!("{} : introuvable (déplacé ou effacé depuis qu'il a été reçu ?)", source.display()))
    })?;
    if !m.is_file() {
        return Err(Erreur::new(format!("{} : un fichier ordinaire est attendu", source.display())));
    }
    if !std::fs::metadata(vers).is_ok_and(|m| m.is_dir()) {
        return Err(Erreur::new(format!("{} : un dossier existant est attendu", vers.display())));
    }
    let nom = source.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if !plisur_client::nom::nom_de_fichier_valide(nom) {
        return Err(Erreur::new(format!("{} : nom de fichier refusé", source.display())));
    }
    // Copie sous un nom provisoire, marquée, puis renommée : une copie coupée (disque plein, clé USB retirée) ne passe
    // jamais pour le fichier entier.
    let provisoire = vers.join(plisur_client::ouverture::nom_provisoire(nom));
    let _ = std::fs::remove_file(&provisoire);
    std::fs::copy(source, &provisoire)
        .map_err(|e| Erreur::new(format!("{} : {e}", vers.display())))
        .and_then(|_| {
            plisur_client::ouverture::marquer_venu_d_internet(&provisoire);
            plisur_client::ouverture::placer_libre(&provisoire, vers, nom, &mut |_| Ok(()))
        })
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&provisoire);
        })
}

/// Enregistre une copie du reçu `r` dans `vers` ([`enregistrer_copie`]) et le note ouvert ; rend le message pour
/// l'écran.
pub fn enregistrer_recu(dossier: &Path, r: &Recu, vers: &Path) -> Result<String, Erreur> {
    let copie = enregistrer_copie(&r.chemin, vers)?;
    plisur_client::historique::marquer_ouvert(dossier, &r.envoi)?;
    Ok(format!(
        "Copie enregistrée : {}. Elle porte, comme l'original, la marque « venu d'Internet » sous Windows.",
        copie.display()
    ))
}

/// Exporte les accusés vérifiés de ce poste dans un nouveau dossier sous `vers` (`plisur_client::accuses::exporter`).
pub fn exporter_accuses(dossier: &Path, vers: &Path) -> Result<String, Erreur> {
    let noms = Envoi::noms(dossier);
    let e = plisur_client::accuses::exporter(dossier, vers, &noms, maintenant())?;
    Ok(format!(
        "{} accusé(s) de {} envoi(s) exporté(s) dans {}, avec la clé du facteur et le relevé (releve.csv). Qui le \
         reçoit le vérifie avec « plisur accuses verifier <dossier> ».",
        e.accuses,
        e.envois,
        e.dossier.display()
    ))
}

/// Retire du poste les accusés des envois remis depuis plus de `jours` jours (`plisur_client::accuses::ranger`).
pub fn ranger_accuses(dossier: &Path, jours: &str) -> Result<String, Erreur> {
    let n: u32 = jours.trim().parse().map_err(|_| Erreur::new("nombre de jours attendu (par exemple 365)"))?;
    let r = plisur_client::accuses::ranger(dossier, n, maintenant())?;
    Ok(format!(
        "{} accusé(s) retiré(s) du poste : {} envoi(s) remis depuis plus de {n} jour(s). Les envois pas encore remis \
         et les accusés refusés restent.",
        r.accuses,
        r.envois.len()
    ))
}

/// Vrai si `a` et `b` sont sur le même disque, ou si on ne sait pas le dire.
fn meme_disque(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev(),
            _ => true,
        }
    }
    #[cfg(not(unix))]
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.components().next() == b.components().next(),
        _ => true,
    }
}

/// Enregistre une copie lisible du kit dans `vers`. Sur un autre disque que celui de Plisur (une clé USB), elle est
/// aussitôt relue et vérifiée : il ne reste qu'à la ranger. Sur le même disque, elle se perdrait avec l'ordinateur : la
/// vérification reste à demander, une fois la copie ailleurs. Rend son chemin et ce qu'il faut dire.
pub fn enregistrer_kit(dossier: &Path, vers: &Path) -> Result<(PathBuf, String), Erreur> {
    let c = plisur_client::kit::enregistrer_copie(dossier, vers)?;
    let ou = c.display().to_string();
    if meme_disque(dossier, &c) {
        let t = format!(
            "Copie du kit : {ou}. Elle est encore sur cet ordinateur : mettez-la sur une clé USB ou imprimez-la, puis \
             vérifiez-la. Elle est en clair : qui la lit peut ouvrir vos fichiers."
        );
        return Ok((c, t));
    }
    plisur_client::kit::verifier_copie(dossier, &c, maintenant())?;
    let t = format!(
        "Copie du kit enregistrée et vérifiée : {ou}. Elle est en clair : rangez-la loin de cet ordinateur, puis effacez \
         le kit d'ici."
    );
    Ok((c, t))
}

/// Vérifie que le kit de récupération `fichier` est bien celui de l'identité de ce poste.
pub fn verifier_kit(dossier: &Path, fichier: &Path) -> Result<String, Erreur> {
    let (kit, copie) = plisur_client::kit::verifier_copie(dossier, fichier, maintenant())?;
    Ok(format!(
        "Kit valide : il appartient à « {} » et rouvrirait vos fichiers sur un poste neuf. {}",
        kit.nom(),
        if copie {
            "Rangez-le loin de ce poste."
        } else {
            "C'est le fichier d'origine : vérifiez aussi la copie que vous gardez à part."
        }
    ))
}

/// Le reçu montré à la ligne `i` de l'écran Reçus (le plus récent en haut).
pub fn recu_a_la_ligne(v: &Vue, i: i32) -> Option<&Recu> {
    v.recus.iter().rev().nth(usize::try_from(i).ok()?)
}

/// Le texte qui dit le résultat d'un envoi.
pub fn texte_du_bilan(id: &str, b: &Bilan) -> String {
    let avis = b.avis.as_deref().map(|a| format!("\n{a}")).unwrap_or_default();
    format!(
        "Envoi {id} : {} morceau(x) déposé(s) cette fois, {} déjà parti(s), sur {} ; manifeste signé déposé : envoi \
         complet. Le destinataire l'ouvrira après avoir vérifié votre signature.{avis}",
        b.deposes, b.deja, b.total
    )
}

fn connecter(dossier: &Path, identite: &Identite) -> Result<Connexion, Erreur> {
    let serveur = Serveur::lire(dossier)?;
    let cle = plisur_client::ssh::cle_ssh(dossier, identite.nom())?;
    Connexion::connecter(&serveur, &cle)
}

/// Écrit dans `vers` les deux fichiers à remettre à l'administrateur (`plisur_client::cles_publiques`).
pub fn enregistrer_cles(dossier: &Path, vers: &Path) -> Result<String, Erreur> {
    let c = plisur_client::cles_publiques::enregistrer(dossier, vers)?;
    let nom = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(format!(
        "Deux fichiers écrits dans {} : {} et {}. Remettez-les à l'administrateur ; ils ne contiennent que des clés \
         publiques.",
        vers.display(),
        nom(&c.reception),
        nom(&c.ssh)
    ))
}

/// Ajoute la clé publique du facteur lue dans `fichier` : l'actuelle, ou une ancienne avec sa limite.
pub fn ajouter_cle_accuses(dossier: &Path, fichier: &Path) -> Result<String, Erreur> {
    let (cle, deja) = plisur_client::accuses::ajouter_cle(dossier, &plisur_client::dossier::lire(fichier)?)?;
    Ok(cle.message(deja))
}

/// Enregistre le serveur tapé ou collé dans l'onglet Serveur. Aucune connexion : l'empreinte vient de l'administrateur,
/// et chaque connexion la vérifie.
pub fn choisir_serveur(dossier: &Path, s: &Serveur) -> Result<String, Erreur> {
    s.enregistrer(dossier)?;
    Ok(format!(
        "Serveur enregistré : {}:{}, compte « {} ». Un serveur qui présente une autre empreinte sera refusé.",
        s.hote, s.port, s.compte
    ))
}

/// Lit un fichier de connexion et remplit l'onglet Serveur avec : rien n'est enregistré avant que l'utilisateur ait
/// comparé l'empreinte et pressé « Enregistrer ce serveur ».
pub fn lire_connexion(f: &FenetrePlisur, fichier: &Path) {
    let r = plisur_client::connexion::FichierConnexion::lire(fichier).map(|c| {
        f.set_serveur_adresse(c.serveur.hote.as_str().into());
        f.set_serveur_port(c.serveur.port.to_string().into());
        f.set_serveur_compte(c.serveur.compte.as_str().into());
        f.set_serveur_empreinte(c.serveur.empreinte.as_str().into());
        f.set_connexion_cle_accuses(c.cle_accuses.unwrap_or_default().into());
        f.set_connexion_lue(true);
        "Renseignements lus, rien n'est encore enregistré. Comparez l'empreinte avec celle que l'administrateur vous dit \
         de vive voix, puis « Enregistrer ce serveur »."
            .to_owned()
    });
    if r.is_ok() || !f.get_echange_explique() {
        f.set_echange_explique(false);
        f.set_page(2);
        f.set_onglet(5);
    }
    dire(f, r);
}

/// Essaie la connexion à `s`, sans rien enregistrer.
pub fn essayer_serveur(dossier: &Path, s: &Serveur) -> Result<String, Erreur> {
    let mesure = plisur_client::diagnostic::reseau_mesure(s.essayer(dossier)?);
    let enregistre = Serveur::lire(dossier).is_ok_and(|e| e == *s);
    Ok(format!(
        "{} Le serveur accepte votre compte et votre clé.{}",
        phrase(&mesure.texte),
        if enregistre { "" } else { " Enregistrez ce serveur pour vous en servir." }
    ))
}

/// Envoie `fichier` au contact `contact` (vérifié), pour son compte `compte` sur le serveur choisi. En cas de coupure,
/// l'erreur dit comment reprendre ; l'envoi reste en cours sur le poste.
pub fn envoyer(dossier: &Path, contact: &str, compte: &str, fichier: &Path, maintenant: u64) -> Result<String, Erreur> {
    envoyer_suivi(dossier, contact, compte, fichier, maintenant, &mut |_| {})
}

/// Comme [`envoyer`], en disant où en est l'envoi après chaque morceau (avancement, avis « connexion lente »).
pub fn envoyer_suivi(
    dossier: &Path,
    contact: &str,
    compte: &str,
    fichier: &Path,
    maintenant: u64,
    suivi: &mut dyn FnMut(&Avancement),
) -> Result<String, Erreur> {
    plisur_client::ssh::verifier_compte(compte)?;
    let identite = Identite::lire(dossier)?;
    let carnet = Carnet::ouvrir(dossier)?;
    let mut envoi = Envoi::nouveau(dossier, &carnet, contact, fichier, maintenant)?;
    envoi.vers_compte(compte)?;
    let id = envoi.id().to_owned();
    let coupe = |e: Erreur| Erreur::new(format!("{e}\nL'envoi {id} est gardé : reprenez-le dans l'onglet Envoyés."));
    let mut connexion = connecter(dossier, &identite).map_err(coupe)?;
    let r = DepotServeur::new(&mut connexion, compte)
        .map(|d| d.noter_dans(dossier))
        .and_then(|mut d| envoi.poursuivre_suivi(&identite, &carnet, &mut d, suivi));
    connexion.fermer();
    r.map(|b| texte_du_bilan(&id, &b)).map_err(coupe)
}

/// Reprend l'envoi coupé `id` pour le compte `compte`.
pub fn reprendre(dossier: &Path, id: &str, compte: &str) -> Result<String, Erreur> {
    reprendre_suivi(dossier, id, compte, &mut |_| {})
}

/// Comme [`reprendre`], avec le suivi de [`envoyer_suivi`].
pub fn reprendre_suivi(
    dossier: &Path,
    id: &str,
    compte: &str,
    suivi: &mut dyn FnMut(&Avancement),
) -> Result<String, Erreur> {
    let identite = Identite::lire(dossier)?;
    let carnet = Carnet::ouvrir(dossier)?;
    let mut envoi = Envoi::reprendre(dossier, id)?;
    envoi.vers_compte(compte)?;
    let mut connexion = connecter(dossier, &identite)?;
    let r = DepotServeur::new(&mut connexion, compte)
        .map(|d| d.noter_dans(dossier))
        .and_then(|mut d| envoi.poursuivre_suivi(&identite, &carnet, &mut d, suivi));
    connexion.fermer();
    r.map(|b| texte_du_bilan(id, &b))
}

/// Abandonne l'envoi coupé `id` (`plisur_client::envoi::Envoi::abandonner`).
pub fn abandonner(dossier: &Path, id: &str) -> Result<String, Erreur> {
    let nom = Envoi::abandonner(dossier, id)?;
    Ok(format!(
        "Envoi de « {nom} » abandonné. Votre fichier n'est pas touché ; ce qui est déjà parti reste chiffré, \
         illisible sans la suite."
    ))
}

/// Relève ce qui attend sur le serveur : télécharge, vérifie, ouvre dans `vers`, puis efface sur le serveur ce qui est
/// ouvert (confirmation de réception).
pub fn relever_recus(dossier: &Path, vers: &Path) -> Result<String, Erreur> {
    relever_recus_avec_kit(dossier, vers, None)
}

/// Comme [`relever_recus`], avec en plus le fichier d'un kit de récupération : sur un poste neuf, il rouvre ce qui
/// était envoyé à l'identité de l'ancien.
pub fn relever_recus_avec_kit(dossier: &Path, vers: &Path, kit: Option<&Path>) -> Result<String, Erreur> {
    // Lu avant toute connexion : un mauvais fichier se dit tout de suite.
    let kit = kit.map(plisur_client::kit::Kit::lire).transpose()?;
    let identite = Identite::lire(dossier)?;
    let carnet = Carnet::ouvrir(dossier)?;
    plisur_client::dossier::preparer(vers)?;
    let mut connexion = connecter(dossier, &identite)?;
    let r =
        plisur_client::ssh::recevoir_et_ouvrir(&mut connexion, &identite, &carnet, dossier, vers, false, kit.as_ref());
    connexion.fermer();
    let r = r?;
    let o = &r.ouverture;
    let mut t = if o.ouverts.is_empty() && o.refuses.is_empty() && o.incomplets.is_empty() {
        "Rien de nouveau sur le serveur.".to_owned()
    } else {
        format!(
            "{} fichier(s) ouvert(s) dans {}, {} refusé(s), {} incomplet(s) (rouverts à la prochaine relève).",
            o.ouverts.len(),
            vers.display(),
            o.refuses.len(),
            o.incomplets.len()
        )
    };
    for f in &o.refuses {
        t.push_str(&format!("\nREFUSÉ {} : {}", f.quoi, f.raison));
    }
    if !o.refuses.is_empty() {
        t.push_str(
            "\n« Mettre de côté », dans Reçus, range un refus à part pour qu'il ne revienne plus : rien n'est détruit.",
        );
    }
    for a in &r.avis {
        t.push_str(&format!("\n{a}"));
    }
    match &r.reception.interrompue {
        Some(e) => Err(Erreur::new(format!("Relève interrompue, le reste viendra à la prochaine : {e}\n{t}"))),
        None => Ok(t),
    }
}

/// Met de côté le refus, ou l'envoi incomplet, de la dernière relève dont `fichier` fait partie : ses fichiers,
/// toujours chiffrés, vont dans `recus/ecartes/` du dossier du client et ne reviennent plus.
pub fn ecarter_refus(dossier: &Path, fichier: &str) -> Result<String, Erreur> {
    let boite = dossier.join(plisur_client::ssh::DOSSIER_BOITE);
    let noms = plisur_client::ecart::ecarter(&boite, fichier)?;
    Ok(format!(
        "Mis de côté, toujours chiffré ({} fichier(s) dans {}) : il ne reviendra plus. Rien n'est détruit.",
        noms.len(),
        boite.join(plisur_client::ecart::DOSSIER_ECARTES).display()
    ))
}

/// Relève les accusés signés du facteur.
pub fn relever_accuses(dossier: &Path) -> Result<String, Erreur> {
    let identite = Identite::lire(dossier)?;
    let mut connexion = connecter(dossier, &identite)?;
    let r = plisur_client::accuses::relever(&mut connexion, dossier);
    connexion.fermer();
    let r = r?;
    let mut t = format!("{} accusé(s) téléchargé(s) et vérifié(s).", r.telecharges);
    for (quoi, e) in &r.refuses {
        t.push_str(&format!("\nREFUSÉ {quoi} : {e}"));
    }
    Ok(t)
}

/// Ajoute la carte d'un correspondant, lue dans `fichier`.
pub fn ajouter_carte(dossier: &Path, fichier: &Path) -> Result<String, Erreur> {
    let carte = Carte::depuis_texte(&plisur_client::dossier::lire(fichier)?)?;
    let nom = carte.nom.clone();
    Ok(Carnet::ouvrir(dossier)?.ajouter(carte)?.message(&nom))
}

/// Le numéro de sécurité à comparer avec `nom`.
pub fn numero(dossier: &Path, nom: &str) -> Result<String, Erreur> {
    let moi = Identite::lire(dossier)?.carte()?;
    Carnet::ouvrir(dossier)?.numero(nom, &moi)
}

/// Marque `nom` vérifié si `saisi` est son numéro de sécurité.
pub fn verifier_contact(dossier: &Path, nom: &str, saisi: &str, maintenant: u64) -> Result<String, Erreur> {
    let moi = Identite::lire(dossier)?.carte()?;
    Carnet::ouvrir(dossier)?.verifier(nom, saisi, &moi, maintenant)?;
    Ok(format!("Contact « {nom} » vérifié : vous pouvez lui envoyer des fichiers."))
}

/// Écrit sa propre carte dans `vers` (un dossier), pour la donner à ses correspondants ; rend le chemin écrit.
pub fn enregistrer_ma_carte(dossier: &Path, vers: &Path) -> Result<PathBuf, Erreur> {
    let identite = Identite::lire(dossier)?;
    plisur_client::dossier::preparer(vers)?;
    let f = vers.join(format!("carte_plisur_{}.txt", identite.nom_de_fichier()));
    plisur_client::dossier::ecrire_prive(&f, identite.carte()?.texte().as_bytes(), false)?;
    Ok(f)
}

fn modele<T: Clone + 'static>(lignes: Vec<T>) -> slint::ModelRc<T> {
    Rc::new(slint::VecModel::from(lignes)).into()
}

/// Montre `v` dans la fenêtre.
pub fn montrer(f: &FenetrePlisur, v: &Vue) {
    f.set_identite_presente(v.nom.is_some());
    f.set_nom(v.nom.clone().unwrap_or_default().into());
    f.set_empreinte(v.empreinte.clone().into());
    f.set_serveur(v.serveur.clone().into());
    // Les champs reprennent le serveur enregistré, sans toucher à une saisie en cours.
    if let Some(s) = v.serveur_choisi.as_ref().filter(|_| f.get_serveur_adresse().is_empty()) {
        f.set_serveur_adresse(s.hote.as_str().into());
        f.set_serveur_port(s.port.to_string().into());
        f.set_serveur_compte(s.compte.as_str().into());
        f.set_serveur_empreinte(s.empreinte.as_str().into());
    }
    f.set_contacts_verifies(modele(v.verifies.iter().map(|n| n.as_str().into()).collect()));
    f.set_contacts_a_verifier(i32::try_from(v.a_verifier).unwrap_or(i32::MAX));
    let coupe = v.envois.iter().position(|e| !e.termine).and_then(|i| i32::try_from(i).ok());
    f.set_premier_coupe(coupe.unwrap_or(-1));
    if usize::try_from(f.get_contact_choisi()).map_or(true, |i| i >= v.verifies.len()) {
        f.set_contact_choisi(if v.verifies.is_empty() { -1 } else { 0 });
    }
    // Reçus : le plus récent en haut.
    let ligne = |r: &Recu| {
        let absent = v.absents.contains(&r.envoi);
        let l = ligne_recu(r, &v.ouverts);
        LigneRecu { absent, nouveau: l.nouveau && !absent, ..l }
    };
    f.set_recus(modele(v.recus.iter().rev().map(ligne).collect()));
    let nouveaux = v.recus.iter().filter(|r| !v.ouverts.contains(&r.envoi) && !v.absents.contains(&r.envoi)).count();
    f.set_recus_nouveaux(i32::try_from(nouveaux).unwrap_or(i32::MAX));
    f.set_recus_illisibles(i32::try_from(v.recus_illisibles).unwrap_or(i32::MAX));
    f.set_refus(modele(v.refus.iter().map(ligne_refus).collect()));
    f.set_attentes(modele(v.attentes.iter().map(ligne_refus).collect()));
    f.set_dossier_recus(v.dossier_recus.display().to_string().into());
    let documents: slint::SharedString =
        v.dossier_recus.parent().unwrap_or(&v.dossier_recus).display().to_string().into();
    if f.get_destination().is_empty() {
        f.set_destination(documents.clone());
    }
    if f.get_export_vers().is_empty() {
        f.set_export_vers(documents.clone());
    }
    if f.get_cles_vers().is_empty() {
        f.set_cles_vers(documents);
    }
    let par_envoi: BTreeMap<&str, &AccuseVu> = v.accuses.iter().map(|a| (a.envoi.as_str(), a)).collect();
    f.set_envois(modele(v.envois.iter().map(|e| ligne_envoi(e, &par_envoi, v.cle_accuses)).collect()));
    f.set_envois_illisibles(i32::try_from(v.envois_illisibles).unwrap_or(i32::MAX));
    f.set_protection(protection_en_clair(v.cles_protegees).into());
    f.set_cles_protegees(v.cles_protegees);
    f.set_kit_sur_le_poste(v.kit_sur_le_poste.as_ref().map(|k| k.display().to_string()).unwrap_or_default().into());
    f.set_kit_verifie(v.kit_verifie_le.map(date).unwrap_or_default().into());
    f.set_accuses(modele(v.accuses.iter().map(ligne_accuse).collect()));
    f.set_cle_accuses_presente(v.cle_accuses);
    f.set_cles_facteur(modele(v.cles_facteur.iter().map(|c| c.as_str().into()).collect()));
    f.set_accuses_illisibles(v.accuses_illisibles.as_str().into());
    f.set_contacts(modele(v.contacts.iter().map(ligne_contact).collect()));
    coffre_ecran::montrer_coffre(f, &v.coffre);
    f.set_coffre_illisibles(i32::try_from(v.coffre.illisibles).unwrap_or(i32::MAX));
    f.set_coffre_dossier(v.dossier_coffre.display().to_string().into());
    f.set_copies_en_clair(i32::try_from(v.copies_en_clair).unwrap_or(i32::MAX));
}

fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Un message se montre là où l'on est quand il arrive, et pas sur les autres pages.
fn dire(f: &FenetrePlisur, r: Result<String, Erreur>) {
    f.set_message_lieu(f.get_lieu());
    match r {
        Ok(m) => {
            f.set_message_erreur(false);
            f.set_message(m.into());
        }
        Err(e) => {
            f.set_message_erreur(true);
            f.set_message(e.to_string().into());
        }
    }
}

/// Fait une action longue hors de la fenêtre, puis montre son résultat.
fn en_arriere_plan(
    f: &FenetrePlisur,
    dossier: PathBuf,
    action: impl FnOnce(&Path) -> Result<String, Erreur> + Send + 'static,
) {
    en_arriere_plan_puis(f, dossier, action, |_| {}, |_| {});
}

/// Comme [`en_arriere_plan`], puis, si l'action a réussi, `ensuite` dans la fenêtre (fermer un champ) ; `enfin`, dans
/// tous les cas, une fois le nouvel état montré.
fn en_arriere_plan_puis(
    f: &FenetrePlisur,
    dossier: PathBuf,
    action: impl FnOnce(&Path) -> Result<String, Erreur> + Send + 'static,
    ensuite: impl FnOnce(&FenetrePlisur) + Send + 'static,
    enfin: impl FnOnce(&FenetrePlisur) + Send + 'static,
) {
    f.set_en_cours(true);
    f.set_message("".into());
    f.set_avis_lent("".into());
    f.set_progression(-1.0);
    let faible = f.as_weak();
    std::thread::spawn(move || {
        let r = action(&dossier);
        let v = vue(&dossier);
        let _ = faible.upgrade_in_event_loop(move |f| {
            f.set_en_cours(false);
            if r.is_ok() {
                ensuite(&f);
            }
            dire(&f, r);
            if let Ok(v) = v {
                montrer(&f, &v);
            }
            enfin(&f);
        });
    });
}

/// Le suivi d'un envoi à l'écran : la barre d'avancement, et l'avis « connexion lente » dès qu'il apparaît.
fn suivi_fenetre(f: &FenetrePlisur) -> impl FnMut(&Avancement) + Send + 'static {
    let faible = f.as_weak();
    move |a: &Avancement| {
        #[allow(clippy::cast_precision_loss)] // une barre d'avancement : la précision d'un f32 suffit
        let p = if a.octets_total == 0 { 1.0 } else { a.octets_faits as f32 / a.octets_total as f32 };
        let avis = a.avis.clone().unwrap_or_default();
        let _ = faible.upgrade_in_event_loop(move |f| {
            f.set_progression(p);
            f.set_avis_lent(avis.into());
        });
    }
}

/// Montre le résultat d'une action courte (sur le poste seulement), puis l'état du poste.
fn sur_le_poste(f: &FenetrePlisur, dossier: &Path, r: Result<String, Erreur>) {
    dire(f, r);
    if let Ok(v) = vue(dossier) {
        montrer(f, &v);
    }
}

/// Le dossier d'un élément glissé : lui-même si c'est un dossier, sinon celui qui le contient.
fn dossier_de(chemin: &Path) -> slint::SharedString {
    let d = if chemin.is_dir() { chemin } else { chemin.parent().unwrap_or(chemin) };
    d.display().to_string().into()
}

/// Un fichier glissé sur la fenêtre. Dans Mon coffre (et à l'accueil, tant qu'aucun serveur n'est choisi), il est rangé
/// au coffre : une copie chiffrée, sur ce poste. Ailleurs il remplit un champ : sur l'onglet Contacts, une carte à
/// ajouter ; sur Clé et récupération, la copie du kit à vérifier ; sur Reçus (champ du kit ouvert), le kit ; sur Reçus (champ de copie ouvert) et Accusés (champ
/// d'export ouvert), le dossier où écrire (celui du fichier si c'est un fichier) ; sur Serveur, la clé des accusés, ou
/// le dossier où écrire vos clés publiques ; ailleurs, le fichier à envoyer (l'onglet Envoyer s'affiche). Rien ne part
/// tant que l'utilisateur n'a pas cliqué.
pub fn fichier_depose(f: &FenetrePlisur, chemin: &Path) {
    let texte: slint::SharedString = chemin.display().to_string().into();
    f.set_survol(false);
    if !f.get_identite_presente() {
        return;
    }
    if f.get_page() != 1 && plisur_client::connexion::FichierConnexion::en_est_un(chemin) {
        return lire_connexion(f, chemin);
    }
    match f.get_page() {
        1 => return f.invoke_deposer_au_coffre(texte),
        0 if f.get_serveur().is_empty() => {
            f.invoke_aller(1);
            return f.invoke_deposer_au_coffre(texte);
        }
        0 => {
            f.invoke_aller(2);
            f.set_onglet(0);
        }
        3 => return f.set_kit_a_verifier(texte),
        _ => {}
    }
    match f.get_onglet() {
        4 => f.set_carte_a_ajouter(texte),
        1 if f.get_reception_kit_ouverte() => f.set_kit_de_reception(texte),
        1 if f.get_enregistrement_ouvert() => f.set_destination(dossier_de(chemin)),
        5 if chemin.is_dir() => f.set_cles_vers(texte),
        5 => f.set_cle_accuses_a_ajouter(texte),
        3 if f.get_export_ouvert() => f.set_export_vers(dossier_de(chemin)),
        _ => {
            f.set_onglet(0);
            f.set_fichier(texte);
        }
    }
}

/// Un rectangle à l'écran, en pixels physiques.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cadre {
    /// Bord gauche.
    pub x: i32,
    /// Bord du haut.
    pub y: i32,
    /// Largeur.
    pub largeur: i32,
    /// Hauteur.
    pub hauteur: i32,
}

/// La place de la fenêtre pour qu'elle tienne à l'écran, au-dessus d'une barre des tâches haute de `barre` ; `None` si
/// elle tient déjà. Sur un petit écran (1280 × 720 points, un portable courant), la fenêtre par défaut passerait
/// derrière la barre des tâches, avec les messages d'état écrits tout en bas. On la remonte d'abord, on la réduit ensuite.
#[must_use]
pub fn tenir_a_l_ecran(ecran: Cadre, fenetre: Cadre, barre: i32) -> Option<Cadre> {
    let hauteur_libre = ecran.hauteur.saturating_sub(barre);
    if ecran.largeur <= 0 || hauteur_libre <= 0 {
        return None; // écran inconnu : on ne touche à rien
    }
    let largeur = fenetre.largeur.min(ecran.largeur);
    let hauteur = fenetre.hauteur.min(hauteur_libre);
    let voulu = Cadre {
        x: fenetre.x.min(ecran.x.saturating_add(ecran.largeur.saturating_sub(largeur))).max(ecran.x),
        y: fenetre.y.min(ecran.y.saturating_add(hauteur_libre.saturating_sub(hauteur))).max(ecran.y),
        largeur,
        hauteur,
    };
    (voulu != fenetre).then_some(voulu)
}

/// Nombre d'onglets de la fenêtre (`ui/plisur.slint`).
const ONGLETS: usize = 6;

/// Début (`dernier` faux) ou Fin (vrai) dans la barre d'onglets : autant de flèches qu'il en faut pour aller au bout,
/// où la barre s'arrête d'elle-même. Le `TabWidget` de Slint garde pour lui l'onglet visé ; passer par ses flèches
/// déplace ensemble le cadre de focus et ce que lit le lecteur d'écran, et Espace ouvre comme d'habitude. Si le focus
/// est ailleurs (un bouton), ces flèches n'y font rien.
fn viser_onglet_du_bout(f: &FenetrePlisur, dernier: bool) {
    use slint::platform::{Key, WindowEvent};
    let fleche: slint::SharedString = if dernier { Key::RightArrow } else { Key::LeftArrow }.into();
    for _ in 1..ONGLETS {
        // Une erreur ici ne coûte que le déplacement : rien à annoncer.
        let _ = f.window().dispatch_event_with_result(WindowEvent::KeyPressed { text: fleche.clone() });
    }
}

/// Le serveur tel qu'il est saisi dans l'onglet Serveur.
fn serveur_saisi(f: &FenetrePlisur) -> Result<Serveur, Erreur> {
    Serveur::depuis_saisie(
        &f.get_serveur_adresse(),
        &f.get_serveur_port(),
        &f.get_serveur_compte(),
        &f.get_serveur_empreinte(),
    )
}

/// L'avancement d'un rangement au coffre.
fn suivi_coffre(f: &FenetrePlisur) -> impl FnMut(u64, u64) + Send + 'static {
    let faible = f.as_weak();
    move |faits, total| {
        #[allow(clippy::cast_precision_loss)] // une barre d'avancement : la précision d'un f32 suffit
        let p = if total == 0 { 1.0 } else { faits as f32 / total as f32 };
        let _ = faible.upgrade_in_event_loop(move |f| f.set_progression(p));
    }
}

/// Range ce qui a été lâché sur la fenêtre. Plusieurs fichiers lâchés ensemble arrivent un par un : on les attend un
/// instant, et on attend aussi la fin de l'action en cours.
fn ranger_les_deposes(faible: slint::Weak<FenetrePlisur>, dossier: PathBuf, attente: Rc<RefCell<Vec<PathBuf>>>) {
    slint::Timer::single_shot(std::time::Duration::from_millis(150), move || {
        let Some(f) = faible.upgrade() else { return };
        if f.get_en_cours() {
            return ranger_les_deposes(faible, dossier, attente);
        }
        coffre_ecran::ranger(&f, &dossier, attente.take());
    });
}

/// Où commence la fenêtre de choix : le dossier qui contient les reçus et le coffre, c'est-à-dire Documents.
fn depart(dossier: &Path) -> Option<PathBuf> {
    dossier_recus(dossier).parent().filter(|d| d.is_dir()).map(Path::to_path_buf)
}

/// Sous Linux, la fenêtre de choix vient du bureau (portail XDG, sinon `zenity`) ; sans eux, elle ne s'ouvre pas et rien
/// ne le dit : la réponse, vide, revient aussitôt. Personne n'annule si vite.
fn aucune_fenetre(duree: std::time::Duration) -> bool {
    cfg!(all(unix, not(target_os = "macos"))) && duree < std::time::Duration::from_millis(700)
}

/// Dit qu'aucune fenêtre de choix ne s'est ouverte, et comment faire sans elle.
fn dire_sans_fenetre(f: &FenetrePlisur, debut: std::time::Instant) {
    if aucune_fenetre(debut.elapsed()) {
        dire(
            f,
            Err(Erreur::new(
                "Ce bureau n'a pas de fenêtre pour choisir un fichier : glissez-le sur la fenêtre de Plisur, ou installez \
                 « xdg-desktop-portal » (avec celui de votre bureau) ou « zenity »",
            )),
        );
    }
}

/// Ouvre la fenêtre de choix du système pour `usage`, puis remplit le champ ou fait l'action. Annulé : rien ne change.
async fn choisir(faible: slint::Weak<FenetrePlisur>, dossier: PathBuf, usage: String) {
    use slint::winit_030::WinitWindowAccessor as _;
    let Some(f) = faible.upgrade() else { return };
    // Part des Documents (sinon Windows ouvre le dossier du programme), sauf pour une clé USB : là, de l'ordinateur.
    let mut dialogue = rfd::AsyncFileDialog::new().add_filter("Tous les fichiers", &["*"]);
    if let Some(depart) = depart(&dossier).filter(|_| usage != "kit-vers") {
        dialogue = dialogue.set_directory(depart);
    }
    if let Ok(w) = f.window().winit_window().await {
        dialogue = dialogue.set_parent(w.as_ref());
    }
    if usage == "coffre" {
        let debut = std::time::Instant::now();
        let Some(choix) = dialogue.set_title("Ranger au coffre").pick_files().await else {
            return dire_sans_fenetre(&f, debut);
        };
        return coffre_ecran::ranger(&f, &dossier, choix.iter().map(|c| c.path().to_path_buf()).collect());
    }
    if usage == "coffre-dossiers" {
        let debut = std::time::Instant::now();
        let Some(choix) = dialogue.set_title("Importer un dossier au coffre").pick_folders().await else {
            return dire_sans_fenetre(&f, debut);
        };
        return coffre_ecran::ranger(&f, &dossier, choix.iter().map(|c| c.path().to_path_buf()).collect());
    }
    let (titre, un_dossier) = match usage.as_str() {
        "coffre-copie" => ("Où enregistrer la copie ?", true),
        "coffre-dossier" => ("Dossier du coffre", true),
        "reprise-dossier" => ("Dossier de l'ancien coffre", true),
        "kit-vers" => ("Choisissez votre clé USB : la copie du kit y sera enregistrée", true),
        "cles-vers" => ("Où écrire vos clés publiques ?", true),
        "carte" => ("Carte reçue", false),
        "kit-a-verifier" | "reprise-kit" => ("Copie du kit de récupération", false),
        "cle-accuses" => ("Clé des accusés", false),
        "connexion" => ("Fichier de connexion remis par l'administrateur", false),
        _ => ("Fichier à envoyer", false),
    };
    let dialogue = dialogue.set_title(titre);
    let debut = std::time::Instant::now();
    let choix = if un_dossier { dialogue.pick_folder().await } else { dialogue.pick_file().await };
    let Some(choix) = choix.map(|c| c.path().to_path_buf()) else { return dire_sans_fenetre(&f, debut) };
    let texte: slint::SharedString = choix.display().to_string().into();
    match usage.as_str() {
        "coffre-copie" => {
            let cibles = coffre_ecran::choisis(&f);
            en_arriere_plan(&f, dossier, move |d| coffre_ecran::sortir_du_coffre(d, &cibles, &choix));
        }
        "coffre-dossier" => {
            let r = coffre_ecran::choisir_coffre(&dossier, &choix);
            sur_le_poste(&f, &dossier, r);
        }
        "reprise-dossier" => f.set_reprise_dossier(texte),
        "reprise-kit" => f.set_reprise_kit(texte),
        // Choisir la clé USB suffit : la copie y est écrite, relue et vérifiée.
        "kit-vers" => {
            f.set_kit_vers(texte);
            f.invoke_enregistrer_kit();
        }
        "kit-a-verifier" => f.set_kit_a_verifier(texte),
        "cles-vers" => f.set_cles_vers(texte),
        "carte" => f.set_carte_a_ajouter(texte),
        "cle-accuses" => f.set_cle_accuses_a_ajouter(texte),
        "connexion" => lire_connexion(&f, &choix),
        _ => f.set_fichier(texte),
    }
}

/// Branche Mon coffre et les boutons « Choisir… ».
fn brancher_le_coffre(f: &FenetrePlisur, dossier: &Path) {
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_choisir(move |usage| {
        // Une erreur ici ne peut venir que d'une fenêtre qui se ferme.
        let _ = slint::spawn_local(choisir(faible.clone(), d.clone(), usage.to_string()));
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    let attente = Rc::new(RefCell::new(Vec::new()));
    f.on_deposer_au_coffre(move |chemin| {
        let premier = attente.borrow().is_empty();
        attente.borrow_mut().push(PathBuf::from(chemin.as_str()));
        if premier {
            ranger_les_deposes(faible.clone(), d.clone(), attente.clone());
        }
    });
    coffre_ecran::brancher(f, dossier);
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_effacer_copies(move || {
        let Some(f) = faible.upgrade() else { return };
        let ici = d.clone();
        let enfin = move |_: &FenetrePlisur| coffre_ecran::oublier_les_copies(&ici);
        en_arriere_plan_puis(&f, d.clone(), coffre_ecran::effacer_copies, |_| {}, enfin);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_reprendre_coffre(move || {
        let Some(f) = faible.upgrade() else { return };
        let ancien = PathBuf::from(f.get_reprise_dossier().trim());
        let kit = PathBuf::from(f.get_reprise_kit().trim());
        let mut suivi = suivi_coffre(&f);
        en_arriere_plan_puis(
            &f,
            d.clone(),
            move |d| coffre_ecran::reprendre_coffre(d, &ancien, &kit, &mut suivi),
            |f| f.set_reprise_ouverte(false),
            |_| {},
        );
    });
}

/// Branche les actions de la fenêtre sur la bibliothèque, pour le dossier du client `dossier`.
pub fn brancher(f: &FenetrePlisur, dossier: &Path) {
    brancher_le_coffre(f, dossier);
    let faible = f.as_weak();
    f.on_viser_onglet_du_bout(move |dernier| {
        if let Some(f) = faible.upgrade() {
            viser_onglet_du_bout(&f, dernier);
        }
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_creer_identite(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = Identite::creer(&d, f.get_nom_nouvelle_identite().trim()).map(|_| {
            "Identité créée. Enregistrez maintenant une copie de votre kit de récupération sur une clé USB : c'est le \
             seul moyen de rouvrir vos fichiers si ce poste est perdu."
                .to_owned()
        });
        let creee = r.is_ok();
        sur_le_poste(&f, &d, r);
        if creee {
            f.invoke_etape_suivante();
            f.set_message_lieu(f.get_lieu());
        }
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_enregistrer_cles(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = enregistrer_cles(&d, Path::new(f.get_cles_vers().trim()));
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_ajouter_cle_accuses(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = ajouter_cle_accuses(&d, Path::new(f.get_cle_accuses_a_ajouter().trim()));
        if r.is_ok() {
            f.set_cle_accuses_a_ajouter("".into());
        }
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_choisir_serveur(move || {
        let Some(f) = faible.upgrade() else { return };
        let mut r = serveur_saisi(&f).and_then(|s| choisir_serveur(&d, &s));
        // La clé des accusés venue avec le fichier de connexion s'enregistre avec le serveur, jamais avant.
        let cle = f.get_connexion_cle_accuses();
        if !cle.is_empty() {
            r = r.and_then(|m| {
                plisur_client::accuses::ajouter_cle(&d, &cle)?;
                Ok(format!("{m} La clé des accusés est ajoutée aussi."))
            });
        }
        if r.is_ok() {
            f.set_connexion_cle_accuses("".into());
            f.set_connexion_lue(false);
        }
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_essayer_serveur(move || {
        let Some(f) = faible.upgrade() else { return };
        match serveur_saisi(&f) {
            Ok(s) => en_arriere_plan(&f, d.clone(), move |d| essayer_serveur(d, &s)),
            Err(e) => dire(&f, Err(e)),
        }
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_envoyer(move || {
        let Some(f) = faible.upgrade() else { return };
        let Ok(v) = vue(&d) else { return };
        let Some(contact) = usize::try_from(f.get_contact_choisi()).ok().and_then(|i| v.verifies.get(i)).cloned()
        else {
            return;
        };
        let compte = f.get_compte_destinataire().trim().to_owned();
        let fichier = PathBuf::from(f.get_fichier().trim());
        let mut suivi = suivi_fenetre(&f);
        en_arriere_plan(&f, d.clone(), move |d| {
            envoyer_suivi(d, &contact, &compte, &fichier, maintenant(), &mut suivi)
        });
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_reprendre(move |id, compte| {
        let Some(f) = faible.upgrade() else { return };
        let compte = compte.trim().to_owned();
        let mut suivi = suivi_fenetre(&f);
        en_arriere_plan(&f, d.clone(), move |d| reprendre_suivi(d, &id, &compte, &mut suivi));
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_abandonner(move |id| {
        let Some(f) = faible.upgrade() else { return };
        let r = abandonner(&d, &id);
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_relever_recus(move || {
        let Some(f) = faible.upgrade() else { return };
        let vers = dossier_recus(&d);
        en_arriere_plan(&f, d.clone(), move |d| relever_recus(d, &vers));
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_relever_avec_kit(move || {
        let Some(f) = faible.upgrade() else { return };
        let (vers, kit) = (dossier_recus(&d), PathBuf::from(f.get_kit_de_reception().trim()));
        en_arriere_plan_puis(
            &f,
            d.clone(),
            move |d| relever_recus_avec_kit(d, &vers, Some(&kit)),
            |f| f.set_reception_kit_ouverte(false),
            |_| {},
        );
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_ecarter_refus(move |fichier| {
        let Some(f) = faible.upgrade() else { return };
        // Désigné par son premier fichier, pas par sa place : une relève entre-temps ne fait pas écarter un autre
        // refus.
        let r = ecarter_refus(&d, &fichier);
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_relever_accuses(move || {
        let Some(f) = faible.upgrade() else { return };
        en_arriere_plan(&f, d.clone(), relever_accuses);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_contact_selectionne(move |i| {
        let Some(f) = faible.upgrade() else { return };
        f.set_numero_saisi("".into());
        let contact = vue(&d).ok().and_then(|v| usize::try_from(i).ok().and_then(|i| v.contacts.get(i).cloned()));
        match contact.map_or_else(|| Ok(String::new()), |c| numero(&d, &c.nom)) {
            Ok(n) => f.set_numero_contact(n.into()),
            Err(e) => dire(&f, Err(e)),
        }
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_verifier_contact(move || {
        let Some(f) = faible.upgrade() else { return };
        let Some(c) = vue(&d)
            .ok()
            .and_then(|v| usize::try_from(f.get_contact_detail()).ok().and_then(|i| v.contacts.get(i).cloned()))
        else {
            return;
        };
        let r = verifier_contact(&d, &c.nom, f.get_numero_saisi().trim(), maintenant());
        let reussi = r.is_ok();
        if reussi {
            f.set_numero_saisi("".into());
        }
        sur_le_poste(&f, &d, r);
        // Le champ et le bouton disparaissent : le focus revient au contact, pas à la fenêtre.
        f.set_focus_contact_voulu(reussi);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_ajouter_carte(move || {
        let Some(f) = faible.upgrade() else { return };
        let avant: BTreeSet<String> =
            vue(&d).map(|v| v.contacts.into_iter().map(|c| c.nom).collect()).unwrap_or_default();
        let r = ajouter_carte(&d, Path::new(f.get_carte_a_ajouter().trim()));
        let reussi = r.is_ok();
        if reussi {
            f.set_carte_a_ajouter("".into());
        }
        sur_le_poste(&f, &d, r);
        if reussi {
            // Le nouveau contact est choisi et prend le focus : le lecteur d'écran dit qui vient d'arriver.
            if let Some(i) = vue(&d).ok().and_then(|v| v.contacts.iter().position(|c| !avant.contains(&c.nom))) {
                let i = i32::try_from(i).unwrap_or(i32::MAX);
                f.set_contact_detail(i);
                f.invoke_contact_selectionne(i);
            }
            f.set_focus_contact_voulu(true);
        }
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_enregistrer_ma_carte(move || {
        let Some(f) = faible.upgrade() else { return };
        let vers = dossier_recus(&d).parent().map_or_else(|| d.clone(), Path::to_path_buf);
        let r = enregistrer_ma_carte(&d, &vers).map(|c| {
            format!(
                "Votre carte est dans {} : donnez-la à vos correspondants (courriel, clé USB), puis comparez le numéro \
                 de sécurité avec eux de vive voix.",
                c.display()
            )
        });
        sur_le_poste(&f, &d, r);
    });
    for dans_le_dossier in [false, true] {
        let d = dossier.to_path_buf();
        let faible = f.as_weak();
        let action = move || {
            let Some(f) = faible.upgrade() else { return };
            let Some(r) = vue(&d).ok().and_then(|v| recu_a_la_ligne(&v, f.get_recu_choisi()).cloned()) else { return };
            let nom = r.chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let fait = ouvrir_avec_le_systeme(&r.chemin, dans_le_dossier)
                .and_then(|()| plisur_client::historique::marquer_ouvert(&d, &r.envoi))
                .map(|()| {
                    if dans_le_dossier {
                        format!("« {nom} » montré dans son dossier.")
                    } else {
                        format!("« {nom} » ouvert avec son programme habituel.")
                    }
                });
            sur_le_poste(&f, &d, fait);
        };
        if dans_le_dossier {
            f.on_afficher_recu(action);
        } else {
            f.on_ouvrir_recu(action);
        }
    }
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_enregistrer_recu(move || {
        let Some(f) = faible.upgrade() else { return };
        let Some(r) = vue(&d).ok().and_then(|v| recu_a_la_ligne(&v, f.get_recu_choisi()).cloned()) else { return };
        let vers = PathBuf::from(f.get_destination().trim());
        // Plusieurs Gio vers une clé USB prennent des minutes : jamais dans la fenêtre.
        en_arriere_plan_puis(
            &f,
            d.clone(),
            move |d| enregistrer_recu(d, &r, &vers),
            |f| f.set_enregistrement_ouvert(false),
            |_| {},
        );
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_exporter_accuses(move || {
        let Some(f) = faible.upgrade() else { return };
        let vers = PathBuf::from(f.get_export_vers().trim());
        en_arriere_plan_puis(
            &f,
            d.clone(),
            move |d| exporter_accuses(d, &vers),
            |f| f.set_export_ouvert(false),
            |_| {},
        );
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_ranger_accuses(move || {
        let Some(f) = faible.upgrade() else { return };
        let jours = f.get_jours_rangement();
        en_arriere_plan_puis(
            &f,
            d.clone(),
            move |d| ranger_accuses(d, &jours),
            |f| f.set_rangement_ouvert(false),
            |_| {},
        );
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_verifier_kit(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = verifier_kit(&d, Path::new(f.get_kit_a_verifier().trim()));
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_enregistrer_kit(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = enregistrer_kit(&d, Path::new(f.get_kit_vers().trim())).map(|(c, message)| {
            f.set_kit_a_verifier(c.display().to_string().into());
            message
        });
        sur_le_poste(&f, &d, r);
    });
    let d = dossier.to_path_buf();
    let faible = f.as_weak();
    f.on_effacer_kit(move || {
        let Some(f) = faible.upgrade() else { return };
        let r = plisur_client::kit::effacer(&d)
            .map(|()| "Kit effacé de ce poste. Gardez votre copie vérifiée : il ne se refait pas.".to_owned());
        sur_le_poste(&f, &d, r);
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn un_autre_dossier_garde_ses_recus_chez_lui() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(dossier_recus(d.path()), d.path().join("fichiers_recus"));
        if let (Some(compte), Some(_)) =
            (plisur_client::dossier::du_compte(), std::env::home_dir().filter(|m| m.is_absolute()))
        {
            assert_ne!(dossier_recus(&compte), compte.join("fichiers_recus"), "le dossier du compte garde Documents");
        }
    }

    #[test]
    fn dates_a_l_heure_du_poste_et_tailles_en_clair() {
        assert_eq!(date_decalee(0, 0), "01/01/1970 0 h 00");
        assert_eq!(date_decalee(951_782_400, 0), "29/02/2000 0 h 00");
        assert_eq!(date_decalee(1_798_000_000, 0), "23/12/2026 4 h 26");
        // Paris en hiver (+1 h), en été (+2 h), New York en hiver (−5 h) ; jamais avant 1970 ni au-delà de u64.
        assert_eq!(date_decalee(1_798_000_000, 3600), "23/12/2026 5 h 26");
        assert_eq!(date_decalee(1_782_864_000, 7200), "01/07/2026 2 h 00");
        assert_eq!(date_decalee(1_798_000_000, -5 * 3600), "22/12/2026 23 h 26");
        assert_eq!(date_decalee(0, -3600), "01/01/1970 0 h 00");
        assert!(date_decalee(u64::MAX, 3600).contains(" h "), "sans débordement");
        let decalage = chrono::Local.timestamp_opt(1_798_000_000, 0).single().unwrap().offset().local_minus_utc();
        assert_eq!(date(1_798_000_000), date_decalee(1_798_000_000, decalage), "l'heure de ce poste");
        assert_eq!(taille(0), "0 octets");
        assert_eq!(taille(1023), "1023 octets");
        assert_eq!(taille(1024), "1,0 Ko");
        assert_eq!(taille(1_258_291), "1,2 Mo");
        assert!(taille(u64::MAX).ends_with(" To"));
    }

    #[test]
    fn explication_pour_chaque_recu_marque() {
        let r = Recu {
            le: 0,
            chemin: PathBuf::from("bilan.pdf"),
            de: "Cabinet".into(),
            taille: 1,
            envoi: "e".into(),
            mode_a: true,
            classique: true,
            envoye_le: None,
        };
        let l = ligne_recu(&r, &BTreeSet::new());
        assert!(l.classique && l.sans_signature && l.nouveau && l.ouvrable);
        assert!(l.avertissement.starts_with("Arrivé par une connexion SANS protection post-quantique"));
        assert!(l.avertissement.ends_with("client à jour."));
        let l = ligne_recu(&Recu { classique: false, ..r.clone() }, &BTreeSet::from(["e".to_owned()]));
        assert!(!l.classique && l.avertissement.is_empty() && !l.nouveau);
        assert!(l.envoye.is_empty() && l.ancien.is_empty(), "un reçu d'avant ne dit pas quand il a été envoyé");
        let vieux = Recu { envoye_le: Some(1_760_000_000), le: 1_770_000_000, ..r.clone() };
        let l = ligne_recu(&vieux, &BTreeSet::new());
        assert!(!l.envoye.is_empty() && l.ancien.starts_with("Envoyé 115 jours avant"), "{}", l.ancien);
        let l = ligne_recu(&Recu { chemin: PathBuf::from("facture.PDF.Exe"), ..r }, &BTreeSet::new());
        assert!(!l.ouvrable, "un programme ne s'ouvre pas d'un clic");
        let a = ligne_accuse(&AccuseVu { classique: true, ..AccuseVu::default() });
        assert!(a.avertissement.starts_with("Une partie a voyagé par la dérogation D9"));
    }
}
