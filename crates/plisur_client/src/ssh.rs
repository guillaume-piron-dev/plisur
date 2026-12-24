//! SSH côté client (doc 04, D3) : `russh`, indépendant de l'OpenSSH du système (doc 19 § 2).
//!
//! - Échange de clés **`mlkem768x25519-sha256` seulement** (avec l'échange « strict » contre Terrapin) : un serveur
//!   sans post-quantique est refusé avant toute authentification.
//! - Clé d'hôte **épinglée** : l'empreinte SHA-256 publiée par l'administrateur (`plisur serveur choisir`), comparée
//!   à chaque connexion ; une autre clé arrête tout (doc 10, contrôle 3). Pas de « confiance au premier usage ».
//! - Authentification par la clé SSH Ed25519 du client (`cle_ssh`, format OpenSSH, 0600), née sur le poste ; sa
//!   partie publique (`plisur identite cle-ssh`) est donnée à l'administrateur pour créer le compte.
//! - Chiffrement AES-256-GCM seul, comme le serveur (`plisur-admin`, décision du 23/12). RSA, DH, ECDSA et SHA-1 ne
//!   sont même pas compilés (fonctions de `russh` désactivées).
//!
//! Façade synchrone : un moteur `tokio` à un fil, des délais sur chaque échange.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate, ssh_key};
use russh::{Preferred, client};
use russh_sftp::client::SftpSession;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use crate::borne::{Bornee, Reste};
use crate::envoi::Depot;
use crate::nom::affichable;
use crate::ouverture::Origine;
use crate::texte::champs;
use crate::{Erreur, dossier};

/// Fichier du serveur choisi, dans le dossier du client.
pub const FICHIER_SERVEUR: &str = "serveur.txt";
/// Fichier de la clé SSH du client.
pub const FICHIER_CLE_SSH: &str = "cle_ssh";
const ENTETE_SERVEUR: &str = "plisur-serveur v1";
/// Ce que le serveur peut envoyer pour la liste d'un dossier, au plus : 16 Mio, quelque 80 000 fichiers. La liste est
/// gardée en mémoire ; sans borne, un serveur compromis la remplirait.
const LISTE_MAX: u64 = 16 * 1024 * 1024;
/// Délai de chaque échange avec le serveur.
const DELAI: Duration = Duration::from_secs(60);

/// Un nom de compte Plisur, la règle des comptes du serveur : 2 à 32 caractères, une minuscule d'abord, puis
/// minuscules, chiffres, `-` et `_`.
pub fn compte_valide(compte: &str) -> bool {
    let mut car = compte.bytes();
    (2..=32).contains(&compte.len())
        && car.next().is_some_and(|b| b.is_ascii_lowercase())
        && car.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Refuse un compte de destinataire mal écrit, avec la règle à suivre.
pub fn verifier_compte(compte: &str) -> Result<(), Erreur> {
    if compte_valide(compte) {
        Ok(())
    } else {
        Err(Erreur::new("compte destinataire invalide (minuscules, chiffres, - et _)"))
    }
}

/// Le serveur Plisur du client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serveur {
    /// Nom ou adresse.
    pub hote: String,
    /// Port SSH.
    pub port: u16,
    /// Compte de l'utilisateur sur ce serveur.
    pub compte: String,
    /// Empreinte de la clé d'hôte, `SHA256:…`, publiée par l'administrateur.
    pub empreinte: String,
}

