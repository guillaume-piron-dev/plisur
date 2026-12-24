//! Ce que le serveur annonce à n'importe qui, vu de l'extérieur (sonde externe, EXG-27, doc 10 § 5) : sa version et
//! les algorithmes de son premier message SSH (`SSH_MSG_KEXINIT`, RFC 4253 § 7.1), lus avant tout échange de clés et
//! comparés à ce que `plisur-admin ssh generer` règle. Aucun secret ni aucune authentification : c'est exactement ce
//! qu'un attaquant voit, et une configuration d'OpenSSH qui dérive (paquet mis à jour, fichier retouché à la main) s'y
//! lit d'abord.
//!
//! Tout ce qui arrive du réseau est lu au plus juste : lignes d'au plus 255 octets, au plus 32 lignes avant la version,
//! paquet d'au plus 35 000 octets (RFC 4253 § 6.1), chaque liste bornée par le paquet.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::Erreur;

/// Échanges de clés que Plisur accepte : post-quantiques seulement (doc 05). `mlkem768x25519-sha256` doit y être.
pub const ECHANGES_ACCEPTES: [&str; 3] =
    ["mlkem768x25519-sha256", "sntrup761x25519-sha512", "sntrup761x25519-sha512@openssh.com"];
/// Clés d'hôte que Plisur accepte.
pub const CLES_D_HOTE_ACCEPTEES: [&str; 1] = ["ssh-ed25519"];
/// Chiffrements que Plisur accepte (authentifiés, AEAD) : avec eux, les algorithmes d'intégrité ne servent jamais.
pub const CHIFFREMENTS_ACCEPTES: [&str; 2] = ["chacha20-poly1305@openssh.com", "aes256-gcm@openssh.com"];
/// Annonce de l'échange « strict » d'OpenSSH, contre l'attaque Terrapin (CVE-2023-48795).
const ECHANGE_STRICT: &str = "kex-strict-s-v00@openssh.com";
const LIGNES_AVANT_VERSION: usize = 32;
const TAILLE_MAX_LIGNE: u64 = 255;
const TAILLE_MAX_PAQUET: u32 = 35_000;
const SSH_MSG_KEXINIT: u8 = 20;
const DELAI: Duration = Duration::from_secs(20);

/// Ce que le serveur annonce avant tout échange de clés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annonce {
    /// Ligne de version, sans le retour à la ligne (« SSH-2.0-OpenSSH_10.0p2 Debian-7 »).
    pub version: String,
    /// Échanges de clés, dans l'ordre du serveur.
    pub echanges: Vec<String>,
    /// Types de clé d'hôte.
    pub cles_d_hote: Vec<String>,
    /// Chiffrements, du client vers le serveur.
    pub chiffrements_aller: Vec<String>,
    /// Chiffrements, du serveur vers le client.
    pub chiffrements_retour: Vec<String>,
    /// Algorithmes d'intégrité, dans les deux sens (sans effet avec des chiffrements authentifiés).
    pub integrite: Vec<String>,
    /// Compressions, dans les deux sens.
    pub compression: Vec<String>,
}

/// Gravité d'un constat de l'audit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Niveau {
    /// Conforme.
    Ok,
    /// À savoir, sans danger.
    Info,
    /// Hors de ce que Plisur règle : à corriger sur le serveur.
    Alerte,
}

/// Lit la ligne de version du serveur (RFC 4253 § 4.2) ; les lignes qui la précèdent sont ignorées, en nombre borné.
pub fn lire_version(entree: &mut impl BufRead) -> Result<String, String> {
    for _ in 0..LIGNES_AVANT_VERSION {
        let mut ligne = Vec::new();
        let n = entree.by_ref().take(TAILLE_MAX_LIGNE).read_until(b'\n', &mut ligne).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("le serveur a fermé la connexion avant d'annoncer sa version".to_owned());
        }
        if ligne.last() != Some(&b'\n') {
            return Err("ligne de plus de 255 octets avant la version".to_owned());
        }
        let texte = String::from_utf8_lossy(&ligne).trim_end_matches(['\r', '\n']).to_owned();
        if texte.starts_with("SSH-") {
            if !texte.starts_with("SSH-2.0-") {
                return Err(format!("version de protocole refusée : {texte}"));
            }
            if texte.chars().any(char::is_control) {
                return Err("caractère de contrôle dans la version".to_owned());
            }
            return Ok(texte);
        }
    }
    Err(format!("aucune version SSH dans les {LIGNES_AVANT_VERSION} premières lignes"))
}

