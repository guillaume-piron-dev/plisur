//! EXG-08 : `plisur-sftp` ne laisse ni vidage mémoire ni lecture de sa mémoire (relecture indépendante du 23/12, F6).
//! Dans un programme d'essai à part : l'interdiction vaut pour tout le processus.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, missing_docs)]

use std::os::unix::fs::MetadataExt as _;

use rustix::process::{DumpableBehavior, Resource, dumpable_behavior, getrlimit};

#[test]
fn ni_vidage_ni_lecture_de_la_memoire() {
    plisur_serveur::enfermement::sans_vidage().unwrap();
    assert!(matches!(dumpable_behavior().unwrap(), DumpableBehavior::NotDumpable));
    let r = getrlimit(Resource::Core);
    assert_eq!((r.current, r.maximum), (Some(0), Some(0)));
    // Le plafond est à 0 : il ne remonte plus.
    assert!(
        rustix::process::setrlimit(Resource::Core, rustix::process::Rlimit { current: Some(1), maximum: Some(1) })
            .is_err()
    );
    // Relu sans rustix (revues/2026_12_24_rustix_vidages.md) : ce que le noyau dit du processus.
    let limites = std::fs::read_to_string("/proc/self/limits").unwrap();
    let coeur: Vec<&str> = limites
        .lines()
        .find(|l| l.starts_with("Max core file size"))
        .unwrap()
        .split_whitespace()
        .skip(4)
        .take(2)
        .collect();
    assert_eq!(coeur, ["0", "0"], "{limites}");
    // proc(5) : les fichiers de /proc/<pid> passent à root:root quand le processus n'est plus « dumpable ».
    assert_eq!(std::fs::metadata("/proc/self/environ").unwrap().uid(), 0);
}