impl Serveur {
    /// Vérifie les champs (hôte sans espace, compte au format des comptes Plisur, empreinte `SHA256:`) ; un refus dit
    /// lequel et pourquoi.
    pub fn nouveau(hote: &str, port: u16, compte: &str, empreinte: &str) -> Result<Serveur, Erreur> {
        let hote_ok =
            !hote.is_empty() && hote.len() <= 253 && !hote.chars().any(|c| c.is_whitespace() || c.is_control());
        let compte_ok = compte_valide(compte);
        let empreinte_ok = empreinte
            .strip_prefix("SHA256:")
            .is_some_and(|e| e.len() == 43 && e.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/'));
        let faute = if !hote_ok {
            "l'adresse est un nom ou une adresse IP, sans espace"
        } else if port == 0 {
            "le port va de 1 à 65535 (22 d'habitude)"
        } else if !compte_ok {
            "votre compte s'écrit en minuscules, chiffres, - et _, de 2 à 32 caractères, une lettre d'abord"
        } else if !empreinte_ok {
            "l'empreinte est « SHA256: » suivi de 43 caractères ; l'administrateur la donne (ssh-keygen -lf \
             /etc/ssh/ssh_host_ed25519_key.pub)"
        } else {
            return Ok(Serveur {
                hote: hote.to_owned(),
                port,
                compte: compte.to_owned(),
                empreinte: empreinte.to_owned(),
            });
        };
        Err(Erreur::new(format!("serveur refusé : {faute}")))
    }

    /// Lit ce que l'utilisateur a tapé ou collé, espaces autour tolérés. L'empreinte peut être la ligne entière de
    /// `ssh-keygen -lf` : elle doit n'en contenir qu'une.
    pub fn depuis_saisie(hote: &str, port: &str, compte: &str, empreinte: &str) -> Result<Serveur, Erreur> {
        let mut empreintes = empreinte.split_whitespace().filter(|m| m.starts_with("SHA256:"));
        let empreinte = match (empreintes.next(), empreintes.next()) {
            (Some(une), None) => une,
            _ => empreinte.trim(),
        };
        Serveur::nouveau(hote.trim(), port.trim().parse().unwrap_or(0), compte.trim(), empreinte)
    }

    /// Se connecte avec la clé SSH de `dossier_client`, puis raccroche : la bonne clé d'hôte, l'échange post-quantique
    /// et un compte qui accepte notre clé. Rien n'est enregistré, ni accepté « à la première vue ».
    pub fn essayer(&self, dossier_client: &Path) -> Result<Duration, Erreur> {
        let identite = crate::identite::Identite::lire(dossier_client)?;
        let debut = std::time::Instant::now();
        Connexion::connecter(self, &cle_ssh(dossier_client, identite.nom())?)?.fermer();
        Ok(debut.elapsed())
    }

    pub(crate) fn texte(&self) -> String {
        format!(
            "{ENTETE_SERVEUR}\nhote: {}\nport: {}\ncompte: {}\nempreinte: {}\n",
            self.hote, self.port, self.compte, self.empreinte
        )
    }

    /// Enregistre le serveur dans le dossier du client (remplace le précédent).
    pub fn enregistrer(&self, dossier_client: &Path) -> Result<(), Erreur> {
        dossier::preparer(dossier_client)?;
        dossier::ecrire_prive(&dossier_client.join(FICHIER_SERVEUR), self.texte().as_bytes(), false)
    }

    /// Le serveur enregistré.
    pub fn lire(dossier_client: &Path) -> Result<Serveur, Erreur> {
        let f = dossier_client.join(FICHIER_SERVEUR);
        if std::fs::symlink_metadata(&f).is_err() {
            return Err(Erreur::new(
                "aucun serveur choisi : onglet Serveur de la fenêtre, ou plisur serveur choisir <hôte> <port> <compte> \
                 <empreinte SHA256:…>",
            ));
        }
        Serveur::depuis_texte(&dossier::lire(&f)?)
    }

    /// Relit le texte de `serveur.txt` ; toute autre écriture que celle de [`Serveur::enregistrer`] est refusée.
    pub(crate) fn depuis_texte(texte: &str) -> Result<Serveur, Erreur> {
        let (v, _) = champs(texte, "serveur", ENTETE_SERVEUR, &["hote", "port", "compte", "empreinte"], &[])?;
        let [hote, port, compte, empreinte] = v.as_slice() else { return Err(Erreur::new("serveur illisible")) };
        let port = port.parse().map_err(|_| Erreur::new("serveur : port illisible"))?;
        let s = Serveur::nouveau(hote, port, compte, empreinte)?;
        if s.texte() != texte {
            return Err(Erreur::new("serveur illisible"));
        }
        Ok(s)
    }
}

/// La clé SSH du client : lue, ou créée sur le poste la première fois (Ed25519, format OpenSSH, 0600 ; sous Windows,
/// protégée par DPAPI : elle ne sert qu'à Plisur, dans la session de l'utilisateur).
pub fn cle_ssh(dossier_client: &Path, nom: &str) -> Result<PrivateKey, Erreur> {
    let f = dossier_client.join(FICHIER_CLE_SSH);
    if std::fs::symlink_metadata(&f).is_ok() {
        let texte = dossier::lire_secret(&f)?;
        return PrivateKey::from_openssh(texte.as_bytes()).map_err(|_| Erreur::new("clé SSH du client illisible"));
    }
    let graine = plisur_signature::graine()?;
    let mut cle = PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&graine));
    cle.set_comment(format!("plisur {nom}"));
    let texte = cle.to_openssh(ssh_key::LineEnding::LF).map_err(|_| Erreur::new("clé SSH impossible à écrire"))?;
    dossier::preparer(dossier_client)?;
    dossier::ecrire_secret(&f, texte.as_bytes(), true)?;
    Ok(cle)
}

/// La ligne de clé publique à donner à l'administrateur (`ssh-ed25519 AAAA… plisur <nom>`).
pub fn cle_ssh_publique(cle: &PrivateKey) -> Result<String, Erreur> {
    cle.public_key().to_openssh().map_err(|_| Erreur::new("clé SSH publique impossible à écrire"))
}

