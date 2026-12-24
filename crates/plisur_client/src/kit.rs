//! Kit de récupération (doc 05 § 5) : une seconde identité age post-quantique, née avec l'identité, dont **seule la
//! partie publique reste sur le poste** (dans l'identité et sur la carte). Tout ce qu'on reçoit est chiffré aussi pour
//! elle. Le kit, imprimé et rangé à part, permet de rouvrir ces fichiers après la perte du poste, avec une identité
//! neuve sur le poste neuf.
//!
//! ```text
//! plisur-kit v1
//! nom: <nom affiché>
//! carte: <64 hex : empreinte de la carte à laquelle il appartient>
//! age: AGE-SECRET-KEY-PQ-1…
//! ```
//!
//! Le fichier `kit_de_recuperation.txt` est écrit une fois, à la création de l'identité, jamais écrasé, et protégé
//! comme elle (DPAPI sous Windows, 0600 ailleurs) : un disque volé ou une sauvegarde du profil ne le donne pas. Pour
//! l'imprimer ou le ranger ailleurs, [`enregistrer_copie`] l'écrit en clair là où l'utilisateur le demande, et nulle
//! part ailleurs ; [`effacer`] le retire du poste, une fois une copie vérifiée. `plisur kit verifier` dit si un kit
//! correspond bien à l'identité ; quand c'est une copie (pas le fichier d'origine), le client s'en souvient
//! (`kit_verifie.txt`, rien de secret) : tant qu'aucune copie n'a été vérifiée, `plisur diagnostic` et l'écran le
//! disent.

use std::path::{Path, PathBuf};

use age::secrecy::ExposeSecret as _;
use zeroize::Zeroizing;

use crate::texte::{champs, nom_valide, nombre};
use crate::{Erreur, dossier};

/// Première ligne d'un kit.
pub const ENTETE: &str = "plisur-kit v1";
/// Nom du fichier du kit, écrit à la création de l'identité.
pub const FICHIER: &str = "kit_de_recuperation.txt";
/// Trace de la dernière copie du kit vérifiée, dans le dossier du client.
pub const FICHIER_VERIFIE: &str = "kit_verifie.txt";
const ENTETE_VERIFIE: &str = "plisur-kit-verifie v1";

/// Vérifie que le kit lu dans `fichier` est celui de l'identité du poste. Rend le kit, et vrai si c'est une copie : le
/// fichier d'origine, encore dans le dossier du client, ne prouve pas qu'une copie existe ailleurs. Une copie vérifiée
/// est notée, à l'heure `maintenant`.
pub fn verifier_copie(dossier_client: &Path, fichier: &Path, maintenant: u64) -> Result<(Kit, bool), Erreur> {
    let kit = Kit::lire(fichier)?;
    crate::identite::Identite::lire(dossier_client)?.verifier_kit(&kit)?;
    let origine = std::fs::canonicalize(dossier_client.join(FICHIER)).ok();
    let copie = origine.is_none() || std::fs::canonicalize(fichier).ok() != origine;
    if copie {
        let texte = format!("{ENTETE_VERIFIE}\ncarte: {}\nle: {maintenant}\n", kit.carte());
        dossier::ecrire_prive(&dossier_client.join(FICHIER_VERIFIE), texte.as_bytes(), false)?;
    }
    Ok((kit, copie))
}

/// Écrit une copie lisible du kit du poste, à imprimer ou à ranger à part : dans `vers`, un dossier (sous un nom libre)
/// ou un fichier qui n'existe pas encore. Jamais dans le dossier du client. Rend le chemin écrit.
pub fn enregistrer_copie(dossier_client: &Path, vers: &Path) -> Result<PathBuf, Erreur> {
    let origine = dossier_client.join(FICHIER);
    if std::fs::symlink_metadata(&origine).is_err() {
        return Err(Erreur::new(
            "le kit n'est plus sur ce poste : il ne se refait pas. Servez-vous de la copie que vous avez rangée",
        ));
    }
    let kit = Kit::lire(&origine)?;
    let (parent, cible) = if vers.is_dir() {
        (vers.to_path_buf(), crate::ouverture::nom_libre(vers, FICHIER)?)
    } else {
        (
            vers.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf(),
            vers.to_path_buf(),
        )
    };
    let ici = |p: &Path| std::fs::canonicalize(p).map_err(|e| Erreur::new(format!("{} : {e}", p.display())));
    if ici(&parent)?.starts_with(ici(dossier_client)?) {
        return Err(Erreur::new("choisissez un autre endroit que le dossier de Plisur : une clé USB, par exemple"));
    }
    dossier::ecrire_prive(&cible, kit.texte().as_bytes(), true)?;
    Ok(cible)
}