/// Lit un paquet SSH non chiffré (RFC 4253 § 6) et rend sa charge utile.
pub fn lire_paquet(entree: &mut impl Read) -> Result<Vec<u8>, String> {
    let mut longueur = [0u8; 4];
    entree.read_exact(&mut longueur).map_err(|e| format!("paquet : {e}"))?;
    let longueur = u32::from_be_bytes(longueur);
    if !(5..=TAILLE_MAX_PAQUET).contains(&longueur) {
        return Err(format!("paquet de {longueur} octets refusé (de 5 à {TAILLE_MAX_PAQUET})"));
    }
    let mut paquet = vec![0u8; usize::try_from(longueur).map_err(|e| e.to_string())?];
    entree.read_exact(&mut paquet).map_err(|e| format!("paquet : {e}"))?;
    let (remplissage, reste) = paquet.split_first().ok_or("paquet vide")?;
    let utile = reste
        .len()
        .checked_sub(usize::from(*remplissage))
        .filter(|n| *n > 0)
        .ok_or("remplissage plus long que le paquet")?;
    reste.get(..utile).map(<[u8]>::to_vec).ok_or_else(|| "paquet tronqué".to_owned())
}

/// Lit une liste de noms (RFC 4251 § 5) à partir de `pos`, et avance `pos`.
fn liste(donnees: &[u8], pos: &mut usize) -> Result<Vec<String>, String> {
    let fin_longueur = pos.checked_add(4).ok_or("liste hors du paquet")?;
    let longueur = donnees.get(*pos..fin_longueur).ok_or("liste hors du paquet")?;
    let longueur = u32::from_be_bytes(longueur.try_into().map_err(|_| "liste hors du paquet")?);
    let fin =
        fin_longueur.checked_add(usize::try_from(longueur).map_err(|e| e.to_string())?).ok_or("liste trop longue")?;
    let octets = donnees.get(fin_longueur..fin).ok_or("liste plus longue que le paquet")?;
    *pos = fin;
    if octets.is_empty() {
        return Ok(Vec::new());
    }
    let texte = std::str::from_utf8(octets).map_err(|_| "liste de noms qui n'est pas en ASCII")?;
    if !texte.bytes().all(|o| o.is_ascii_graphic()) {
        return Err("liste de noms avec des caractères interdits".to_owned());
    }
    texte
        .split(',')
        .map(|n| if n.is_empty() { Err("nom vide dans une liste".to_owned()) } else { Ok(n.to_owned()) })
        .collect()
}

/// Lit la charge utile d'un `SSH_MSG_KEXINIT` (RFC 4253 § 7.1).
pub fn lire_kexinit(charge: &[u8]) -> Result<Annonce, String> {
    if charge.first() != Some(&SSH_MSG_KEXINIT) {
        return Err(format!("premier message du serveur de type {:?}, KEXINIT (20) attendu", charge.first()));
    }
    // Type (1 octet) et témoin aléatoire (16 octets).
    let mut pos = 17;
    let mut listes = Vec::with_capacity(10);
    for _ in 0..10 {
        listes.push(liste(charge, &mut pos)?);
    }
    let fin = pos.checked_add(5).ok_or("KEXINIT tronqué")?;
    if charge.get(pos..fin).is_none() {
        return Err("KEXINIT tronqué après les listes".to_owned());
    }
    let mut l = listes.into_iter();
    let mut suivante = || l.next().unwrap_or_default();
    let echanges = suivante();
    let cles_d_hote = suivante();
    let chiffrements_aller = suivante();
    let chiffrements_retour = suivante();
    let mut integrite = suivante();
    for n in suivante() {
        if !integrite.contains(&n) {
            integrite.push(n);
        }
    }
    let mut compression = suivante();
    for n in suivante() {
        if !compression.contains(&n) {
            compression.push(n);
        }
    }
    Ok(Annonce {
        version: String::new(),
        echanges,
        cles_d_hote,
        chiffrements_aller,
        chiffrements_retour,
        integrite,
        compression,
    })
}

/// Version d'OpenSSH annoncée (« SSH-2.0-OpenSSH_10.0p2 … » → (10, 0)), s'il s'agit d'OpenSSH.
fn version_openssh(version: &str) -> Option<(u32, u32)> {
    let v = version.strip_prefix("SSH-2.0-OpenSSH_")?;
    let mut parties = v.split(|c: char| !c.is_ascii_digit());
    let majeure = parties.next()?.parse().ok()?;
    let mineure = parties.next()?.parse().ok()?;
    Some((majeure, mineure))
}