/// Les seuls algorithmes proposés au serveur.
fn preferences() -> Preferred {
    Preferred {
        kex: std::borrow::Cow::Borrowed(&[
            russh::kex::MLKEM768X25519_SHA256,
            russh::kex::EXTENSION_SUPPORT_AS_CLIENT,
            russh::kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
        ]),
        key: std::borrow::Cow::Borrowed(&[russh::keys::Algorithm::Ed25519]),
        host_key_certificates: std::borrow::Cow::Borrowed(&[]),
        cipher: std::borrow::Cow::Borrowed(&[russh::cipher::AES_256_GCM]),
        mac: std::borrow::Cow::Borrowed(&[russh::mac::HMAC_SHA512_ETM, russh::mac::HMAC_SHA256_ETM]),
        compression: std::borrow::Cow::Borrowed(&[russh::compression::NONE]),
    }
}

/// Vérifie la clé d'hôte contre l'empreinte épinglée, et garde celle vue (pour le message d'erreur).
struct Verificateur {
    attendue: String,
    vue: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Verificateur {
    type Error = russh::Error;

    async fn check_server_key(&mut self, cle: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = cle else { return Ok(false) };
        let vue = key.fingerprint(HashAlg::Sha256).to_string();
        let egale = vue == self.attendue;
        if let Ok(mut v) = self.vue.lock() {
            *v = Some(vue);
        }
        Ok(egale)
    }
}

/// Traduit une erreur SSH en message qui dit quoi faire.
fn traduire(e: &russh::Error, serveur: &Serveur, vue: &Mutex<Option<String>>) -> Erreur {
    let ou = format!("{}:{}", serveur.hote, serveur.port);
    match e {
        russh::Error::UnknownKey => {
            let vue = vue.lock().ok().and_then(|v| v.clone()).unwrap_or_else(|| "un certificat".to_owned());
            Erreur::new(format!(
                "CLÉ D'HÔTE INATTENDUE sur {ou} : le serveur présente {vue}, l'empreinte épinglée est {}. Connexion \
                 arrêtée avant toute authentification, rien n'a été envoyé. Serveur réinstallé ou interception : \
                 demandez l'empreinte à l'administrateur par un autre canal (téléphone), puis choisissez de nouveau le serveur",
                serveur.empreinte
            ))
        }
        russh::Error::NoCommonAlgo { kind: russh::AlgorithmKind::Kex, .. } => Erreur::new(format!(
            "{ou} ne propose pas l'échange de clés post-quantique mlkem768x25519-sha256 : connexion refusée, rien n'a \
             été envoyé. Un serveur Plisur le propose toujours ; son administrateur le vérifie avec plisur-admin verifier"
        )),
        russh::Error::NoCommonAlgo { kind, .. } => {
            Erreur::new(format!("{ou} : aucun algorithme commun ({kind:?}) : connexion refusée, rien n'a été envoyé"))
        }
        russh::Error::IO(io) => Erreur::new(format!("connexion à {ou} impossible : {}", distant(io))),
        russh::Error::ConnectionTimeout | russh::Error::InactivityTimeout | russh::Error::Elapsed(_) => Erreur::new(
            format!("{ou} ne répond plus (délai dépassé) : réessayez ; un envoi reprend où il s'est arrêté"),
        ),
        autre => Erreur::new(format!("échange SSH avec {ou} interrompu : {}", distant(autre))),
    }
}

fn sftp_erreur(quoi: &str, e: &russh_sftp::client::error::Error) -> Erreur {
    Erreur::new(format!("{quoi} : {}", distant(e)))
}

/// Une erreur dont le texte peut venir du serveur, prête à être montrée : il ne peut ni ajouter une ligne au compte
/// rendu, au journal de l'agent ou à ce que lit une IA, ni effacer l'écran du terminal, ni s'étaler.
fn distant(e: &dyn std::fmt::Display) -> String {
    affichable(&e.to_string())
}

async fn delai<T>(f: impl std::future::Future<Output = Result<T, Erreur>>) -> Result<T, Erreur> {
    tokio::time::timeout(DELAI, f)
        .await
        .map_err(|_| Erreur::new("le serveur ne répond plus (délai dépassé) : réessayez"))?
}

/// Un fichier de `/recus`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recu {
    /// Nom donné par le serveur (identifiant aléatoire).
    pub nom: String,
    /// Taille annoncée.
    pub taille: u64,
}

/// Pourquoi un téléchargement n'a pas abouti.
enum Echec {
    /// Ce fichier seulement (taille fausse, erreur du serveur) : les suivants peuvent encore venir.
    Fichier(Erreur),
    /// Le poste n'écrit plus (disque plein, droits) : inutile d'essayer les suivants.
    Poste(Erreur),
}

/// Une connexion au serveur Plisur : SSH post-quantique, clé d'hôte épinglée, compte authentifié, SFTP ouvert.
pub struct Connexion {
    moteur: tokio::runtime::Runtime,
    ssh: client::Handle<Verificateur>,
    sftp: SftpSession,
    reste: Reste,
}

impl std::fmt::Debug for Connexion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Connexion")
    }
}