/// Efface le kit du poste. Refusé tant qu'aucune copie n'a été vérifiée ici : le kit ne se refait pas.
pub fn effacer(dossier_client: &Path) -> Result<(), Erreur> {
    let carte = crate::envoi::hex(&crate::identite::Identite::lire(dossier_client)?.carte()?.empreinte());
    if copie_verifiee_le(dossier_client, &carte).is_none() {
        return Err(Erreur::new(
            "aucune copie du kit n'a encore été vérifiée : enregistrez-en une ailleurs, vérifiez-la, puis effacez celui-ci",
        ));
    }
    let f = dossier_client.join(FICHIER);
    std::fs::remove_file(&f).map_err(|e| Erreur::new(format!("{} : {e}", f.display())))
}

/// Protège par Windows un kit encore en clair, écrit par une version d'avant. Un échec ne bloque rien : il reste
/// lisible comme avant, et l'écran dit toujours qu'il est sur le poste.
pub(crate) fn proteger_ancien(dossier_client: &Path) {
    let f = dossier_client.join(FICHIER);
    if plisur_dpapi::DISPONIBLE && std::fs::symlink_metadata(&f).is_ok() && !dossier::protege_par_windows(&f) {
        let _ = dossier::lire_secret(&f);
    }
}

/// Quand une copie du kit de la carte d'empreinte `carte` (hexadécimal) a été vérifiée sur ce poste, s'il y en a une.
pub fn copie_verifiee_le(dossier_client: &Path, carte: &str) -> Option<u64> {
    let texte = dossier::lire(&dossier_client.join(FICHIER_VERIFIE)).ok()?;
    let (v, _) = champs(&texte, "kit vérifié", ENTETE_VERIFIE, &["carte", "le"], &[]).ok()?;
    let [c, le] = v.as_slice() else { return None };
    (*c == carte).then(|| nombre(le)).flatten()
}

/// Un kit de récupération.
pub struct Kit {
    nom: String,
    carte: String,
    age: age::pq::Identity,
}

impl std::fmt::Debug for Kit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kit").field("nom", &self.nom).field("carte", &self.carte).finish_non_exhaustive()
    }
}

impl Kit {
    /// Un kit neuf pour une identité nommée `nom` (son empreinte de carte se fixe ensuite, voir [`Kit::pour_carte`]).
    pub(crate) fn generer(nom: &str) -> Kit {
        Kit { nom: nom.to_owned(), carte: String::new(), age: age::pq::Identity::generate() }
    }

    /// Le même kit, rattaché à la carte d'empreinte `carte` (hexadécimal).
    pub(crate) fn pour_carte(self, carte: String) -> Kit {
        Kit { carte, ..self }
    }

    /// Le destinataire age public du kit (celui qui figure sur la carte).
    pub fn recuperation(&self) -> String {
        self.age.to_public().to_string()
    }

    /// L'identité age du kit, pour déchiffrer.
    pub fn age(&self) -> &age::pq::Identity {
        &self.age
    }

    /// L'empreinte de la carte (hexadécimal) à laquelle le kit appartient.
    pub fn carte(&self) -> &str {
        &self.carte
    }

    /// Le nom de l'identité du kit.
    pub fn nom(&self) -> &str {
        &self.nom
    }

