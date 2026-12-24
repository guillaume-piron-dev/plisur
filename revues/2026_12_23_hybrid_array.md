# hybrid-array 0.4.16 : vérification de la table des tailles (23/12/2026)

> Note de relecture de Claude, agent d'IA, pour le projet Plisur (#16). **Ce n'est pas une attestation cargo-vet** :
> hybrid-array reste en exemption dans `supply-chain/config.toml` (critère `safe-to-deploy`). Les attestations
> écrites par l'agent sont suspendues depuis le 23/12 au soir (`docs/decisions.md`) ; ce qui est vérifié est consigné
> ici, et la question est reprise avec Guillaume lors de la relecture finale.

## Pourquoi cette table

Les conversions de pointeurs de hybrid-array entre `Array<T, U>` et `[T; N]` reposent sur une égalité : pour chaque
type taille `UN`, `<UN as Unsigned>::USIZE` vaut la longueur `N` du tableau que `src/sizes.rs` lui associe (commentaire
`SAFETY` de la macro `impl_array_sizes!`). Une seule paire fausse rendrait ces conversions fausses.

## Ce qui a été fait

- Fichier vérifié : `src/sizes.rs` de hybrid-array 0.4.16, pris dans le cache de cargo (1 255 lignes, SHA-256
  `84c80a16a1fa2671b6e13e95650b04f68511c6bf3545dc1099b5479c9397dbc6`).
- `revues/outils/verification_hybrid_array_tailles.py` contrôle :
  - pour chacune des 823 paires `N => UN`, que le nom du type porte la valeur `N`, et qu'aucune longueur n'est déclarée
    deux fois ;
  - pour chacun des 270 types définis sur place par `uint!(bits)`, la valeur recalculée à partir des bits (poids faible
    en tête) ;
  - la définition de `uint!` elle-même : une règle pour le bit 0, une pour le bit 1, et le cas de base `UTerm`.
- Résultat : aucun écart.
- Le script voit les trois fautes introduites dans une copie par `revues/outils/mutations_hybrid_array_tailles.sh` :
  une paire fausse (1 écart), un bit faux dans un `uint!` (2 écarts), la règle du bit 1 de `uint!` faussée (1 écart).

## Limites

- Pour les types repris de typenum, et non définis par `uint!` dans ce fichier, le script s'en remet au nom : la
  valeur de `typenum::U…` n'est pas revérifiée ici.
- Le crate vérifie déjà la même égalité : sa macro écrit un test pour chaque paire. Ce script en est une seconde
  vérification, qui ne dépend pas de la compilation du crate.
- Les autres fichiers du crate (`lib.rs`, `flatten.rs`, `from_fn.rs`, `iter.rs`, `serde.rs`, `traits.rs`), donc les
  blocs `unsafe` eux-mêmes, n'ont pas été relus pour cette note : voir la section suivante (24/12).

## Blocs `unsafe` (24/12, 5 h 47, lecture sans compiler)

43 lignes contiennent `unsafe` : `lib.rs` (32, dont la documentation), `from_fn.rs` (5), `flatten.rs` (3), `sizes.rs`
(2) et `traits.rs` (1). Dans `traits.rs` et `sizes.rs`, ce sont le trait `ArraySize` (`unsafe trait`) et ses
implémentations, qui portent la propriété 2 ci-dessous. Le reste repose sur deux propriétés :

1. `Array<T, U>` est `#[repr(transparent)]` autour de `U::ArrayType<T>` ;
2. pour chaque taille, `U::ArrayType<T>` est `[T; U::USIZE]` : c'est ce que le script de la section précédente
   vérifie pour les 823 paires et les 270 `uint!`.

| Groupe | Ce que fait le code | Lu |
|---|---|---|
| Vues (`as_slice`, `slice_as_array`, `cast_from_core`, `TryFrom<&[T]>`…) | Changent le type d'une référence entre `Array<T, U>`, `[T; N]` et `[T]` ; la longueur est vérifiée avant (`check_slice_length` compare à `U::USIZE`) | Juste si 1 et 2 tiennent |
| Découpes (`split`, `split_ref`, `split_ref_mut`, `slice_as_chunks`, `Unflatten`) | Lisent ou empruntent des morceaux à des décalages calculés par typenum (`Diff<U, N>`, `Quot<N, M>` avec un reste nul exigé) ; `ManuallyDrop` évite la double destruction | Juste si l'arithmétique de typenum est exacte |
| Construction (`uninit`, `concat`, `from_fn`) | Tableau de `MaybeUninit` (idiome sûr), rempli élément par élément ; `from_fn` a un gardien qui détruit ce qui a été écrit si le générateur panique | Conforme à l'idiome de la bibliothèque standard |
| `Send`, `Sync`, `Pod`, `Zeroable` | Mêmes conditions que pour `[T; N]` | Juste si 1 et 2 tiennent |

Un point fin : `split_ref` avec `N = U` crée une référence à un tableau vide juste après la fin. C'est permis, mais
c'est le genre de cas que Miri vérifie mieux qu'une lecture.

## Sous Miri (24/12/2026)

Les essais du crate lui-même (hybrid-array 0.4.16, copié du registre hors de tout espace de travail, sources
d'empreinte `f7f58204…`) ont tourné sous Miri, chaîne `nightly-2026-12-14`, avec `-Zmiri-strict-provenance`. La chaîne
118 avait échoué avant de lancer quoi que ce soit (`--offline` sans les dépendances de développement du crate) ; la 121
les télécharge d'abord (`cargo fetch`), puis tourne hors ligne. Résultat :

| Fonctions | Essais | Doc-tests | Comportement indéfini signalé |
|---|---|---|---|
| par défaut | 52 et 0 | 6 | aucun |
| toutes (`--all-features` : `serde`, `zeroize`, `subtle`, `bytemuck`, `arbitrary`…) | 61 et 2 | 6 | aucun |

Miri n'a rien trouvé, ni sur les vues, ni sur les découpes (`split_ref` compris), ni sur la construction. Ce n'est pas
une preuve : Miri ne voit que les chemins que les essais du crate parcourent. Avec la lecture ci-dessus, cela suffit
pour ce que Plisur en utilise (des tableaux de taille fixe passés aux primitives de RustCrypto).

