//! L'enveloppe `age` d'un fichier reçu, telle que le client l'ouvre (#2) : elle vient d'un expéditeur ou d'un serveur
//! quelconque, et age la lit avant toute vérification. Le premier octet choisit : l'entrée telle quelle, un clair
//! vraiment chiffré puis rouvert à l'identique, une vraie enveloppe altérée (qui ne s'ouvre jamais jusqu'au bout), ou
//! une entrée répétée au-delà des bornes de l'en-tête. À chaque fois : jamais de panique, un en-tête hors bornes refusé
//! avant d'appeler age, une lecture bornée. L'identité d'essai est créée une fois au lancement. Le temps se borne par
//! l'option `-timeout` de libFuzzer (`fuzz/fuzz_long.sh`). Voir `plisur_client::pour_le_fuzzing`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use plisur_client::pour_le_fuzzing as f;

fuzz_target!(|donnees: &[u8]| {
    let Some((&choix, reste)) = donnees.split_first() else { return };
    match choix % 4 {
        0 => {
            f::enveloppe(reste);
        }
        1 => f::enveloppe_valide(reste),
        2 => f::enveloppe_alteree(reste),
        _ => f::enveloppe_longue(reste),
    }
});