impl Connexion {
    /// Se connecte et s'authentifie. La clé d'hôte est vérifiée pendant l'échange de clés, avant l'authentification.
    pub fn connecter(serveur: &Serveur, cle: &PrivateKey) -> Result<Connexion, Erreur> {
        let moteur = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()
            .map_err(|e| Erreur::new(format!("moteur réseau impossible à démarrer : {e}")))?;
        let vue = Arc::new(Mutex::new(None));
        let verificateur = Verificateur { attendue: serveur.empreinte.clone(), vue: Arc::clone(&vue) };
        let config = Arc::new(client::Config {
            preferred: preferences(),
            inactivity_timeout: Some(DELAI),
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 4,
            nodelay: true,
            ..Default::default()
        });
        let cle = PrivateKeyWithHashAlg::new(Arc::new(cle.clone()), None);
        let reste = Reste::sans_borne();
        let (ssh, sftp) = moteur.block_on(delai(async {
            let mut ssh = client::connect(config, (serveur.hote.as_str(), serveur.port), verificateur)
                .await
                .map_err(|e| traduire(&e, serveur, &vue))?;
            let auth =
                ssh.authenticate_publickey(&serveur.compte, cle).await.map_err(|e| traduire(&e, serveur, &vue))?;
            if !auth.success() {
                return Err(Erreur::new(format!(
                    "le serveur refuse le compte « {} » avec votre clé SSH : l'administrateur doit l'enregistrer \
                     (onglet Serveur de la fenêtre, ou plisur identite exporter <dossier>)",
                    serveur.compte
                )));
            }
            let canal = ssh.channel_open_session().await.map_err(|e| traduire(&e, serveur, &vue))?;
            canal.request_subsystem(true, "sftp").await.map_err(|e| traduire(&e, serveur, &vue))?;
            let config_sftp =
                russh_sftp::client::Config { request_timeout_secs: DELAI.as_secs(), ..Default::default() };
            let flux = Bornee { flux: canal.into_stream(), reste: reste.clone() };
            let sftp = SftpSession::new_with_config(flux, config_sftp)
                .await
                .map_err(|e| sftp_erreur("SFTP refusé par le serveur", &e))?;
            Ok((ssh, sftp))
        }))?;
        Ok(Connexion { moteur, ssh, sftp, reste })
    }

    /// Dépose `contenu` dans `/plisur/<destinataire>/<nom>` (mode B : déjà chiffré). Rend la main une fois le dépôt
    /// **remis** : `fsync@openssh.com` avant la fermeture demande au serveur Plisur de le remettre au `CLOSE`, qui ne
    /// répond « OK » qu'une fois le manifeste écrit. Un morceau compté comme parti l'est donc vraiment, même si le
    /// serveur tombe juste après (sans cela, il ne serait remis qu'au dépôt suivant ou en fin de session).
    pub fn deposer(&mut self, destinataire: &str, nom: &str, contenu: &[u8]) -> Result<(), Erreur> {
        let chemin = format!("/plisur/{destinataire}/{nom}");
        let sftp = &self.sftp;
        // Pas de délai pour le dépôt entier : sur une ligne lente, 8 Mio prennent plus d'une minute (trouvé par
        // essai_reseau.sh, 3 % de pertes). Chaque requête SFTP a son délai, et une ligne morte coupe la session
        // (inactivité, keepalive).
        self.moteur.block_on(async {
            let mut f =
                delai(async { sftp.create(chemin.as_str()).await.map_err(|e| sftp_erreur(&chemin, &e)) }).await?;
            f.write_all(contenu).await.map_err(|e| Erreur::new(format!("{chemin} : {}", distant(&e))))?;
            // `flush` attend les accusés d'écriture puis envoie fsync@openssh.com (annoncé par le serveur).
            f.flush().await.map_err(|e| Erreur::new(format!("{chemin} : {}", distant(&e))))?;
            f.shutdown().await.map_err(|e| Erreur::new(format!("{chemin} n'a pas été remis : {}", distant(&e))))
        })
    }

    /// Ce qui attend dans `/recus` (fichiers ordinaires seulement).
    pub fn recus(&mut self) -> Result<Vec<Recu>, Erreur> {
        self.liste("/recus")
    }

    /// Les fichiers ordinaires d'un dossier lisible (`/recus`, `/accuses`), triés par nom.
    pub fn liste(&mut self, dossier: &str) -> Result<Vec<Recu>, Erreur> {
        let sftp = &self.sftp;
        self.reste.borner(LISTE_MAX);
        let entrees =
            self.moteur.block_on(delai(async { sftp.read_dir(dossier).await.map_err(|e| sftp_erreur(dossier, &e)) }));
        let trop = self.reste.lever();
        let entrees = entrees.map_err(|e| {
            if trop {
                Erreur::new(format!(
                    "{dossier} : liste de plus de 16 Mio, refusée ; prévenez l'administrateur du serveur"
                ))
            } else {
                e
            }
        })?;
        let mut recus: Vec<Recu> = entrees
            .filter(|e| e.file_type().is_file())
            .map(|e| Recu { nom: e.file_name(), taille: e.metadata().len() })
            .collect();
        recus.sort_by(|a, b| a.nom.cmp(&b.nom));
        Ok(recus)
    }

