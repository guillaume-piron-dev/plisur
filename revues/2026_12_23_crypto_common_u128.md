# crypto-common 0.2.2 : `SerializableState` de `[u128; N]` (23/12/2026)

> Trouvé en relisant `crypto-common` pour `cargo-vet` (#16). Relecture faite par Claude, agent d'IA, pour le projet
> Plisur.

## Le constat

`crypto-common` 0.2.2, `src/hazmat.rs`, ligne 165 : la macro `impl_serializable_state_u128_array` appelle
`impl_serializable_state_type_array!(u128, U8, $n)`, soit 8 octets par élément, alors qu'un `u128` en fait 16 (la
ligne 83 donne bien `U16` pour un `u128` seul). Conséquence : `serialize()` d'un `[u128; N]` panique
(`copy_from_slice` de 16 octets dans un morceau de 8), et `deserialize()` aussi (`try_into` de 8 octets vers
`[u8; 16]`). Une panique, pas un comportement indéfini, dans une API marquée « hazmat ».

## Ce que ça change pour Plisur

Rien : Plisur n'utilise pas `SerializableState`. `crypto-common` reste en exemption pour l'instant (le reste de
`lib.rs` est à relire).

## Déjà corrigé en amont

Vérifié le 23/12 à 17 h 40, avant d'ouvrir un ticket (Guillaume l'avait accordé à 17 h 35) : `RustCrypto/traits` l'a
corrigé par [#2471](https://github.com/RustCrypto/traits/pull/2471), fusionnée le 03/07/2026, mais la dernière
version publiée de `crypto-common` reste la 0.2.2 (19/05/2026). Aucun ticket en double ouvert. À suivre : passer à
la version suivante quand elle sortira.
