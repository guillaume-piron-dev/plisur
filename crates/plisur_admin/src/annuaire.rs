//! Import des comptes depuis un fichier exporté de l'annuaire (doc 16 § 2) : Active Directory, LDAP ou un
//! tableur. Aucune liaison avec l'annuaire (elle ouvrirait le serveur à l'annuaire) : un fichier, lu une fois.
//!
//! Format : CSV, séparateur `;` ou `,` (celui de la ligne d'en-tête), champs entre guillemets à la façon d'Excel et
//! d'`Export-Csv`. Colonnes, dans n'importe quel ordre : `nom` (obligatoire), `cle_ssh`, `certificat`, `reception`,
//! `destinataires`, `plisur`, `taille_max`. Toute autre colonne est refusée : une faute de frappe ne doit pas faire
//! perdre une information en silence.
//! - `cle_ssh` : une ligne `ssh-ed25519 …`, ou vide avec `certificat` à `oui` (certificats seulement, EXG-24) ;
//! - `reception`, `plisur`, `certificat` : `oui` ou `non` (aussi `vrai`, `faux`, `true`, `false`, `1`, `0` ; vide :
//!   non) ;
//! - `destinataires` : les clés `age1pq1…` d'un compte qui reçoit, séparées par des espaces ;
//! - `taille_max` : taille maximale d'un dépôt, en octets (vide : 10 Gio).
//!
//! Tout le fichier est contrôlé avant le premier compte créé, comme `compte creer` le ferait : un seul refus et rien
//! n'est créé. Un compte Plisur qui existe déjà est laissé tel quel (l'import ne modifie rien) : on peut relancer
//! l'import après avoir ajouté des lignes. Lignes vides et lignes commençant par `#` ignorées.

use std::collections::BTreeSet;

use crate::Erreur;
use crate::compte::{self, NouveauCompte, Racines, TAILLE_MAX_PAR_DEFAUT};
use crate::systeme::Systeme;

/// Colonnes reconnues.
pub const COLONNES: [&str; 7] = ["nom", "cle_ssh", "certificat", "reception", "destinataires", "plisur", "taille_max"];
/// Comptes au plus dans un fichier : garde-fou contre un mauvais fichier (un export complet de l'entreprise).
pub const COMPTES_MAX: usize = 2000;

/// Une ligne du fichier : son numéro dans le fichier et le compte qu'elle décrit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    /// Numéro de la ligne dans le fichier (1 pour la première).
    pub numero: usize,
    /// Le compte décrit.
    pub compte: NouveauCompte,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Etat {
    Debut,
    Nu,
    Cite,
    ApresCite,
}

/// Découpe une ligne CSV : champs nus, ou entre guillemets (guillemet doublé à l'intérieur). Champs sans les blancs
/// autour.
fn champs(ligne: &str, sep: char) -> Result<Vec<String>, String> {
    let mut sortie = Vec::new();
    let mut courant = String::new();
    let mut etat = Etat::Debut;
    let mut car = ligne.chars().peekable();
    while let Some(c) = car.next() {
        etat = match (etat, c) {
            (Etat::Cite, '"') if car.peek() == Some(&'"') => {
                car.next();
                courant.push('"');
                Etat::Cite
            }
            (Etat::Cite, '"') => Etat::ApresCite,
            (Etat::Cite, _) => {
                courant.push(c);
                Etat::Cite
            }
            (_, s) if s == sep => {
                sortie.push(std::mem::take(&mut courant).trim().to_owned());
                Etat::Debut
            }
            (Etat::Debut, '"') if courant.trim().is_empty() => {
                courant.clear();
                Etat::Cite
            }
            (Etat::ApresCite, b) if b.is_whitespace() => Etat::ApresCite,
            (Etat::ApresCite, _) => return Err("texte après un guillemet fermant".into()),
            (_, '"') => return Err("guillemet au milieu d'un champ".into()),
            (_, _) => {
                courant.push(c);
                if c.is_whitespace() && etat == Etat::Debut { Etat::Debut } else { Etat::Nu }
            }
        };
    }
    if etat == Etat::Cite {
        return Err("guillemet jamais refermé (un champ sur plusieurs lignes n'est pas accepté)".into());
    }
    sortie.push(courant.trim().to_owned());
    Ok(sortie)
}

fn oui_non(valeur: &str, colonne: &str) -> Result<bool, String> {
    match valeur.to_lowercase().as_str() {
        "oui" | "vrai" | "true" | "1" => Ok(true),
        "non" | "faux" | "false" | "0" | "" => Ok(false),
        _ => Err(format!("{colonne} : « {valeur} », oui ou non attendu")),
    }
}

