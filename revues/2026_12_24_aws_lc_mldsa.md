# Relecture : ML-DSA-65 par aws-lc-rs 1.20.0, tel que Plisur l'appelle (24/12/2026)

Relecture sans attestation : rien n'est écrit dans `supply-chain/audits.toml` (décision du 23/12). `aws-lc-rs` et
`aws-lc-sys` restent en exemption. Le code C d'AWS-LC (ML-DSA, NTT, assembleur s2n-bignum) n'est pas relu ici :
seule l'enveloppe Rust et la façon dont Plisur s'en sert.

## Périmètre

`plisur_signature` est la seule caisse de Plisur qui touche à ML-DSA (la partie post-quantique de la signature
hybride, doc 05). Elle appelle :

- `PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, graine)` : la clé, tirée d'une graine de 32 octets ;
- `PqdsaKeyPair::sign(message, &mut signature)` ;
- `UnparsedPublicKey::new(&ML_DSA_65, publique).verify(message, signature)`.

`russh` prend aussi aws-lc-rs (échange de clés ML-KEM et AES-GCM du transport SSH) : hors de cette relecture.

## Constats

| Point | Constat |
|---|---|
| Graine | `from_seed` exige exactement la taille de graine de l'algorithme (32 octets) : plus court, plus long, refusé. La clé est relue (`validate_pqdsa_evp_key`) avant usage. |
| Contexte | `sign` et `verify` passent un contexte vide : ML-DSA « pur » de FIPS 204, comme le dit `plisur_signature`. La séparation de domaine est dans le message de Plisur. |
| Clé publique | `parse_pqdsa_public_key` essaie la forme DER (SubjectPublicKeyInfo), puis la forme brute, et vérifie que la clé est bien du jeu ML-DSA-65. Plisur exige 1 952 octets avant d'appeler : seule la forme brute passe, une même clé n'a donc qu'une écriture. |
| Signature | 3 309 octets attendus ; l'essai existant vérifie qu'une signature vide, d'une autre clé ou d'un autre message est refusée. |
| Signature non déterministe | Non vérifié : FIPS 204 recommande la variante avec aléa ; sans effet sur la sécurité de la vérification. |
| Mode FIPS | Compilé hors mode FIPS (`aws-lc-sys`, pas `aws-lc-fips-sys`) : même code que le module validé, sans en être une validation, comme le dit déjà la documentation de la caisse. |

## Ce qui manquait : un vecteur connu

Les essais de `plisur_signature` vérifient l'aller-retour (signer puis vérifier), pas la conformité à la norme : une
mise en œuvre qui lirait la graine autrement signerait et vérifierait quand même, mais ses clés ne seraient celles
d'aucune autre mise en œuvre de FIPS 204.

Ajouté le 24/12 à 1 h 50 sur la branche `essai_vidages`, **passé** dans la chaîne 117 (7 h 01) et fusionné
dans `main` (188beaa) : trois vecteurs du NIST
(usnistgov/ACVP-Server, commit c719d09ba78c, `ML-DSA-keyGen-FIPS204/internalProjection.json`, ML-DSA-65,
tcId 26 à 28). La graine doit donner la clé publique du NIST, comparée par son SHA-256.

Les vecteurs de vérification du NIST (`ML-DSA-sigVer-FIPS204`, groupe 3, ML-DSA-65 « pur ») ont tous un contexte non
vide, sauf un cas qui doit échouer (tcId 40). Les essayer demanderait `verify_with_context`, qu'aws-lc-rs ne donne
qu'avec sa fonction `unstable` : pas ajouté.