    /// Télécharge `/recus/<nom>` dans `cible` par blocs, sans le garder en mémoire (un dépôt peut faire des Gio) :
    /// un temporaire privé à côté (`.<nom>.telechargement`), renommé seulement s'il fait exactement `taille` octets ;
    /// plus ou moins (serveur menteur, coupure) est refusé et le temporaire effacé.
    fn telecharger_recu(&mut self, nom: &str, taille: u64, cible: &Path) -> Result<(), Echec> {
        let chemin = format!("/recus/{nom}");
        let Some(nom_cible) = cible.file_name() else {
            return Err(Echec::Fichier(Erreur::new(format!("{} : pas un fichier", cible.display()))));
        };
        let mut voisin = std::ffi::OsString::from(".");
        voisin.push(nom_cible);
        voisin.push(".telechargement");
        let temporaire = cible.with_file_name(voisin);
        let _ = std::fs::remove_file(&temporaire);
        let erreur_disque = |e: std::io::Error| Echec::Poste(Erreur::new(format!("{} : {e}", temporaire.display())));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut sortie = options.open(&temporaire).map_err(erreur_disque)?;
        let sftp = &self.sftp;
        let resultat = self.moteur.block_on(async {
            let mut f = delai(async { sftp.open(chemin.as_str()).await.map_err(|e| sftp_erreur(&chemin, &e)) })
                .await
                .map_err(Echec::Fichier)?;
            let mut lu = 0u64;
            // Un délai par lecture, pas pour le tout : un gros fichier prend le temps qu'il faut.
            let mut tampon = vec![0u8; 64 * 1024];
            loop {
                let n = delai(async {
                    f.read(&mut tampon).await.map_err(|e| Erreur::new(format!("{chemin} : {}", distant(&e))))
                })
                .await
                .map_err(Echec::Fichier)?;
                if n == 0 {
                    break;
                }
                lu = lu.saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
                if lu > taille {
                    let e = Erreur::new(format!("{chemin} : plus long que ce que le serveur a annoncé, refusé"));
                    return Err(Echec::Fichier(e));
                }
                std::io::Write::write_all(&mut sortie, tampon.get(..n).unwrap_or_default()).map_err(erreur_disque)?;
            }
            let _ = f.shutdown().await;
            if lu == taille {
                Ok(())
            } else {
                Err(Echec::Fichier(Erreur::new(format!("{nom} : taille différente de l'annonce, refusé"))))
            }
        });
        let resultat = resultat.and_then(|()| sortie.sync_all().map_err(erreur_disque));
        drop(sortie);
        match resultat {
            Ok(()) => std::fs::rename(&temporaire, cible)
                .map_err(|e| Echec::Poste(Erreur::new(format!("{} : {e}", cible.display())))),
            Err(e) => {
                let _ = std::fs::remove_file(&temporaire);
                Err(e)
            }
        }
    }

    /// Vrai si le serveur répond encore : après un échec, dit s'il vaut la peine de continuer avec le fichier suivant.
    pub(crate) fn vivante(&mut self) -> bool {
        if self.ssh.is_closed() {
            return false;
        }
        let sftp = &self.sftp;
        // Toute réponse du serveur convient, même un refus.
        let reponse = self.moteur.block_on(async { tokio::time::timeout(DELAI, sftp.metadata("/recus")).await });
        matches!(reponse, Ok(Ok(_) | Err(russh_sftp::client::error::Error::Status(_))))
    }

    /// Lit `<dossier>/<nom>` en entier ; plus que `taille_max` octets est refusé (serveur menteur).
    pub fn lire(&mut self, dossier: &str, nom: &str, taille_max: u64) -> Result<Vec<u8>, Erreur> {
        let chemin = format!("{dossier}/{nom}");
        let sftp = &self.sftp;
        self.moteur.block_on(async {
            let mut f = delai(async { sftp.open(chemin.as_str()).await.map_err(|e| sftp_erreur(&chemin, &e)) }).await?;
            let mut contenu = Vec::new();
            // Un délai par lecture, pas pour le tout : un gros fichier prend le temps qu'il faut.
            let mut tampon = vec![0u8; 64 * 1024];
            loop {
                let n = delai(async {
                    f.read(&mut tampon).await.map_err(|e| Erreur::new(format!("{chemin} : {}", distant(&e))))
                })
                .await?;
                if n == 0 {
                    break;
                }
                contenu.extend_from_slice(tampon.get(..n).unwrap_or_default());
                if u64::try_from(contenu.len()).unwrap_or(u64::MAX) > taille_max {
                    return Err(Erreur::new(format!("{chemin} : plus long que ce que le serveur a annoncé, refusé")));
                }
            }
            let _ = f.shutdown().await;
            Ok(contenu)
        })
    }

