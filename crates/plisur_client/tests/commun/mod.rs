//! Un serveur SFTP d'essai, dans ce processus : une vraie session SSH (mêmes algorithmes que le client), et des
//! réponses choisies par l'essai, comme en donnerait un serveur compromis ou en panne. Rien n'écoute hors de
//! `127.0.0.1`.
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use plisur_client::ssh::{Connexion, Serveur};
use russh::keys::{HashAlg, PrivateKey, ssh_key};
use russh::server::{Auth, Msg, Session, VerifiedPublicKey};
use russh::{Channel, ChannelId};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, SftpString, Status, StatusCode,
};
use russh_sftp::server::StatusReply;

/// Ce que rend la lecture d'un fichier.
#[derive(Clone)]
pub enum Contenu {
    /// Ces octets.
    Octets(Vec<u8>),
    /// Une erreur, avec ce message.
    Erreur(String),
    /// La liaison est coupée net.
    Coupure,
}

/// Un fichier annoncé : son nom, la taille que le serveur dit, et ce que rend sa lecture.
#[derive(Clone)]
pub struct Annonce {
    pub nom: String,
    pub taille: u64,
    pub contenu: Contenu,
}

/// Un fichier honnête.
pub fn honnete(nom: &str, octets: &[u8]) -> Annonce {
    Annonce {
        nom: nom.to_owned(),
        taille: u64::try_from(octets.len()).unwrap(),
        contenu: Contenu::Octets(octets.to_vec()),
    }
}

/// Ce que fait le serveur d'essai.
#[derive(Default)]
pub struct Scenario {
    /// Les fichiers de chaque dossier (`/recus`, `/accuses`).
    pub dossiers: BTreeMap<String, Vec<Annonce>>,
    /// Le message d'erreur donné à chaque effacement ; sans lui, l'effacement réussit.
    pub refus_d_effacer: Option<String>,
    /// La liste d'un dossier ne finit jamais.
    pub liste_sans_fin: bool,
    /// La seule clé SSH acceptée (ligne `ssh-ed25519 …` que l'administrateur a reçue) ; sans elle, toutes le sont.
    pub cle_autorisee: Mutex<Option<String>>,
    /// Chemins effacés.
    pub effaces: Mutex<Vec<String>>,
}

type Clients = Arc<Mutex<Vec<std::net::TcpStream>>>;

struct Ssh {
    scenario: Arc<Scenario>,
    clients: Clients,
    canaux: HashMap<ChannelId, Channel<Msg>>,
}

impl russh::server::Handler for Ssh {
    type Error = russh::Error;

    async fn auth_publickey(&mut self, _: &str, cle: VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        let autorisee = self.scenario.cle_autorisee.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let sienne = |ligne: String| {
            let attendue = ssh_key::PublicKey::from_openssh(&ligne).unwrap();
            attendue.key_data() == cle.public_key.key_data()
        };
        Ok(if autorisee.is_none_or(sienne) { Auth::Accept } else { Auth::reject() })
    }

    async fn channel_open_session(
        &mut self,
        canal: Channel<Msg>,
        reponse: russh::server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.canaux.insert(canal.id(), canal);
        reponse.accept().await;
        Ok(())
    }

    async fn subsystem_request(&mut self, id: ChannelId, _: &str, session: &mut Session) -> Result<(), Self::Error> {
        let Some(canal) = self.canaux.remove(&id) else { return session.channel_failure(id) };
        session.channel_success(id)?;
        let sftp = Sftp { scenario: Arc::clone(&self.scenario), clients: Arc::clone(&self.clients), listes: 0 };
        russh_sftp::server::run(canal.into_stream(), sftp).await;
        Ok(())
    }
}

struct Sftp {
    scenario: Arc<Scenario>,
    clients: Clients,
    /// Réponses à `READDIR` déjà données pour le dossier ouvert.
    listes: u64,
}

fn statut(id: u32, status_code: StatusCode, message: &str) -> Status {
    Status { id, status_code, error_message: message.to_owned(), language_tag: "fr".to_owned() }
}

impl Sftp {
    fn annonce(&self, chemin: &str) -> Option<&Annonce> {
        let (dossier, nom) = chemin.rsplit_once('/')?;
        self.scenario.dossiers.get(dossier)?.iter().find(|a| a.nom == nom)
    }
}