/// Juge l'annonce au regard de ce que Plisur règle ; une seule alerte suffit à dire que le serveur a dérivé.
pub fn juger(a: &Annonce) -> Vec<(Niveau, String)> {
    let mut c = Vec::new();
    match version_openssh(&a.version) {
        Some((m, n)) if m < 10 => {
            c.push((Niveau::Alerte, format!("{} : OpenSSH {m}.{n}, Plisur exige 10.0 au moins (doc 04)", a.version)));
        }
        Some(_) => c.push((Niveau::Ok, format!("version : {}", a.version))),
        None => c.push((Niveau::Info, format!("version : {} (pas OpenSSH)", a.version))),
    }
    let pseudo = |n: &str| n.starts_with("ext-info-") || n.starts_with("kex-strict-");
    let hors: Vec<&str> =
        a.echanges.iter().map(String::as_str).filter(|n| !pseudo(n) && !ECHANGES_ACCEPTES.contains(n)).collect();
    let avant = c.len();
    if !hors.is_empty() {
        c.push((Niveau::Alerte, format!("échange de clés sans post-quantique annoncé : {}", hors.join(", "))));
    }
    if !a.echanges.iter().any(|n| n == "mlkem768x25519-sha256") {
        c.push((
            Niveau::Alerte,
            "mlkem768x25519-sha256 absent : le client Plisur ne pourra pas se connecter".to_owned(),
        ));
    }
    if !a.echanges.iter().any(|n| n == ECHANGE_STRICT) {
        c.push((Niveau::Alerte, "échange « strict » absent : exposé à Terrapin (CVE-2023-48795)".to_owned()));
    }
    if c.len() == avant {
        let vrais: Vec<&str> = a.echanges.iter().map(String::as_str).filter(|n| !pseudo(n)).collect();
        c.push((
            Niveau::Ok,
            format!("échanges de clés : {} (post-quantiques seulement, échange strict)", vrais.join(", ")),
        ));
    }
    let cles_hors: Vec<&str> =
        a.cles_d_hote.iter().map(String::as_str).filter(|n| !CLES_D_HOTE_ACCEPTEES.contains(n)).collect();
    if !cles_hors.is_empty() || a.cles_d_hote.is_empty() {
        c.push((
            Niveau::Alerte,
            format!("clés d'hôte annoncées : {} (ssh-ed25519 seulement)", a.cles_d_hote.join(", ")),
        ));
    } else {
        c.push((Niveau::Ok, "clé d'hôte : ssh-ed25519".to_owned()));
    }
    let mut chiffrements_hors: Vec<&str> = a
        .chiffrements_aller
        .iter()
        .chain(&a.chiffrements_retour)
        .map(String::as_str)
        .filter(|n| !CHIFFREMENTS_ACCEPTES.contains(n))
        .collect();
    chiffrements_hors.sort_unstable();
    chiffrements_hors.dedup();
    if !chiffrements_hors.is_empty() || a.chiffrements_aller.is_empty() || a.chiffrements_retour.is_empty() {
        c.push((Niveau::Alerte, format!("chiffrements hors de la liste de Plisur : {}", chiffrements_hors.join(", "))));
    } else {
        c.push((Niveau::Ok, format!("chiffrements : {} (authentifiés)", a.chiffrements_aller.join(", "))));
        if !a.integrite.is_empty() {
            c.push((
                Niveau::Info,
                format!(
                    "algorithmes d'intégrité annoncés ({}) : jamais employés avec des chiffrements authentifiés",
                    a.integrite.join(", ")
                ),
            ));
        }
    }
    let compressions: Vec<&str> =
        a.compression.iter().map(String::as_str).filter(|n| *n != "none" && *n != "zlib@openssh.com").collect();
    if !compressions.is_empty() {
        c.push((Niveau::Info, format!("compression inhabituelle : {}", compressions.join(", "))));
    }
    c
}

