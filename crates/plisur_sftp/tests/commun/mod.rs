//! Stockage en mémoire partagé par les tests : il compte les dépôts ouverts, remis et abandonnés.
#![allow(dead_code)]

use plisur_protocole::CodeStatut;
use plisur_sftp::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

// --- Stockage en mémoire ---------------------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct Journal {
    pub ouverts: usize,
    pub remis: Vec<(Zone, String, Vec<u8>, Manifeste)>,
    pub abandons: usize,
    pub recus: Vec<(String, Vec<u8>)>,
    pub echouer_remise: bool,
    pub relations_retirees: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Memoire(pub Rc<RefCell<Journal>>);

pub struct DepotMem {
    zone: Zone,
    destinataire: String,
    donnees: Vec<u8>,
    journal: Memoire,
}

pub struct TermineMem(DepotMem);

pub struct LectureMem(Vec<u8>);

impl Depot for DepotMem {
    type Termine = TermineMem;
    fn ecrire(&mut self, donnees: &[u8]) -> Result<(), ErreurStockage> {
        self.donnees.extend_from_slice(donnees);
        Ok(())
    }
    fn terminer(self) -> Result<TermineMem, ErreurStockage> {
        Ok(TermineMem(self))
    }
    fn abandonner(self) {
        self.journal.0.borrow_mut().abandons += 1;
    }
}

impl DepotTermine for TermineMem {
    fn remettre(self, manifeste: &Manifeste) -> Result<(), ErreurStockage> {
        let d = self.0;
        let mut j = d.journal.0.borrow_mut();
        if j.echouer_remise {
            j.abandons += 1;
            return Err(ErreurStockage::echec("disque plein"));
        }
        j.remis.push((d.zone, d.destinataire, d.donnees, manifeste.clone()));
        Ok(())
    }
    fn abandonner(self) {
        self.0.journal.0.borrow_mut().abandons += 1;
    }
}

impl Lecture for LectureMem {
    fn lire(&mut self, decalage: u64, longueur: u32) -> Result<Vec<u8>, ErreurStockage> {
        let debut = usize::try_from(decalage).unwrap_or(usize::MAX).min(self.0.len());
        let fin = debut.saturating_add(longueur as usize).min(self.0.len());
        Ok(self.0[debut..fin].to_vec())
    }
}

impl Stockage for Memoire {
    type Depot = DepotMem;
    type Lecture = LectureMem;
    fn relation_active(&mut self, _zone: Zone, destinataire: &str) -> Result<bool, ErreurStockage> {
        Ok(!self.0.borrow().relations_retirees.iter().any(|d| d == destinataire))
    }
    fn ouvrir_depot(&mut self, zone: Zone, destinataire: &str) -> Result<DepotMem, ErreurStockage> {
        self.0.borrow_mut().ouverts += 1;
        Ok(DepotMem { zone, destinataire: destinataire.to_owned(), donnees: Vec::new(), journal: self.clone() })
    }
    fn lister(&mut self, zone: Zone) -> Result<Vec<FichierLisible>, ErreurStockage> {
        Ok(match zone {
            Zone::Recus => self
                .0
                .borrow()
                .recus
                .iter()
                .map(|(nom, d)| FichierLisible { nom: nom.clone(), taille: d.len() as u64, date: 1_798_156_800 })
                .collect(),
            Zone::Accuses => vec![FichierLisible { nom: "accuse_1.txt".into(), taille: 3, date: 0 }],
            _ => Vec::new(),
        })
    }
    fn supprimer(&mut self, zone: Zone, nom: &str) -> Result<(), ErreurStockage> {
        let mut j = self.0.borrow_mut();
        let avant = j.recus.len();
        j.recus.retain(|(n, _)| !(zone == Zone::Recus && n == nom));
        if j.recus.len() == avant {
            return Err(ErreurStockage { code: CodeStatut::NoSuchFile, message: "introuvable".into() });
        }
        Ok(())
    }
    fn ouvrir_lecture(&mut self, zone: Zone, nom: &str) -> Result<(LectureMem, FichierLisible), ErreurStockage> {
        let donnees = match zone {
            Zone::Recus => self.0.borrow().recus.iter().find(|(n, _)| n == nom).map(|(_, d)| d.clone()),
            Zone::Accuses if nom == "accuse_1.txt" => Some(b"ok\n".to_vec()),
            _ => None,
        };
        let donnees =
            donnees.ok_or_else(|| ErreurStockage { code: CodeStatut::NoSuchFile, message: "introuvable".into() })?;
        let f = FichierLisible { nom: nom.to_owned(), taille: donnees.len() as u64, date: 0 };
        Ok((LectureMem(donnees), f))
    }
}

pub fn droits() -> Droits {
    Droits {
        compte: "dupont".into(),
        destinataires: BTreeSet::from(["cabinet".to_owned()]),
        reception: true,
        mode_plisur: true,
        taille_max_depot: 1 << 20,
    }
}