impl russh_sftp::server::Handler for Sftp {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported.into()
    }

    async fn stat(&mut self, id: u32, _: SftpString) -> Result<Attrs, Self::Error> {
        Ok(Attrs { id, attrs: FileAttributes::empty() })
    }

    async fn opendir(&mut self, id: u32, chemin: SftpString) -> Result<Handle, Self::Error> {
        self.listes = 0;
        Ok(Handle { id, handle: chemin.into() })
    }

    async fn readdir(&mut self, id: u32, dossier: SftpHandle) -> Result<Name, Self::Error> {
        self.listes += 1;
        let fichier = |nom: &str, taille: u64| {
            let mut attrs = FileAttributes::empty();
            attrs.size = Some(taille);
            attrs.permissions = Some(0o100_640);
            File { filename: nom.into(), longname: String::new(), attrs }
        };
        if self.scenario.liste_sans_fin {
            let n = self.listes;
            return Ok(Name { id, files: (0..1000).map(|i| fichier(&format!("{n:016x}{i:016x}.age"), 1)).collect() });
        }
        if self.listes > 1 {
            return Err(StatusCode::Eof.into());
        }
        let dossier = String::from_utf8_lossy(dossier.as_bytes()).into_owned();
        let annonces = self.scenario.dossiers.get(&dossier).cloned().unwrap_or_default();
        Ok(Name { id, files: annonces.iter().map(|a| fichier(&a.nom, a.taille)).collect() })
    }

    async fn open(
        &mut self,
        id: u32,
        chemin: SftpString,
        _: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        Ok(Handle { id, handle: chemin.into() })
    }

    async fn read(&mut self, id: u32, fichier: SftpHandle, debut: u64, n: u32) -> Result<Data, Self::Error> {
        let chemin = String::from_utf8_lossy(fichier.as_bytes()).into_owned();
        match self.annonce(&chemin).map(|a| a.contenu.clone()) {
            Some(Contenu::Octets(o)) => {
                let debut = usize::try_from(debut).unwrap().min(o.len());
                let fin = (debut + usize::try_from(n).unwrap()).min(o.len());
                if debut == fin { Err(StatusCode::Eof.into()) } else { Ok(Data { id, data: o[debut..fin].to_vec() }) }
            }
            Some(Contenu::Erreur(m)) => Err(StatusReply::new(StatusCode::Failure).with_message(m)),
            Some(Contenu::Coupure) => {
                for c in self.clients.lock().unwrap_or_else(PoisonError::into_inner).iter() {
                    let _ = c.shutdown(std::net::Shutdown::Both);
                }
                Err(StatusCode::ConnectionLost.into())
            }
            None => Err(StatusCode::NoSuchFile.into()),
        }
    }

    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, Self::Error> {
        Ok(statut(id, StatusCode::Ok, ""))
    }

    async fn remove(&mut self, id: u32, chemin: SftpString) -> Result<Status, Self::Error> {
        if let Some(m) = &self.scenario.refus_d_effacer {
            return Ok(statut(id, StatusCode::Failure, m));
        }
        self.scenario.effaces.lock().unwrap_or_else(PoisonError::into_inner).push(chemin.to_string());
        Ok(statut(id, StatusCode::Ok, ""))
    }
}

/// Lance le serveur d'essai et rend de quoi s'y connecter. Il s'arrête avec le processus de l'essai.
pub fn lancer(scenario: Scenario) -> (Serveur, Arc<Scenario>) {
    let scenario = Arc::new(scenario);
    let cle = PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&[5; 32]));
    let empreinte = cle.public_key().fingerprint(HashAlg::Sha256).to_string();
    let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecoute.local_addr().unwrap().port();
    let config = Arc::new(russh::server::Config { keys: vec![cle], ..Default::default() });
    let partage = Arc::clone(&scenario);
    std::thread::spawn(move || {
        let moteur = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build().unwrap();
        for flux in ecoute.incoming() {
            let flux = flux.unwrap();
            flux.set_nonblocking(true).unwrap();
            let clients: Clients = Arc::new(Mutex::new(vec![flux.try_clone().unwrap()]));
            let ssh = Ssh { scenario: Arc::clone(&partage), clients, canaux: HashMap::new() };
            let config = Arc::clone(&config);
            moteur.block_on(async move {
                let flux = tokio::net::TcpStream::from_std(flux).unwrap();
                if let Ok(session) = russh::server::run_stream(config, flux, ssh).await {
                    let _ = session.await;
                }
            });
        }
    });
    (Serveur::nouveau("127.0.0.1", port, "bureau", &empreinte).unwrap(), scenario)
}

/// Une connexion au serveur d'essai, avec la clé SSH du dossier `client`.
pub fn connecter(serveur: &Serveur, client: &Path) -> Connexion {
    Connexion::connecter(serveur, &plisur_client::ssh::cle_ssh(client, "bureau").unwrap()).unwrap()
}
