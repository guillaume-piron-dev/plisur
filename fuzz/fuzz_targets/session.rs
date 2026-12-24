//! Session SFTP complète sur un flux d'octets quelconque, après un `SSH_FXP_INIT` valide : la boucle ne doit jamais
//! paniquer, et aucun dépôt ne doit se perdre (chaque dépôt ouvert finit remis ou abandonné, remis seulement chez le
//! destinataire autorisé, avec la taille réellement reçue).
#![no_main]

use plisur_protocole::CodeStatut;
use plisur_sftp::{
    Depot, DepotTermine, Droits, ErreurStockage, FichierLisible, Lecture, Manifeste, Session, Stockage, Zone, servir,
};
use libfuzzer_sys::fuzz_target;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io::Cursor;
use std::rc::Rc;

/// SSH_FXP_INIT, version 3.
const INIT: [u8; 9] = [0, 0, 0, 5, 1, 0, 0, 0, 3];

#[derive(Default)]
struct Journal {
    ouverts: usize,
    /// (destinataire, octets reçus, taille annoncée dans le manifeste)
    remis: Vec<(String, u64, u64)>,
    abandons: usize,
}

#[derive(Clone, Default)]
struct Memoire(Rc<RefCell<Journal>>);

struct DepotMem {
    destinataire: String,
    recus: u64,
    journal: Memoire,
}

struct TermineMem(DepotMem);

struct LectureMem(Vec<u8>);

impl Depot for DepotMem {
    type Termine = TermineMem;
    fn ecrire(&mut self, donnees: &[u8]) -> Result<(), ErreurStockage> {
        self.recus = self.recus.saturating_add(donnees.len() as u64);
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
        d.journal.0.borrow_mut().remis.push((d.destinataire, d.recus, manifeste.taille));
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
        Ok(self.0.get(debut..fin).unwrap_or_default().to_vec())
    }
}

fn introuvable() -> ErreurStockage {
    ErreurStockage { code: CodeStatut::NoSuchFile, message: "introuvable".into() }
}

impl Stockage for Memoire {
    type Depot = DepotMem;
    type Lecture = LectureMem;
    fn relation_active(&mut self, _zone: Zone, destinataire: &str) -> Result<bool, ErreurStockage> {
        Ok(destinataire == "cabinet")
    }
    fn ouvrir_depot(&mut self, _zone: Zone, destinataire: &str) -> Result<DepotMem, ErreurStockage> {
        self.0.borrow_mut().ouverts += 1;
        Ok(DepotMem { destinataire: destinataire.to_owned(), recus: 0, journal: self.clone() })
    }
    fn lister(&mut self, zone: Zone) -> Result<Vec<FichierLisible>, ErreurStockage> {
        Ok(match zone {
            Zone::Recus => vec![FichierLisible { nom: "a1b2.age".into(), taille: 5, date: 0 }],
            Zone::Accuses => vec![FichierLisible { nom: "accuse_1.txt".into(), taille: 3, date: 0 }],
            Zone::Envoyer | Zone::Plisur => Vec::new(),
        })
    }
    fn ouvrir_lecture(&mut self, zone: Zone, nom: &str) -> Result<(LectureMem, FichierLisible), ErreurStockage> {
        let donnees: &[u8] = match (zone, nom) {
            (Zone::Recus, "a1b2.age") => b"chiff",
            (Zone::Accuses, "accuse_1.txt") => b"ok\n",
            _ => return Err(introuvable()),
        };
        let f = FichierLisible { nom: nom.to_owned(), taille: donnees.len() as u64, date: 0 };
        Ok((LectureMem(donnees.to_vec()), f))
    }
}

fuzz_target!(|donnees: &[u8]| {
    let memoire = Memoire::default();
    let droits = Droits {
        compte: "dupont".into(),
        destinataires: BTreeSet::from(["cabinet".to_owned()]),
        reception: true,
        mode_plisur: true,
        taille_max_depot: 1 << 16,
    };
    let session = Session::new(memoire.clone(), droits);
    let mut entree = INIT.to_vec();
    entree.extend_from_slice(donnees);
    let fin = servir(&mut Cursor::new(entree), &mut Vec::new(), session);
    let j = memoire.0.borrow();
    assert_eq!(j.ouverts, j.remis.len() + j.abandons, "dépôt perdu");
    assert_eq!(fin.bilan.remis, j.remis.len(), "bilan faux");
    for (destinataire, recus, annonce) in &j.remis {
        assert_eq!(destinataire, "cabinet", "dépôt remis à un destinataire non autorisé");
        assert_eq!(recus, annonce, "taille du manifeste différente des octets reçus");
    }
});
