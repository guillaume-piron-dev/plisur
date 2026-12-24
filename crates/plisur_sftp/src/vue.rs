//! Vue virtuelle : traduction d'un chemin déjà validé en emplacement de la vue.

/// Les quatre dossiers de la racine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Zone {
    /// `/envoyer` : dépôt de fichiers en clair, chiffrés à la réception (mode A), écriture seule.
    Envoyer,
    /// `/plisur` : dépôt de fichiers déjà chiffrés par le client Plisur (mode B), écriture seule.
    Plisur,
    /// `/recus` : fichiers reçus, lecture seule.
    Recus,
    /// `/accuses` : accusés de réception signés, lecture seule.
    Accuses,
}

impl Zone {
    /// Les zones, dans l'ordre d'affichage.
    pub const TOUTES: [Zone; 4] = [Zone::Envoyer, Zone::Plisur, Zone::Recus, Zone::Accuses];

    /// Nom du dossier à la racine.
    pub fn nom(self) -> &'static str {
        match self {
            Zone::Envoyer => "envoyer",
            Zone::Plisur => "plisur",
            Zone::Recus => "recus",
            Zone::Accuses => "accuses",
        }
    }

    /// Zone correspondant à un nom de dossier de la racine.
    pub fn depuis_nom(nom: &str) -> Option<Zone> {
        Zone::TOUTES.into_iter().find(|z| z.nom() == nom)
    }

    /// Vrai pour les zones de dépôt (un sous-dossier par destinataire).
    pub fn est_depot(self) -> bool {
        matches!(self, Zone::Envoyer | Zone::Plisur)
    }
}

/// Un emplacement de la vue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Emplacement {
    /// `/`
    Racine,
    /// `/envoyer`, `/plisur`, `/recus` ou `/accuses`.
    Zone(Zone),
    /// `/envoyer/<destinataire>` ou `/plisur/<destinataire>`.
    Destinataire(Zone, String),
    /// `/envoyer/<destinataire>/<nom>` ou `/plisur/<destinataire>/<nom>`.
    Depot(Zone, String, String),
    /// `/recus/<nom>` ou `/accuses/<nom>`.
    Fichier(Zone, String),
}

impl Emplacement {
    /// Emplacement désigné par des composants déjà validés (`plisur_protocole::valider_chemin`). `None` si le
    /// chemin ne correspond à rien dans la vue. Le dossier courant est toujours `/` : relatif et absolu se valent.
    pub fn depuis_composants(composants: &[&str]) -> Option<Emplacement> {
        match composants {
            [] => Some(Emplacement::Racine),
            [zone] => Zone::depuis_nom(zone).map(Emplacement::Zone),
            [zone, nom] => {
                let zone = Zone::depuis_nom(zone)?;
                if zone.est_depot() {
                    Some(Emplacement::Destinataire(zone, (*nom).to_owned()))
                } else {
                    Some(Emplacement::Fichier(zone, (*nom).to_owned()))
                }
            }
            [zone, destinataire, nom] => {
                let zone = Zone::depuis_nom(zone)?;
                zone.est_depot().then(|| Emplacement::Depot(zone, (*destinataire).to_owned(), (*nom).to_owned()))
            }
            _ => None,
        }
    }

    /// Chemin absolu de l'emplacement.
    pub fn chemin(&self) -> String {
        match self {
            Emplacement::Racine => "/".to_owned(),
            Emplacement::Zone(z) => format!("/{}", z.nom()),
            Emplacement::Destinataire(z, d) => format!("/{}/{d}", z.nom()),
            Emplacement::Depot(z, d, n) => format!("/{}/{d}/{n}", z.nom()),
            Emplacement::Fichier(z, n) => format!("/{}/{n}", z.nom()),
        }
    }

    /// Vrai si l'emplacement est un dossier de la vue.
    pub fn est_dossier(&self) -> bool {
        matches!(self, Emplacement::Racine | Emplacement::Zone(_) | Emplacement::Destinataire(..))
    }
}
