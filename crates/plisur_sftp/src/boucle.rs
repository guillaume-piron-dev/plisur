//! Boucle de service : lit les paquets SFTP sur une entrée, répond sur une sortie, jusqu'à la fin du flux. Le
//! programme `plisur-sftp` la branche sur l'entrée et la sortie standard que lui donne sshd.

use crate::{Bilan, Issue, Session, Stockage};
use plisur_protocole::{ErreurTrame, Reponse, Requete, lire_paquet};
use std::fmt;
use std::io::{self, Read, Write};

/// Pourquoi la session s'est arrêtée autrement que par une déconnexion propre.
#[derive(Debug)]
pub enum Arret {
    /// Flux illisible (paquet trop grand, vide ou coupé) ou erreur de lecture.
    Trame(ErreurTrame),
    /// Le client n'a pas respecté le protocole.
    Protocole(&'static str),
    /// La réponse n'a pas pu être écrite.
    Ecriture(io::Error),
    /// Une réponse n'a pas pu être encodée.
    Encodage,
}

impl fmt::Display for Arret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Arret::Trame(e) => write!(f, "flux SFTP illisible : {e}"),
            Arret::Protocole(raison) => write!(f, "protocole non respecté : {raison}"),
            Arret::Ecriture(e) => write!(f, "écriture de la réponse impossible : {e}"),
            Arret::Encodage => f.write_str("réponse impossible à encoder"),
        }
    }
}

/// Fin d'une session.
#[derive(Debug)]
pub struct Fin {
    /// Ce qui est advenu des dépôts.
    pub bilan: Bilan,
    /// `None` si le client s'est déconnecté proprement, entre deux paquets.
    pub arret: Option<Arret>,
}

/// Sert une session jusqu'à la fin du flux d'entrée ou jusqu'à une erreur. Quelle que soit la cause de l'arrêt,
/// la session est terminée : dépôts incomplets abandonnés, dépôts complets remis.
pub fn servir<R: Read, W: Write, S: Stockage>(entree: &mut R, sortie: &mut W, mut session: Session<S>) -> Fin {
    let arret = loop {
        let corps = match lire_paquet(entree) {
            Ok(Some(corps)) => corps,
            Ok(None) => break None,
            Err(e) => break Some(Arret::Trame(e)),
        };
        let reponse = match Requete::decoder(&corps) {
            Ok(requete) => match session.traiter(requete) {
                Issue::Repondre(r) => r,
                Issue::Fermer(raison) => break Some(Arret::Protocole(raison)),
            },
            // Paquet indécodable : on répond à la bonne requête si on peut la reconnaître, sinon on coupe.
            Err(e) => match Requete::id_brut(&corps) {
                Some(id) if session.initialisee() => Reponse::statut(id, e.code(), &e.to_string()),
                _ => break Some(Arret::Protocole("paquet indécodable avant l'initialisation ou sans identifiant")),
            },
        };
        let Ok(octets) = reponse.encoder() else {
            break Some(Arret::Encodage);
        };
        if let Err(e) = sortie.write_all(&octets).and_then(|()| sortie.flush()) {
            break Some(Arret::Ecriture(e));
        }
    };
    Fin { bilan: session.terminer(), arret }
}
