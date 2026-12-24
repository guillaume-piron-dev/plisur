//! Les envois signés déjà ouverts sur ce poste (`envois_ouverts.txt`, dans le dossier du client). Une signature reste
//! valable pour toujours : un serveur compromis pourrait représenter, des mois plus tard, un ancien envoi (un RIB, un
//! contrat remplacé depuis), qui s'ouvrirait comme neuf. L'identifiant de l'envoi est signé : le même ne revient pas.
//!
//! Une ligne par envoi : `plisur-envoi-ouvert v1 <empreinte de l'expéditeur> <envoi> <heure de l'ouverture>`. Rien de
//! secret. L'historique des reçus complète pour les envois ouverts avant que ce fichier existe.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use crate::texte::nombre;
use crate::{Erreur, dossier, historique};

/// Nom du fichier, dans le dossier du client.
pub const FICHIER: &str = "envois_ouverts.txt";
const ENTETE: &str = "plisur-envoi-ouvert v1";
/// Lu au plus : 256 Mio, près de deux millions d'envois.
const TAILLE_MAX: u64 = 1 << 28;

/// Les envois déjà ouverts, et quand.
#[derive(Debug, Default)]
pub(crate) struct DejaOuverts {
    /// Par expéditeur et envoi.
    signes: BTreeMap<(String, String), u64>,
    /// Les mêmes, par envoi seul.
    envois: BTreeMap<String, u64>,
    /// Ceux de l'historique, qui ne dit que le nom de l'expéditeur.
    anciens: BTreeMap<String, u64>,
}

impl DejaOuverts {
    /// Lit ce que le poste sait ; une ligne illisible est sautée.
    pub(crate) fn lire(dossier_client: &Path) -> Result<DejaOuverts, Erreur> {
        let mut d = DejaOuverts::default();
        for r in historique::lire(dossier_client)?.recus.iter().filter(|r| !r.mode_a) {
            d.anciens.entry(r.envoi.clone()).or_insert(r.le);
        }
        let f = dossier_client.join(FICHIER);
        if std::fs::symlink_metadata(&f).is_ok() {
            for l in dossier::lire_au_plus(&f, TAILLE_MAX)?.lines() {
                let champs = l.strip_prefix(ENTETE).and_then(|r| r.strip_prefix(' ')).map(|r| r.split(' '));
                let Some([de, envoi, le]) = champs.and_then(|c| <[&str; 3]>::try_from(c.collect::<Vec<_>>()).ok())
                else {
                    continue;
                };
                if let Some(le) = nombre(le) {
                    d.retenir(de, envoi, le);
                }
            }
        }
        Ok(d)
    }

    fn retenir(&mut self, de: &str, envoi: &str, le: u64) {
        self.signes.entry((de.to_owned(), envoi.to_owned())).or_insert(le);
        self.envois.entry(envoi.to_owned()).or_insert(le);
    }

    /// Quand cet envoi de cet expéditeur a été ouvert, s'il l'a été.
    pub(crate) fn quand(&self, de: &str, envoi: &str) -> Option<u64> {
        let signe = self.signes.get(&(de.to_owned(), envoi.to_owned())).copied();
        // L'historique ne sert que pour un envoi d'avant ce fichier : noté ici pour un autre expéditeur, ce n'est pas
        // le même envoi.
        signe.or_else(|| self.anciens.get(envoi).filter(|_| !self.envois.contains_key(envoi)).copied())
    }

    /// Quand un envoi de cet identifiant a été ouvert, de qui que ce soit : pour des morceaux seuls, qui ne disent pas
    /// qui les envoie.
    pub(crate) fn envoi(&self, envoi: &str) -> Option<u64> {
        self.envois.get(envoi).or_else(|| self.anciens.get(envoi)).copied()
    }

    /// Note un envoi qui vient d'être ouvert, ici et sur le disque.
    pub(crate) fn noter(&mut self, dossier_client: &Path, de: &str, envoi: &str, le: u64) -> Result<(), Erreur> {
        self.retenir(de, envoi, le);
        let f = dossier_client.join(FICHIER);
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options
            .open(&f)
            .and_then(|mut o| {
                o.write_all(format!("{ENTETE} {de} {envoi} {le}\n").as_bytes()).and_then(|()| o.sync_all())
            })
            .map_err(|e| Erreur::new(format!("{} : {e}", f.display())))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn notes_relues_et_lignes_abimees_sautees() {
        let d = tempfile::tempdir().unwrap();
        let mut o = DejaOuverts::lire(d.path()).unwrap();
        assert_eq!(o.quand("alice", "e1"), None);
        o.noter(d.path(), "alice", "e1", 5).unwrap();
        o.noter(d.path(), "alice", "e1", 9).unwrap();
        let f = d.path().join(FICHIER);
        std::fs::write(&f, format!("{}n'importe quoi\n{ENTETE} x\n", std::fs::read_to_string(&f).unwrap())).unwrap();
        let o = DejaOuverts::lire(d.path()).unwrap();
        assert_eq!((o.quand("alice", "e1"), o.envoi("e1")), (Some(5), Some(5)), "la première ouverture");
        assert_eq!((o.quand("mallory", "e1"), o.quand("alice", "e2")), (None, None));
    }
}
