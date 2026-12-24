# landlock 0.4.8 : `Erratum::current()` et `from_bits_unchecked` (23/12/2026)

> Trouvé en relisant les blocs unsafe de `landlock` pour `cargo-vet` (#16). Relecture faite par Claude, agent d'IA,
> pour le projet Plisur.

## Le constat

`landlock` 0.4.8, `src/errata.rs`, `Erratum::current()` : la valeur rendue par le noyau
(`landlock_create_ruleset(NULL, 0, LANDLOCK_CREATE_RULESET_ERRATA)`) est passée telle quelle à
`BitFlags::from_bits_unchecked`, « pour garder les bits inconnus de cette version de la crate ».

Or le contrat de `enumflags2` (0.7.12, `BitFlags::from_bits_unchecked`) est : « All bits set in `val` must correspond to
a value of the enum ». `BitFlags::iter()` (donc aussi son `Debug`) convertit chaque bit en valeur de l'énumération par
`transmute_copy` : un bit inconnu donnerait une valeur d'énumération invalide, ce qui est un comportement indéfini.

Cela arrive dès qu'un noyau plus récent annonce un erratum que la crate ne connaît pas encore (la crate en connaît
trois : bits 0, 1 et 2).

## Ce que ça change pour Plisur

Rien aujourd'hui : Plisur n'appelle pas `Erratum::current()` (aucune occurrence dans `crates/`). L'audit `cargo-vet`
de `landlock` reste à faire ; ce point y sera noté. Si Plisur en a besoin un jour : masquer avec les bits connus
(`BitFlags::<Erratum>::from_bits_truncate`) plutôt que d'appeler la fonction telle quelle.

## Déjà signalé en amont

Vérifié le 23/12 à 17 h 40, avant d'ouvrir un ticket (Guillaume l'avait accordé à 17 h 35) : le défaut est déjà connu
de `landlock-lsm/rust-landlock`, ticket [#151](https://github.com/landlock-lsm/rust-landlock/issues/151) (ouvert le
07/11/2026, avec un exemple qui plante en mode release), et un correctif est proposé,
[#153](https://github.com/landlock-lsm/rust-landlock/pull/153), pas encore fusionné. Le bit inconnu y est l'erratum
4 (création des « whiteouts »). Aucun ticket en double ouvert. À suivre : passer à la version qui contiendra #153.

## Suite de la relecture : le mode « au mieux » (23/12, 17 h 57)

Plisur crée sa règle Landlock au niveau de compatibilité par défaut de la crate (`CompatLevel::BestEffort`), en
visant l'ABI 6, et refuse la session si le noyau n'applique rien (`RulesetStatus::NotEnforced`). Ce qui a été relu :
`compat.rs` (`try_compat`, `try_compat_binary`, `CompatState::update`), `access.rs` (`try_compat_inner`), `fs.rs`
(`PathBeneath`), `ruleset.rs` (`add_rule`, `restrict_self`) et `prctl.rs`.

Ce que la crate garantit, vérifié dans le code :

- **Elle ne fait que retirer, jamais ajouter.** Un droit inconnu du noyau est retiré des accès gérés
  (`*self & A::from_all(abi)`) et des droits d'une règle de la même façon : une règle ne peut pas accorder plus que ce
  qui a été demandé. Une règle dont aucun droit n'est connu est abandonnée, ce qui ferme davantage.
- **L'état rendu est juste.** `Full` seulement si tout a été appliqué ; tout mélange donne `Partial` ; sans Landlock,
  `No` donne `NotEnforced`, que Plisur refuse.
- **`no_new_privs` est posé avant `landlock_restrict_self`**, et son échec est une erreur dès qu'une restriction est en
  jeu.

Ce que « partiel » laisse ouvert, selon le noyau (constat de cette relecture, rien de nouveau dans la crate) :

| Noyau | ABI | Pas géré par Landlock | Fermé quand même par |
|---|---|---|---|
| avant 6.2 (Debian 12 : 6.1) | 1 ou 2 | `truncate` par chemin, hors de l'espace | seccomp (`truncate` refusé, depuis le 23/12 au soir) |
| avant 6.7 | 3 et moins | réseau TCP | seccomp (`socket`, `connect`, `bind` refusés) |
| avant 6.10 (Ubuntu 24.04 : 6.8) | 4 et moins | `ioctl` sur un périphérique | les ouvertures hors de l'espace restent refusées |
| avant 6.12 | 5 et moins | signaux vers d'autres processus, sockets abstraites | seccomp pour les sockets ; pour les signaux, seccomp depuis le 23/12 au soir (vers soi seulement) |

Le cas réel : l'image de conteneur sur un hôte au noyau plus ancien (le noyau reste celui de l'hôte, doc 19 § 1).
Deux trous restent, petits (un seul compte système par compte Plisur, D5) :

1. `truncate(2)` sur un fichier du compte hors de son espace ;
2. un signal envoyé aux autres sessions du même compte (`kill(-1, …)` compris).

**À faire dans la fenêtre de compilation du 23/12 au soir** : ajouter `truncate` à la liste de refus de seccomp
(Plisur ne s'en sert pas : la taille d'un dépôt ne se change pas, `std` passe par `ftruncate`) ; refuser `kill`,
`tkill`, `tgkill`, `rt_sigqueueinfo` et `rt_tgsigqueueinfo` sauf vers le processus lui-même (condition sur le premier
argument), et `pidfd_send_signal` tout court ; dire dans `verifier` ce que « partiel » laisse ouvert sur la machine ;
un essai dans le banc (`kill` vers un autre processus, `truncate` hors de l'espace : processus tué).

## Fait (23/12 au soir)

Branche `seccomp_signaux`, compilée et essayée dans la chaîne 110 (Linux et Windows), fusionnée dans main (3f4f8c6) :

- `truncate` et `pidfd_send_signal` rejoignent la liste de refus (`REFUSES_COMMUNS`, `crates/plisur_serveur/src/enfermement.rs`) ;
- `kill`, `tkill`, `tgkill`, `rt_sigqueueinfo` et `rt_tgsigqueueinfo` ne sont permis que vers le processus lui-même
  (`SIGNAUX_VERS_SOI_SEULEMENT`, condition sur le premier argument) ; `raise` et `abort` passent par `tgkill` vers soi ;
- essais (`crates/plisur_serveur/tests/enfermement.rs`) : un processus enfermé qui signale son parent, ou tous les
  processus (`kill(-1, …)`), est tué par seccomp (SIGSYS) ; le travail ordinaire continue ; 8 essais d'enfermement sur 8.

Pas d'essai de comportement pour `truncate(2)` : ni `std` ni rustix (1.1.7 : `ftruncate` seulement) n'offrent l'appel
par chemin sans code `unsafe`, interdit dans tout l'espace de travail, et une dépendance de plus pour un seul essai
n'en vaut pas la peine. Ce qui le couvre : un essai unitaire vérifie que `truncate` est dans la liste, et la liste
entière passe par le même filtre, dont les essais de comportement montrent qu'il tue le processus pour `execve`, les
sockets et les signaux.

`plisur-admin verifier` le dit sur la machine (`crates/plisur_admin/src/verifier.rs`, même branche) : avec un Landlock
partiel, « seccomp couvre ce que ce noyau ne gère pas (réseau, sockets locales, signaux vers un autre processus,
troncature par chemin) ; les sessions restent permises ».

Reste : passer à la version de landlock qui contiendra le correctif #153 en amont.