/// Lit le fichier : en-tête, puis une ligne par compte. Rien n'est contrôlé côté système ici ([`importer`] le fait) ;
/// les erreurs de forme sont toutes rendues, une par ligne fautive.
pub fn lire(texte: &str) -> Result<Vec<Ligne>, Vec<String>> {
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(texte);
    let mut utiles = texte
        .lines()
        .enumerate()
        .map(|(i, l)| (i.saturating_add(1), l.trim_end_matches('\r')))
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let Some((_, entete)) = utiles.next() else {
        return Err(vec!["fichier vide : une ligne d'en-tête (nom;cle_ssh;…) attendue".into()]);
    };
    let sep = if entete.contains(';') { ';' } else { ',' };
    let noms: Vec<String> = match champs(entete, sep) {
        Ok(n) => n.into_iter().map(|c| c.to_lowercase()).collect(),
        Err(e) => return Err(vec![format!("en-tête : {e}")]),
    };
    let mut erreurs = Vec::new();
    let mut vus = BTreeSet::new();
    for n in &noms {
        if !COLONNES.contains(&n.as_str()) {
            erreurs.push(format!("en-tête : colonne « {n} » inconnue (reconnues : {})", COLONNES.join(", ")));
        } else if !vus.insert(n.clone()) {
            erreurs.push(format!("en-tête : colonne « {n} » en double"));
        }
    }
    if !noms.iter().any(|n| n == "nom") {
        erreurs.push("en-tête : colonne « nom » absente".into());
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    let mut lignes = Vec::new();
    for (numero, brute) in utiles {
        if lignes.len().saturating_add(erreurs.len()) >= COMPTES_MAX {
            erreurs.push(format!("plus de {COMPTES_MAX} comptes : coupez le fichier en plusieurs imports"));
            break;
        }
        match compte_de_la_ligne(brute, sep, &noms) {
            Ok(compte) => lignes.push(Ligne { numero, compte }),
            Err(e) => erreurs.push(format!("ligne {numero} : {e}")),
        }
    }
    let mut noms_vus = BTreeSet::new();
    for l in &lignes {
        if !noms_vus.insert(l.compte.nom.clone()) {
            erreurs.push(format!("ligne {} : compte « {} » déjà décrit plus haut", l.numero, l.compte.nom));
        }
    }
    if erreurs.is_empty() { Ok(lignes) } else { Err(erreurs) }
}

fn compte_de_la_ligne(brute: &str, sep: char, noms: &[String]) -> Result<NouveauCompte, String> {
    let valeurs = champs(brute, sep)?;
    if valeurs.len() != noms.len() {
        return Err(format!("{} champ(s), {} attendu(s) d'après l'en-tête", valeurs.len(), noms.len()));
    }
    let champ = |nom: &str| noms.iter().position(|n| n == nom).and_then(|i| valeurs.get(i)).map_or("", String::as_str);
    let nom = champ("nom");
    if nom.is_empty() {
        return Err("nom vide".into());
    }
    let certificat = oui_non(champ("certificat"), "certificat")?;
    let cle_ssh = match (champ("cle_ssh"), certificat) {
        ("", true) => None,
        ("", false) => return Err("cle_ssh vide (ou certificat à oui : certificats seulement)".into()),
        (_, true) => return Err("cle_ssh et certificat à oui : l'un ou l'autre".into()),
        (cle, false) => Some(cle.to_owned()),
    };
    let taille_max_depot = match champ("taille_max") {
        "" => TAILLE_MAX_PAR_DEFAUT,
        t => t.parse().map_err(|_| format!("taille_max : « {t} », un nombre d'octets attendu"))?,
    };
    Ok(NouveauCompte {
        nom: nom.to_owned(),
        cle_ssh,
        reception: oui_non(champ("reception"), "reception")?,
        mode_plisur: oui_non(champ("plisur"), "plisur")?,
        taille_max_depot,
        quota: None,
        destinataires: champ("destinataires").split_whitespace().collect::<Vec<_>>().join("\n"),
    })
}

/// Un compte Plisur existe déjà : son utilisateur et son profil sont là.
fn existe_deja(c: &NouveauCompte, r: &Racines, sys: &dyn Systeme) -> Result<bool, Erreur> {
    Ok(sys.uid(&c.nom)?.is_some() && r.fichier("comptes", &c.nom, ".txt").is_file())
}

/// Importe le fichier : contrôle tout, puis crée les comptes qui n'existent pas encore (rien avec `essai`). Renvoie le
/// compte rendu, une ligne par compte ; au moindre refus, aucun compte n'est créé et l'erreur liste tous les refus.
pub fn importer(texte: &str, r: &Racines, sys: &mut dyn Systeme, essai: bool) -> Result<Vec<String>, Erreur> {
    let lignes = lire(texte).map_err(|e| Erreur::new(format!("{}\nrien n'a été créé", e.join("\n"))))?;
    let mut a_creer = Vec::new();
    let mut compte_rendu = Vec::new();
    let mut refus = Vec::new();
    for l in &lignes {
        let c = &l.compte;
        if crate::valider_nom(&c.nom).is_ok() && existe_deja(c, r, &*sys)? {
            compte_rendu.push(format!("DÉJÀ     {} (ligne {}) : compte existant, laissé tel quel", c.nom, l.numero));
        } else if let Err(e) = compte::controler(c, r, &*sys) {
            refus.push(format!("ligne {} ({}) : {e}", l.numero, c.nom));
        } else {
            a_creer.push(l);
        }
    }
    if !refus.is_empty() {
        return Err(Erreur::new(format!("{}\nrien n'a été créé", refus.join("\n"))));
    }
    for l in a_creer {
        let c = &l.compte;
        let genre = match (c.reception, c.cle_ssh.is_none()) {
            (true, true) => "reçoit, certificats seulement",
            (true, false) => "reçoit",
            (false, true) => "dépose, certificats seulement",
            (false, false) => "dépose",
        };
        if essai {
            compte_rendu.push(format!("ESSAI    {} (ligne {}) serait créé ({genre})", c.nom, l.numero));
            continue;
        }
        compte::creer(c, r, sys).map_err(|e| {
            Erreur::new(format!(
                "ligne {} ({}) : {e}\narrêt : comptes créés avant cette ligne gardés ; corrigez puis relancez l'import \
                 (les comptes déjà créés seront laissés tels quels)",
                l.numero, c.nom
            ))
        })?;
        compte_rendu.push(format!("OK       {} (ligne {}) créé ({genre})", c.nom, l.numero));
    }
    Ok(compte_rendu)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;

    use super::*;
    use crate::{FACTEUR, GROUPE_COMPTES};

    #[derive(Default)]
    struct Faux {
        utilisateurs: BTreeMap<String, u32>,
    }

    impl Systeme for Faux {
        fn uid(&self, nom: &str) -> Result<Option<u32>, Erreur> {
            Ok(self.utilisateurs.get(nom).copied().or((nom == "root").then_some(0)))
        }
        fn gid(&self, groupe: &str) -> Result<Option<u32>, Erreur> {
            Ok(match groupe {
                GROUPE_COMPTES => Some(999),
                FACTEUR => Some(998),
                _ => None,
            })
        }
        fn creer_utilisateur(&mut self, nom: &str, _shell: &str, _groupe: &str) -> Result<(), Erreur> {
            let uid = 1001 + u32::try_from(self.utilisateurs.len()).unwrap();
            self.utilisateurs.insert(nom.to_owned(), uid);
            Ok(())
        }
        fn donner(&self, _chemin: &Path, _uid: u32, _gid: u32) -> Result<(), Erreur> {
            Ok(())
        }
    }

    fn cle(octet: u8) -> String {
        let mut blob = Vec::new();
        blob.extend_from_slice(&11u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32u32.to_be_bytes());
        blob.extend_from_slice(&[octet; 32]);
        format!("ssh-ed25519 {} poste@dupont", STANDARD.encode(blob))
    }

    fn racines(d: &Path) -> Racines {
        Racines { config: d.join("etc/plisur"), comptes: d.join("srv/plisur/comptes") }
    }

    #[test]
    fn decoupage() {
        assert_eq!(champs("a;b;;c", ';').unwrap(), ["a", "b", "", "c"]);
        assert_eq!(champs("\"a;b\";\"dit \"\"oui\"\"\" ; c ", ';').unwrap(), ["a;b", "dit \"oui\"", "c"]);
        assert_eq!(champs(" \"x\" ,y", ',').unwrap(), ["x", "y"]);
        assert!(champs("\"a", ';').is_err(), "guillemet jamais refermé");
        assert!(champs("a\"b;c", ';').is_err(), "guillemet au milieu");
        assert!(champs("\"a\"b;c", ';').is_err(), "texte après le guillemet fermant");
    }

    #[test]
    fn lecture() {
        let age = age::pq::Identity::generate().to_public().to_string();
        let texte = format!(
            "\u{feff}#TYPE export\r\nNom;Cle_SSH;Reception;Destinataires;Certificat\r\n\r\n\
             dupont;\"{}\";non;;\r\ncabinet;;oui;{age} {age};oui\r\n",
            cle(1).replace("poste@dupont", "poste;de,dupont")
        );
        let l = lire(&texte).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].numero, l[0].compte.nom.as_str(), l[0].compte.cle_ssh.is_some()), (4, "dupont", true));
        assert_eq!(l[0].compte.taille_max_depot, TAILLE_MAX_PAR_DEFAUT);
        assert!(
            l[0].compte.cle_ssh.as_deref().unwrap().ends_with(" poste;de,dupont"),
            "séparateurs entre guillemets gardés"
        );
        assert!(l[1].compte.reception && l[1].compte.cle_ssh.is_none());
        assert_eq!(l[1].compte.destinataires.lines().count(), 2);

        let refus = lire("nom;cle_shh\ndupont;x\n").unwrap_err();
        assert!(refus[0].contains("« cle_shh » inconnue"), "{refus:?}");
        assert!(lire("cle_ssh\nx\n").unwrap_err()[0].contains("« nom » absente"));
        assert!(lire("").is_err());
        let refus = lire(&format!(
            "nom,cle_ssh,certificat,taille_max\na,,non,\nb,{k},oui,\nc,{k},,dix\nd,{k}\ne,{k},,\ne,{k},,\n",
            k = cle(2)
        ))
        .unwrap_err();
        assert_eq!(refus.len(), 5, "{refus:?}");
        assert!(refus[0].starts_with("ligne 2 : cle_ssh vide"));
        assert!(refus[1].starts_with("ligne 3 : cle_ssh et certificat"));
        assert!(refus[2].starts_with("ligne 4 : taille_max"));
        assert!(refus[3].starts_with("ligne 5 : 2 champ(s), 4 attendu(s)"));
        assert!(refus[4].starts_with("ligne 7 : compte « e » déjà décrit plus haut"), "{refus:?}");
    }

    #[test]
    fn tout_ou_rien_puis_reprise() {
        let d = tempfile::tempdir().unwrap();
        let r = racines(d.path());
        let mut sys = Faux::default();
        // Une ligne refusée (clé RSA), une autre pour root : rien n'est créé.
        let mauvais = format!(
            "nom;cle_ssh\ndupont;{}\nmartin;ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ== x\nroot;{}\n",
            cle(1),
            cle(2)
        );
        let e = importer(&mauvais, &r, &mut sys, false).unwrap_err().to_string();
        assert!(
            e.contains("ligne 3 (martin)") && e.contains("ligne 4 (root)") && e.ends_with("rien n'a été créé"),
            "{e}"
        );
        assert!(sys.utilisateurs.is_empty() && !r.config.exists());

        // Certificats seulement sans autorité : refusé aussi.
        let cert = "nom;certificat\nlegrand;oui\n";
        assert!(importer(cert, &r, &mut sys, false).unwrap_err().to_string().contains("aucune autorité"));

        // Essai : rien n'est écrit.
        let bon = format!("nom;cle_ssh\ndupont;{}\nmartin;{}\n", cle(1), cle(3));
        let essai = importer(&bon, &r, &mut sys, true).unwrap();
        assert!(essai.iter().all(|l| l.starts_with("ESSAI")), "{essai:?}");
        assert!(sys.utilisateurs.is_empty());

        let fait = importer(&bon, &r, &mut sys, false).unwrap();
        assert_eq!(fait.len(), 2);
        assert!(fait.iter().all(|l| l.starts_with("OK")), "{fait:?}");
        assert_eq!(compte::lister(&r).unwrap().len(), 2);

        // Relancé avec une ligne de plus : les existants laissés tels quels, le nouveau créé.
        let plus = format!("{bon}durand;{}\n", cle(4));
        let fait = importer(&plus, &r, &mut sys, false).unwrap();
        assert_eq!(fait.iter().filter(|l| l.starts_with("DÉJÀ")).count(), 2, "{fait:?}");
        assert!(fait.last().unwrap().starts_with("OK       durand"));
        assert_eq!(compte::lister(&r).unwrap().len(), 3);
    }
}