    /// Efface `/recus/<nom>` sur le serveur (un fichier reçu et ouvert).
    pub fn supprimer_recu(&mut self, nom: &str) -> Result<(), Erreur> {
        let chemin = format!("/recus/{nom}");
        let sftp = &self.sftp;
        self.moteur
            .block_on(delai(async { sftp.remove_file(chemin.as_str()).await.map_err(|e| sftp_erreur(&chemin, &e)) }))
    }

    /// Ferme proprement (les dépôts complets sont remis par le serveur à la fin de la session).
    pub fn fermer(self) {
        let Connexion { moteur, ssh, sftp, .. } = self;
        moteur.block_on(async {
            let _ = tokio::time::timeout(DELAI, sftp.close()).await;
            let _ = tokio::time::timeout(DELAI, ssh.disconnect(russh::Disconnect::ByApplication, "fin", "fr")).await;
        });
    }
}

/// Dépôt d'un envoi sur le serveur Plisur, pour le compte du destinataire sur ce serveur.
#[derive(Debug)]
pub struct DepotServeur<'a> {
    connexion: &'a mut Connexion,
    destinataire: String,
    notes: Option<std::path::PathBuf>,
}

impl DepotServeur<'_> {
    /// Dépôt vers `destinataire` (son compte sur ce serveur) par une connexion ouverte.
    pub fn new<'a>(connexion: &'a mut Connexion, destinataire: &str) -> Result<DepotServeur<'a>, Erreur> {
        verifier_compte(destinataire)?;
        Ok(DepotServeur { connexion, destinataire: destinataire.to_owned(), notes: None })
    }

    /// Garde, dans le dossier du client, l'empreinte de chaque chiffré déposé : c'est ce que citent les accusés
    /// ([`crate::accuses`]).
    pub fn noter_dans(self, dossier_client: &Path) -> Self {
        DepotServeur { notes: Some(dossier_client.to_path_buf()), ..self }
    }
}

impl Depot for DepotServeur<'_> {
    fn deposer(&mut self, nom: &str, contenu: &[u8]) -> Result<(), Erreur> {
        self.connexion.deposer(&self.destinataire, nom, contenu)?;
        if let Some(d) = &self.notes {
            use sha2::Digest as _;
            crate::accuses::noter_depot(d, nom, &crate::envoi::hex(&sha2::Sha256::digest(contenu)))?;
        }
        Ok(())
    }
}

/// Bilan d'une réception.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reception {
    /// Fichiers téléchargés cette fois.
    pub telecharges: u64,
    /// Fichiers déjà là.
    pub deja: u64,
    /// Noms sûrs listés dans `/recus` au moment de la réception.
    pub sur_le_serveur: Vec<String>,
    /// Fichiers laissés sur le serveur, et pourquoi : ils n'empêchent pas de recevoir les autres.
    pub sautes: Vec<String>,
    /// Pourquoi la réception s'est arrêtée avant la fin (liaison coupée, disque plein) ; le reste viendra la fois
    /// suivante.
    pub interrompue: Option<String>,
}

/// Longueur d'un nom de `/recus`, au plus (ceux de Plisur en font 46).
const NOM_RECU_MAX: usize = 128;

/// Un nom de `/recus` que le client peut écrire dans sa boîte : un nom sûr, ni caché ni celui d'un de ses propres
/// sous-dossiers.
fn nom_de_recu_valide(nom: &str) -> bool {
    crate::nom::nom_de_fichier_valide(nom)
        && nom.len() <= NOM_RECU_MAX
        && !nom.starts_with('.')
        && ![DOSSIER_OUVERTS, crate::ecart::DOSSIER_ECARTES].iter().any(|d| nom.eq_ignore_ascii_case(d))
}

/// Taille maximale d'un fichier reçu (mode A compris).
pub const TAILLE_MAX_RECU: u64 = 64 * 1024 * 1024 * 1024;