/// Lit l'annonce du serveur `hote:port`, puis ferme la connexion sans rien échanger d'autre.
pub fn auditer(hote: &str, port: u16) -> Result<Annonce, Erreur> {
    let ou = format!("{hote}:{port}");
    let adresse = ou
        .to_socket_addrs()
        .map_err(|e| Erreur::new(format!("{ou} : adresse introuvable ({e})")))?
        .next()
        .ok_or_else(|| Erreur::new(format!("{ou} : adresse introuvable")))?;
    let mut flux = TcpStream::connect_timeout(&adresse, DELAI).map_err(|e| Erreur::new(format!("{ou} : {e}")))?;
    let _ = flux.set_read_timeout(Some(DELAI));
    let _ = flux.set_write_timeout(Some(DELAI));
    flux.write_all(b"SSH-2.0-plisur_sonde\r\n").map_err(|e| Erreur::new(format!("{ou} : {e}")))?;
    let mut lecteur = BufReader::new(flux);
    let version = lire_version(&mut lecteur).map_err(|e| Erreur::new(format!("{ou} : {e}")))?;
    let charge = lire_paquet(&mut lecteur).map_err(|e| Erreur::new(format!("{ou} : {e}")))?;
    let mut annonce = lire_kexinit(&charge).map_err(|e| Erreur::new(format!("{ou} : {e}")))?;
    annonce.version = version;
    Ok(annonce)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]
    use super::*;

    fn kexinit(listes: [&str; 10]) -> Vec<u8> {
        let mut p = vec![SSH_MSG_KEXINIT];
        p.extend_from_slice(&[7u8; 16]);
        for l in listes {
            p.extend_from_slice(&u32::try_from(l.len()).unwrap().to_be_bytes());
            p.extend_from_slice(l.as_bytes());
        }
        p.push(0);
        p.extend_from_slice(&[0, 0, 0, 0]);
        p
    }

    fn emballer(charge: &[u8]) -> Vec<u8> {
        let remplissage = 8 - ((charge.len() + 5) % 8) + 8;
        let longueur = u32::try_from(1 + charge.len() + remplissage).unwrap();
        let mut p = longueur.to_be_bytes().to_vec();
        p.push(u8::try_from(remplissage).unwrap());
        p.extend_from_slice(charge);
        p.extend(std::iter::repeat_n(0u8, remplissage));
        p
    }

    const PLISUR: [&str; 10] = [
        "mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com,ext-info-s,kex-strict-s-v00@openssh.com",
        "ssh-ed25519",
        "chacha20-poly1305@openssh.com,aes256-gcm@openssh.com",
        "chacha20-poly1305@openssh.com,aes256-gcm@openssh.com",
        "umac-128-etm@openssh.com,hmac-sha2-256-etm@openssh.com",
        "umac-128-etm@openssh.com,hmac-sha2-256-etm@openssh.com",
        "none,zlib@openssh.com",
        "none,zlib@openssh.com",
        "",
        "",
    ];

    fn alertes(a: &Annonce) -> Vec<String> {
        juger(a).into_iter().filter(|(n, _)| *n == Niveau::Alerte).map(|(_, t)| t).collect()
    }

    #[test]
    fn serveur_plisur_conforme() {
        let mut flux = b"SSH-2.0-OpenSSH_10.0p2 Debian-7\r\n".to_vec();
        flux.extend(emballer(&kexinit(PLISUR)));
        let mut lecteur = std::io::Cursor::new(flux);
        let version = lire_version(&mut lecteur).unwrap();
        let mut a = lire_kexinit(&lire_paquet(&mut lecteur).unwrap()).unwrap();
        a.version = version;
        assert_eq!(a.cles_d_hote, ["ssh-ed25519"]);
        assert_eq!(a.integrite.len(), 2);
        assert!(alertes(&a).is_empty(), "{:?}", juger(&a));
    }

    #[test]
    fn derives_vues() {
        let mut l = PLISUR;
        l[0] = "mlkem768x25519-sha256,curve25519-sha256,ext-info-s";
        l[1] = "ssh-ed25519,rsa-sha2-512";
        l[3] = "chacha20-poly1305@openssh.com,aes128-ctr";
        let mut a = lire_kexinit(&kexinit(l)).unwrap();
        a.version = "SSH-2.0-OpenSSH_9.6p1".to_owned();
        let t = alertes(&a).join(" | ");
        for attendu in ["OpenSSH 9.6", "curve25519-sha256", "Terrapin", "rsa-sha2-512", "aes128-ctr"] {
            assert!(t.contains(attendu), "{attendu} manque : {t}");
        }
    }

    #[test]
    fn lignes_et_paquets_abimes_refuses() {
        assert!(lire_version(&mut std::io::Cursor::new(b"SSH-1.5-vieux\r\n".to_vec())).is_err());
        assert!(lire_version(&mut std::io::Cursor::new(vec![b'a'; 400])).is_err());
        assert!(lire_version(&mut std::io::Cursor::new(b"bonjour\r\n".repeat(40))).is_err());
        assert!(lire_version(&mut std::io::Cursor::new(b"SSH-2.0-x\x1b[31m\r\n".to_vec())).is_err());
        assert!(lire_paquet(&mut std::io::Cursor::new(vec![0, 0, 0xff, 0xff])).is_err());
        assert!(lire_paquet(&mut std::io::Cursor::new(vec![0, 0, 0, 5, 9, 1, 2, 3, 4])).is_err());
        let mut k = kexinit(PLISUR);
        k.truncate(40);
        assert!(lire_kexinit(&k).is_err());
        let mut l = PLISUR;
        l[2] = "chacha20-poly1305@openssh.com,,aes256-gcm@openssh.com";
        assert!(lire_kexinit(&kexinit(l)).is_err());
        assert!(lire_kexinit(&[21, 0, 0]).is_err());
    }
}
