# Relecture : ce que Plisur appelle de rustix 1.1.6 (24/12/2026)

Relecture sans attestation : rien n'est écrit dans `supply-chain/audits.toml` (décision du 23/12). `rustix` reste en
exemption.

## Périmètre

Plisur n'appelle rustix directement qu'à un endroit : `plisur_serveur::enfermement::sans_vidage` (EXG-08), qui
interdit les vidages mémoire d'un processus de session avant qu'un dépôt passe en clair dans sa mémoire :

- `setrlimit(Resource::Core, Rlimit { current: Some(0), maximum: Some(0) })` ;
- `set_dumpable_behavior(DumpableBehavior::NotDumpable)`.

Le reste de rustix 1.1.6 arrive par d'autres caisses (async-io, zbus, calloop…) ; rustix 0.38.44 n'arrive que par
l'interface graphique sous Linux (calloop, smithay-client-toolkit, winit). Ni l'un ni l'autre n'est relu ici.

## Ce qui a été lu (moteur `linux_raw`, celui de Linux)

| Appel | Ce que fait rustix | Vérifié |
|---|---|---|
| `setrlimit` | `prlimit64(0, ressource, &nouvelle, NULL)` : 0 désigne le processus lui-même, aucune ancienne valeur lue (`syscall_readonly!`, juste puisque rien n'est écrit en mémoire). `Some(0)` devient 0, `None` serait `RLIM64_INFINITY`. | `RLIMIT_CORE` = 4, `__NR_prlimit64` = 302 (x86_64) et 261 (aarch64), dans linux-raw-sys 0.12.1, la version que rustix 1.1.6 prend dans notre `Cargo.lock` : conformes aux en-têtes du noyau. |
| `set_dumpable_behavior` | `prctl(PR_SET_DUMPABLE, 0, 0, 0, 0)` | `PR_SET_DUMPABLE` = 4, `SUID_DUMP_DISABLE` = 0, `__NR_prctl` = 157 (x86_64) et 167 (aarch64) : conformes. |

Le plafond (`maximum`) à 0 empêche un processus sans privilège de remonter la limite ensuite. L'attribut « dumpable »
revient à 1 après un `execve` : Plisur l'applique dans le processus de session lui-même, après le lancement par
OpenSSH, et ce processus ne lance aucun autre programme.

## Preuve existante

`crates/plisur_serveur/tests/vidages.rs` relit les deux réglages après l'appel (`dumpable_behavior`, `getrlimit`) et
vérifie qu'une remontée de la limite est refusée. Ces relectures passent par rustix lui-même. Un essai indépendant
lirait `/proc/self/limits` (ligne `Max core file size`, 0 et 0) et le propriétaire des fichiers de `/proc/self/` :
proc(5) dit qu'ils passent à root:root quand l'attribut « dumpable » n'est pas 1. À ajouter à la prochaine fenêtre
de compilation (petit essai, sans rustix) : écrit le 24/12 à 1 h 47 sur la branche `essai_vidages`, passé dans la
chaîne 117 (24/12, 7 h 01 : fmt, clippy, essai verts) et fusionné dans `main` (188beaa).