/// Télécharge ce qui attend dans `/recus` vers `boite` (créée s'il le faut) sans rien écraser : un nom déjà là, de la
/// même taille, n'est pas retéléchargé. Les noms viennent du serveur : seuls les noms sûrs sont écrits. Un fichier
/// fautif est sauté et signalé, les autres arrivent quand même.
pub fn recevoir(connexion: &mut Connexion, boite: &Path) -> Result<Reception, Erreur> {
    dossier::preparer(boite)?;
    let mut bilan = Reception::default();
    let recus = match connexion.recus() {
        Ok(r) => r,
        Err(e) => {
            // Ce qui est déjà dans la boîte s'ouvre quand même.
            bilan.interrompue = Some(e.to_string());
            return Ok(bilan);
        }
    };
    for recu in recus {
        if !nom_de_recu_valide(&recu.nom) || recu.taille > TAILLE_MAX_RECU {
            bilan.sautes.push(format!("nom ou taille refusés venant du serveur : {}", affichable(&recu.nom)));
            continue;
        }
        bilan.sur_le_serveur.push(recu.nom.clone());
        let cible = boite.join(&recu.nom);
        // Rangé comme ouvert, ou mis de côté par l'utilisateur : jamais retéléchargé.
        if std::fs::symlink_metadata(boite.join(DOSSIER_OUVERTS).join(&recu.nom)).is_ok()
            || std::fs::symlink_metadata(boite.join(crate::ecart::DOSSIER_ECARTES).join(&recu.nom)).is_ok()
        {
            bilan.deja = bilan.deja.saturating_add(1);
            continue;
        }
        if let Ok(m) = std::fs::symlink_metadata(&cible) {
            if m.is_file() && m.len() == recu.taille {
                bilan.deja = bilan.deja.saturating_add(1);
                continue;
            }
            bilan.sautes.push(format!("{} existe déjà avec un autre contenu : rien n'est écrasé", cible.display()));
            continue;
        }
        match connexion.telecharger_recu(&recu.nom, recu.taille, &cible) {
            Ok(()) => bilan.telecharges = bilan.telecharges.saturating_add(1),
            Err(Echec::Fichier(e)) if connexion.vivante() => bilan.sautes.push(e.to_string()),
            Err(Echec::Fichier(e) | Echec::Poste(e)) => {
                bilan.interrompue = Some(e.to_string());
                break;
            }
        }
    }
    Ok(bilan)
}

/// Ce qu'a fait [`recevoir_et_ouvrir`].
#[derive(Debug, Default)]
pub struct Releve {
    /// Le téléchargement.
    pub reception: Reception,
    /// L'ouverture.
    pub ouverture: crate::ouverture::Ouverture,
    /// Fichiers effacés sur le serveur (ouverts, cette fois ou avant).
    pub effaces: u64,
    /// Ce qui n'a pas pu être reçu, noté ou effacé, et pourquoi.
    pub avis: Vec<String>,
}

/// Sous-dossier de la boîte du poste où arrive ce qui est téléchargé.
pub const DOSSIER_BOITE: &str = "recus";

/// Une réception complète : télécharge `/recus` dans la boîte du poste, ouvre ce qui est complet dans `vers`, range ce
/// qui est ouvert, puis efface sur le serveur tout ce qui a été ouvert (cette fois, ou par une réception coupée avant
/// d'effacer), sauf avec `garder`. Une réception interrompue ([`Reception::interrompue`]) ouvre ce qui est déjà arrivé
/// et n'efface rien ; à l'appelant de la dire. Chaque étape reprend là où une coupure l'a laissée : rien n'est perdu ni
/// ouvert deux fois.
pub fn recevoir_et_ouvrir(
    connexion: &mut Connexion,
    identite: &crate::identite::Identite,
    carnet: &crate::carnet::Carnet,
    dossier_client: &Path,
    vers: &Path,
    garder: bool,
    kit: Option<&crate::kit::Kit>,
) -> Result<Releve, Erreur> {
    let boite = dossier_client.join(DOSSIER_BOITE);
    let reception = recevoir(connexion, &boite)?;
    let ouverture = crate::ouverture::ouvrir(identite, carnet, &boite, vers, kit, Origine::Serveur)?;
    ranger_ouverts(&boite, &ouverture)?;
    let note_refus = crate::ecart::noter_refus(&boite, &ouverture);
    let note = crate::historique::noter_ouverture(dossier_client, &ouverture);
    let avis = reception.sautes.iter().chain(&ouverture.avis).cloned().collect();
    let mut releve = Releve { reception, ouverture, effaces: 0, avis };
    if let Err(e) = note {
        // Les fichiers sont ouverts et rangés : l'historique de l'écran Reçus ne bloque rien.
        releve.avis.push(format!("historique des reçus pas mis à jour : {e}"));
    }
    if let Err(e) = note_refus {
        releve.avis.push(format!("refus pas notés, « plisur ecarter » ne les trouvera pas : {e}"));
    }
    if !garder && releve.reception.interrompue.is_none() {
        let (effaces, avis) = effacer_ouverts(connexion, dossier_client, &releve.reception.sur_le_serveur);
        releve.effaces = effaces;
        releve.avis.extend(avis);
    }
    Ok(releve)
}

