# Relecture : les numéros d'appels système que Plisur prend dans libc 0.2.192 (24/12/2026)

Relecture sans attestation : rien n'est écrit dans `supply-chain/audits.toml` (décision du 23/12). `libc` reste en
exemption ; le reste de la caisse (des milliers de déclarations) n'est pas relu.

## Pourquoi

Le filtre seccomp de `plisur-sftp` (`crates/plisur_serveur/src/enfermement.rs`) refuse des appels système par leur
numéro, pris dans `libc::SYS_*`. Un numéro faux dans libc ferait refuser un autre appel que celui visé, et laisserait
passer celui-ci, sans qu'aucun essai ne le voie forcément.

## Ce qui a été fait

Les 86 noms `SYS_*` que Plisur cite (`grep -rhoE 'libc::SYS_[a-z_0-9]+' crates/*/src`) comparés, architecture par
architecture, aux numéros `__NR_*` de linux-raw-sys 0.12.1, tirés à part des en-têtes du noyau
(`revues/outils/comparer_numeros_appels_systeme.py`) :

| Architecture | Résultat |
|---|---|
| x86_64 | 86 sur 86 identiques |
| aarch64 | 80 sur 80 identiques ; `fork`, `vfork`, `iopl`, `ioperm`, `modify_ldt`, `uselib` n'existent pas sur aarch64 (ni dans libc ni dans le noyau) : Plisur ne les cite que pour x86_64 (`REFUSES_ARCHITECTURE`, `#[cfg(target_arch = "x86_64")]`) |

Les valeurs `AUDIT_ARCH_*` que la garde du filtre compare au champ `arch` du noyau sont justes : `0xC000003E` pour
x86_64 (`EM_X86_64` = 62, 64 bits, petit-boutiste) et `0xC00000B7` pour aarch64 (`EM_AARCH64` = 183).

## Limite

Deux copies tirées des mêmes en-têtes du noyau pourraient partager une même erreur ; aucune n'est vue ici. Le banc
essaie déjà le filtre sur un vrai noyau (`execve` et `socket` tuent le processus).