    /// Le texte du kit, à imprimer.
    pub fn texte(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(
            "{ENTETE}\nnom: {}\ncarte: {}\nage: {}\n",
            self.nom,
            self.carte,
            self.age.to_string().expose_secret()
        ))
    }

    /// Écrit le kit dans le dossier du client, protégé comme l'identité, sans jamais écraser.
    pub(crate) fn ecrire(&self, dossier_client: &Path) -> Result<(), Erreur> {
        dossier::ecrire_secret(&dossier_client.join(FICHIER), self.texte().as_bytes(), true)
    }

    /// Relit un kit (fichier recopié ou retapé : fins de ligne Windows et marque UTF-8 en tête acceptées, rien
    /// d'autre).
    pub fn depuis_texte(texte: &str) -> Result<Kit, Erreur> {
        let texte = Zeroizing::new(texte.strip_prefix('\u{feff}').unwrap_or(texte).replace("\r\n", "\n"));
        let (v, _) = champs(&texte, "kit", ENTETE, &["nom", "carte", "age"], &[])?;
        let [nom, carte, age] = v.as_slice() else { return Err(Erreur::new("kit illisible")) };
        if !nom_valide(nom) || carte.len() != 64 || !carte.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Erreur::new("kit illisible"));
        }
        let age: age::pq::Identity = age.parse().map_err(|_| Erreur::new("kit : identité age illisible"))?;
        let kit = Kit { nom: (*nom).to_owned(), carte: (*carte).to_owned(), age };
        if *kit.texte() != *texte {
            return Err(Erreur::new("kit : forme non canonique"));
        }
        Ok(kit)
    }

    /// Lit un kit dans un fichier : une copie en clair, ou celui du poste, protégé.
    pub fn lire(chemin: &Path) -> Result<Kit, Erreur> {
        Kit::depuis_texte(&dossier::lire_secret_tel_quel(chemin)?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn copie_verifiee_notee_mais_pas_l_original() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("poste");
        let i = crate::identite::Identite::creer(&d, "Zoé").unwrap();
        let carte = crate::envoi::hex(&i.carte().unwrap().empreinte());
        let origine = d.join(FICHIER);
        assert!(!verifier_copie(&d, &origine, 5).unwrap().1, "l'original n'est pas une copie");
        assert_eq!(copie_verifiee_le(&d, &carte), None);
        let copie = t.path().join("cle_usb.txt");
        std::fs::copy(&origine, &copie).unwrap();
        assert!(verifier_copie(&d, &copie, 7).unwrap().1);
        assert_eq!(copie_verifiee_le(&d, &carte), Some(7));
        assert_eq!(copie_verifiee_le(&d, &"0".repeat(64)), None, "elle ne vaut que pour cette identité");
        // Rangée ailleurs, l'original effacé : une copie reste une copie.
        std::fs::remove_file(&origine).unwrap();
        assert!(verifier_copie(&d, &copie, 9).unwrap().1);
        std::fs::write(d.join(FICHIER_VERIFIE), "n'importe quoi\n").unwrap();
        assert_eq!(copie_verifiee_le(&d, &carte), None);
    }

    /// Le kit du poste n'est jamais en clair sous Windows (relecture du 23/12, M3) ; une copie lisible va où
    /// l'utilisateur le demande, et l'original ne s'efface qu'une fois la copie vérifiée.
    #[test]
    fn copie_lisible_ailleurs_puis_original_efface() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("poste");
        crate::identite::Identite::creer(&d, "Zoé").unwrap();
        let origine = d.join(FICHIER);
        let sur_le_disque = || std::fs::read_to_string(&origine).unwrap().contains("AGE-SECRET-KEY");
        assert_eq!(sur_le_disque(), !plisur_dpapi::DISPONIBLE);
        assert!(effacer(&d).unwrap_err().to_string().contains("aucune copie") && origine.exists());
        assert!(enregistrer_copie(&d, &d).is_err() && enregistrer_copie(&d, &d.join("kit.txt")).is_err());
        let usb = t.path().join("usb");
        std::fs::create_dir(&usb).unwrap();
        let c = enregistrer_copie(&d, &usb).unwrap();
        assert!(std::fs::read_to_string(&c).unwrap().contains("\nage: AGE-SECRET-KEY-PQ-1"), "à imprimer");
        assert_eq!(enregistrer_copie(&d, &usb).unwrap(), usb.join("kit_de_recuperation (2).txt"));
        assert!(enregistrer_copie(&d, &c).is_err(), "jamais d'écrasement");
        assert!(verifier_copie(&d, &c, 3).unwrap().1);
        effacer(&d).unwrap();
        assert!(!origine.exists() && enregistrer_copie(&d, &usb).is_err());
        // Un kit laissé en clair par une version d'avant est protégé à la prochaine lecture de l'identité.
        std::fs::copy(&c, &origine).unwrap();
        crate::identite::Identite::lire(&d).unwrap();
        assert_eq!(sur_le_disque(), !plisur_dpapi::DISPONIBLE);
        assert!(std::fs::read_to_string(&c).unwrap().contains("AGE-SECRET-KEY"), "la copie n'est pas touchée");
    }

    #[test]
    fn texte_relu_a_l_identique() {
        let k = Kit::generer("Zoé").pour_carte("ab".repeat(32));
        let t = k.texte();
        assert!(t.starts_with("plisur-kit v1\nnom: Zoé\ncarte: abab"), "{}", t.as_str());
        let relu = Kit::depuis_texte(&t).unwrap();
        assert_eq!(relu.recuperation(), k.recuperation());
        assert!(Kit::depuis_texte(&t.replace('\n', "\r\n")).is_ok(), "recopié sous Windows");
        for (avant, apres) in [("carte: ab", "carte: zz"), ("age: AGE", "age: XGE"), ("nom: Zoé", "nom:  Zoé")] {
            assert!(Kit::depuis_texte(&t.replacen(avant, apres, 1)).is_err(), "{avant}");
        }
        assert!(Kit::depuis_texte(&format!("{}\n", t.as_str())).is_err());
    }
}
