//! Ce qui est né le 23/12 autour des agents IA : la session MCP de `plisur-mcp`, la
//! réponse d'une IA locale pour `plisur-agent --classer`, et l'accusé du facteur lu côté client. Le premier octet
//! choisit le lecteur ; le reste est l'entrée. Voir `plisur_client::pour_le_fuzzing`.
#![no_main]

use plisur_client::pour_le_fuzzing as f;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|donnees: &[u8]| {
    let Some((&choix, reste)) = donnees.split_first() else { return };
    match choix % 3 {
        0 => f::mcp(reste),
        1 => f::reponse_ia(reste),
        _ => {
            if let Ok(texte) = std::str::from_utf8(reste) {
                f::accuse(texte);
            }
        }
    }
});