/// Efface sur le serveur, parmi `noms` (ce que `/recus` listait), ce qui est rangé comme ouvert sur le poste : c'est la
/// confirmation de réception. Ce que l'utilisateur a mis de côté est effacé aussi, mais sa copie chiffrée reste
/// entière sur le poste : c'est une pièce. Rend le nombre d'effacés, et ce qui n'a pas pu l'être (repris à la réception
/// suivante).
pub fn effacer_ouverts(connexion: &mut Connexion, dossier_client: &Path, noms: &[String]) -> (u64, Vec<String>) {
    let ranges = dossier_client.join(DOSSIER_BOITE).join(DOSSIER_OUVERTS);
    let ecartes = dossier_client.join(DOSSIER_BOITE).join(crate::ecart::DOSSIER_ECARTES);
    let (mut effaces, mut avis) = (0u64, Vec::new());
    for nom in noms.iter().filter(|n| nom_de_recu_valide(n)) {
        let ouvert = std::fs::symlink_metadata(ranges.join(nom)).is_ok();
        if !ouvert && std::fs::symlink_metadata(ecartes.join(nom)).is_err() {
            continue;
        }
        match connexion.supprimer_recu(nom) {
            Ok(()) => {
                effaces = effaces.saturating_add(1);
                // Effacée du serveur, la copie chiffrée ne sert plus qu'à dire « déjà là » si le serveur la présentait
                // encore : un repère vide suffit, la place revient.
                let copie = ranges.join(nom);
                if ouvert && std::fs::remove_file(&copie).is_ok() {
                    let _ = std::fs::OpenOptions::new().write(true).create_new(true).open(&copie);
                }
            }
            Err(e) => {
                avis.push(format!("{nom} pas effacé sur le serveur : {e}"));
                if !connexion.vivante() {
                    break;
                }
            }
        }
    }
    (effaces, avis)
}

/// Sous-dossier de la boîte où vont les fichiers des envois ouverts : plus rouverts, plus retéléchargés.
pub const DOSSIER_OUVERTS: &str = "ouverts";

/// Range dans `<boîte>/ouverts/` les fichiers des envois ouverts, pour qu'ils ne soient ni rouverts (une seconde
/// copie) ni retéléchargés. Rien n'est écrasé.
pub fn ranger_ouverts(boite: &Path, ouverture: &crate::ouverture::Ouverture) -> Result<(), Erreur> {
    let rangement = boite.join(DOSSIER_OUVERTS);
    dossier::preparer(&rangement)?;
    for chemin in ouverture.ouverts.iter().flat_map(|o| &o.fichiers).chain(&ouverture.copies) {
        let (Some(nom), Some(parent)) = (chemin.file_name(), chemin.parent()) else { continue };
        if parent != boite {
            continue;
        }
        let cible = rangement.join(nom);
        if std::fs::symlink_metadata(&cible).is_err() {
            std::fs::rename(chemin, &cible).map_err(|e| Erreur::new(format!("{} : {e}", chemin.display())))?;
        }
    }
    if let Some(client) = boite.parent() {
        for o in &ouverture.ouverts {
            crate::ouverture::effacer_marque(client, &o.envoi);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    const EMPREINTE: &str = "SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU";

    #[test]
    fn serveur_ecrit_puis_relu() {
        let d = tempfile::tempdir().unwrap();
        let s = Serveur::nouveau("plisur.exemple.fr", 22, "alice", EMPREINTE).unwrap();
        s.enregistrer(d.path()).unwrap();
        assert_eq!(Serveur::lire(d.path()).unwrap(), s);
        let espaces = format!("SHA256:{}", " ".repeat(43));
        for (h, p, c, e) in [
            ("", 22, "alice", EMPREINTE),
            ("a b", 22, "alice", EMPREINTE),
            ("h", 0, "alice", EMPREINTE),
            ("h", 22, "Alice", EMPREINTE),
            ("h", 22, "a/b", EMPREINTE),
            ("h", 22, "alice", "MD5:00"),
            ("h", 22, "alice", "SHA256:court"),
            ("h", 22, "alice", espaces.as_str()),
        ] {
            assert!(Serveur::nouveau(h, p, c, e).is_err(), "{h} {p} {c} {e}");
        }
        assert!(Serveur::lire(&d.path().join("absent")).is_err());
    }

    #[test]
    fn cle_ssh_creee_une_fois_puis_relue() {
        let d = tempfile::tempdir().unwrap();
        let a = cle_ssh(d.path(), "alice").unwrap();
        let b = cle_ssh(d.path(), "alice").unwrap();
        assert_eq!(a.public_key(), b.public_key());
        let ligne = cle_ssh_publique(&a).unwrap();
        assert!(ligne.starts_with("ssh-ed25519 AAAA") && ligne.ends_with(" plisur alice"), "{ligne}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(d.path().join(FICHIER_CLE_SSH)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn seul_le_post_quantique_est_propose() {
        let p = preferences();
        assert_eq!(p.kex.first(), Some(&russh::kex::MLKEM768X25519_SHA256));
        assert!(p.kex.iter().skip(1).all(|k| {
            let n: &str = k.as_ref();
            n.starts_with("ext-info") || n.starts_with("kex-strict")
        }));
        assert_eq!(p.key.as_ref(), &[russh::keys::Algorithm::Ed25519]);
        assert!(compte_valide("bob") && !compte_valide("Bob") && !compte_valide("../x") && !compte_valide("b"));
    }
}
