//! Ce que la session attend du stockage. Le stockage réel chiffre à la réception (lot 1.4) ; les tests utilisent
//! un stockage en mémoire.

use crate::Zone;
use plisur_protocole::CodeStatut;

/// Erreur du stockage, avec un message que l'on peut montrer au client (aucun chemin réel, aucun détail interne).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErreurStockage {
    /// Code SFTP renvoyé au client.
    pub code: CodeStatut,
    /// Message court pour le client.
    pub message: String,
}

impl ErreurStockage {
    /// Erreur générique `SSH_FX_FAILURE`.
    pub fn echec(message: &str) -> Self {
        ErreurStockage { code: CodeStatut::Failure, message: message.to_owned() }
    }
}

/// Un fichier lisible de `/recus` ou `/accuses`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FichierLisible {
    /// Nom affiché (identifiant aléatoire suivi de `.age`, ou nom d'accusé).
    pub nom: String,
    /// Taille en octets.
    pub taille: u64,
    /// Date de modification, en secondes depuis 1970.
    pub date: u32,
}

/// Ce qui est écrit dans le manifeste chiffré d'un dépôt (doc 05) au moment de le remettre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifeste {
    /// Nom donné par le client, après un éventuel renommage (`bilan.pdf.filepart` → `bilan.pdf`).
    pub nom: String,
    /// Nombre d'octets reçus.
    pub taille: u64,
    /// Date de modification annoncée par le client, s'il en a donné une.
    pub date_modification: Option<u32>,
}

/// Un dépôt en cours d'écriture. Les octets arrivent dans l'ordre, sans trou ni retour en arrière.
pub trait Depot {
    /// Dépôt dont toutes les données sont arrivées, en attente de son manifeste.
    type Termine: DepotTermine;

    /// Ajoute des octets à la fin du dépôt.
    fn ecrire(&mut self, donnees: &[u8]) -> Result<(), ErreurStockage>;

    /// Toutes les données sont arrivées (le client a fermé le fichier).
    fn terminer(self) -> Result<Self::Termine, ErreurStockage>;

    /// Le dépôt est incomplet (déconnexion en cours de transfert) : rien ne doit en rester.
    fn abandonner(self);
}

/// Un dépôt complet, qui n'attend plus que son manifeste.
pub trait DepotTermine {
    /// Écrit le manifeste et rend le dépôt remettable au destinataire.
    fn remettre(self, manifeste: &Manifeste) -> Result<(), ErreurStockage>;

    /// Le client a supprimé le fichier qu'il venait de déposer : rien ne doit en rester.
    fn abandonner(self);
}

/// Un fichier ouvert en lecture.
pub trait Lecture {
    /// Lit au plus `longueur` octets à partir de `decalage`. Un résultat vide signifie la fin du fichier.
    fn lire(&mut self, decalage: u64, longueur: u32) -> Result<Vec<u8>, ErreurStockage>;
}

/// Le stockage d'un compte.
pub trait Stockage {
    /// Type des dépôts en cours.
    type Depot: Depot;
    /// Type des fichiers ouverts en lecture.
    type Lecture: Lecture;

    /// Le compte peut-il encore déposer pour `destinataire` ? Relu à chaque ouverture de dépôt (EXG-28) : une relation
    /// retirée par `plisur-admin` pendant une session vaut dès le dépôt suivant.
    fn relation_active(&mut self, zone: Zone, destinataire: &str) -> Result<bool, ErreurStockage>;

    /// Commence un dépôt pour `destinataire` dans une zone de dépôt.
    fn ouvrir_depot(&mut self, zone: Zone, destinataire: &str) -> Result<Self::Depot, ErreurStockage>;

    /// Fichiers d'une zone lisible.
    fn lister(&mut self, zone: Zone) -> Result<Vec<FichierLisible>, ErreurStockage>;

    /// Ouvre un fichier d'une zone lisible.
    fn ouvrir_lecture(&mut self, zone: Zone, nom: &str) -> Result<(Self::Lecture, FichierLisible), ErreurStockage>;

    /// Efface un fichier reçu (`/recus`) que son destinataire a ouvert. Par défaut, rien ne s'efface.
    fn supprimer(&mut self, _zone: Zone, _nom: &str) -> Result<(), ErreurStockage> {
        Err(ErreurStockage { code: CodeStatut::PermissionDenied, message: "rien ne s'efface ici".to_owned() })
    }

    /// Renseignements sur un fichier d'une zone lisible, `None` s'il n'existe pas.
    fn infos(&mut self, zone: Zone, nom: &str) -> Result<Option<FichierLisible>, ErreurStockage> {
        Ok(self.lister(zone)?.into_iter().find(|f| f.nom == nom))
    }
}
