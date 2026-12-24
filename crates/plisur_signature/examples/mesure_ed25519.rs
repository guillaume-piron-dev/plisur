//! Mesure du temps d'une vérification stricte d'Ed25519, jamais livré (#16).
//!
//! Sert à comparer les moteurs de `curve25519-dalek` : construit une fois tel quel (moteur choisi à l'exécution,
//! AVX2 sur une machine qui l'a), une fois avec `--cfg curve25519_dalek_backend="serial"` (moteur série seul, sans le
//! code vectoriel ni ses `unsafe`). Voir `revues/2026_12_23_curve25519_dalek.md`.
//!
//! `cargo run --release --locked -p plisur_signature --example mesure_ed25519 [vérifications, 20 000 par défaut]`

use ed25519_dalek::{Signer, SigningKey};
use std::error::Error;
use std::hint::black_box;
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let n: u32 = match std::env::args().nth(1) {
        Some(texte) => texte.parse()?,
        None => 20_000,
    };
    let cle = SigningKey::from_bytes(&[7u8; 32]);
    let publique = cle.verifying_key();
    let message = b"Plisur : mesure de la verification stricte d'Ed25519";
    let signature = cle.sign(message);
    // mise en train : caches et fréquence du processeur
    for _ in 0..1_000 {
        publique.verify_strict(black_box(message), black_box(&signature))?;
    }
    let debut = Instant::now();
    for _ in 0..n {
        publique.verify_strict(black_box(message), black_box(&signature))?;
    }
    let duree = debut.elapsed();
    let par_verification = duree.as_secs_f64() * 1e6 / f64::from(n.max(1));
    println!("{n} vérifications strictes en {duree:.3?} : {par_verification:.1} µs chacune");
    Ok(())
}
