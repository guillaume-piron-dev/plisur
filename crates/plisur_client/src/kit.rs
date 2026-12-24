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
//! Le fichier `kit_de_recuperation.txt` est écrit une fois, à la création de l'identité (0600, jamais écrasé) : à
//! imprimer, puis à effacer du poste. `plisur kit verifier` dit si un kit correspond bien à l'identité.

use std::path::Path;

use age::secrecy::ExposeSecret as _;
use zeroize::Zeroizing;

use crate::texte::{champs, nom_valide};
use crate::{Erreur, dossier};

/// Première ligne d'un kit.
pub const ENTETE: &str = "plisur-kit v1";
/// Nom du fichier du kit, écrit à la création de l'identité.
pub const FICHIER: &str = "kit_de_recuperation.txt";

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

    /// Écrit le kit dans le dossier du client (0600), sans jamais écraser.
    pub(crate) fn ecrire(&self, dossier_client: &Path) -> Result<(), Erreur> {
        dossier::ecrire_prive(&dossier_client.join(FICHIER), self.texte().as_bytes(), true)
    }

    /// Relit un kit (fichier recopié ou retapé : fins de ligne Windows et marque UTF-8 en tête acceptées, rien d'autre).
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

    /// Lit un kit dans un fichier.
    pub fn lire(chemin: &Path) -> Result<Kit, Erreur> {
        Kit::depuis_texte(&Zeroizing::new(dossier::lire(chemin)?))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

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
