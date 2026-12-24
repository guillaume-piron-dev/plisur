//! Outil du banc d'intégration (workflow « Banc »), jamais livré :
//!
//! - `age_essai cle <identite> <destinataire>` crée une identité age post-quantique d'essai ;
//! - `age_essai dechiffrer <identite> <fichier>` écrit le clair sur la sortie standard ;
//! - `age_essai chiffrer <destinataire> <entree> <sortie>` chiffre comme le client Plisur (mode B, post-quantique) ;
//! - `age_essai chiffrer-sans-pq <entree> <sortie>` chiffre avec une phrase de passe (scrypt) : un vrai fichier age,
//!   mais sans destinataire post-quantique (doit être refusé en mode B ; la fonction `legacy` d'age, qui donnerait
//!   X25519, reste désactivée pour ne pas entrer dans les binaires livrés).

use age::secrecy::ExposeSecret;
use std::error::Error;
use std::io::{Read, Write};
use std::str::FromStr;

fn chiffrer(destinataire: &dyn age::Recipient, entree: &str, sortie: &str) -> Result<(), Box<dyn Error>> {
    let e = age::Encryptor::with_recipients(std::iter::once(destinataire))?;
    let mut w = e.wrap_output(std::fs::File::create(sortie)?)?;
    w.write_all(&std::fs::read(entree)?)?;
    w.finish()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [action, identite, destinataire] if action == "cle" => {
            let id = age::pq::Identity::generate();
            std::fs::write(identite, format!("{}\n", id.to_string().expose_secret()))?;
            std::fs::write(destinataire, format!("{}\n", id.to_public()))?;
        }
        [action, identite, fichier] if action == "dechiffrer" => {
            let texte = std::fs::read_to_string(identite)?;
            let id = age::pq::Identity::from_str(texte.trim()).map_err(|e| e.to_string())?;
            let octets = std::fs::read(fichier)?;
            let d = age::Decryptor::new(octets.as_slice())?;
            let mut lecteur = d.decrypt(std::iter::once(&id as &dyn age::Identity))?;
            let mut clair = Vec::new();
            lecteur.read_to_end(&mut clair)?;
            std::io::stdout().write_all(&clair)?;
        }
        [action, destinataire, entree, sortie] if action == "chiffrer" => {
            let texte = std::fs::read_to_string(destinataire)?;
            let r = age::pq::Recipient::from_str(texte.trim()).map_err(|e| e.to_string())?;
            chiffrer(&r, entree, sortie)?;
        }
        [action, entree, sortie] if action == "chiffrer-sans-pq" => {
            let r = age::scrypt::Recipient::new(age::secrecy::SecretString::from("phrase d'essai du banc".to_owned()));
            chiffrer(&r, entree, sortie)?;
        }
        _ => {
            return Err("usage : age_essai cle <identite> <destinataire> | dechiffrer <identite> <fichier> \
                        | chiffrer <destinataire> <entree> <sortie> | chiffrer-sans-pq <entree> <sortie>"
                .into());
        }
    }
    Ok(())
}
