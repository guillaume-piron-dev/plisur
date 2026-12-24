//! Lecteurs du client nés le 22/12 : aucune entrée ne doit les faire paniquer, et
//! toute entrée acceptée doit être dans sa seule écriture (voir `plisur_client::pour_le_fuzzing`). Le premier octet
//! choisit le lecteur ; le reste est l'entrée.
#![no_main]

use plisur_client::pour_le_fuzzing as f;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|donnees: &[u8]| {
    let Some((&choix, reste)) = donnees.split_first() else { return };
    // L'en-tête de morceau se lit octet par octet : il reçoit les octets bruts, UTF-8 ou non.
    if choix % 11 == 0 {
        f::entete(reste);
        return;
    }
    let Ok(texte) = std::str::from_utf8(reste) else { return };
    match choix % 11 {
        1 => f::manifeste(texte),
        2 => f::manifeste_serveur(texte),
        3 => f::carte(texte),
        4 => f::kit(texte),
        5 => f::etat_envoi(texte),
        6 => f::serveur(texte),
        7 => f::ligne_historique(texte),
        8 => f::historique(texte),
        9 => f::secret(texte),
        _ => f::nom_de_fichier(texte),
    }
});
