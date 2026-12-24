//! Enfermement de `plisur-sftp` (lot 1.3 : EXG-01, EXG-05 ; contrôle 6 du doc 10).
//!
//! Posé après la lecture du profil et avant la première requête du client, en deux temps.
//!
//! **Landlock** (système de fichiers et réseau). Le processus ne garde que :
//!
//! - l'espace de son compte, `/srv/plisur/comptes/<compte>/`, en lecture et en écriture (sans exécution) ;
//! - la configuration, `/etc/plisur/`, en lecture seule (relations et clés des destinataires y sont relues à chaque
//!   dépôt, EXG-28).
//!
//! Tout le reste est refusé par le noyau, même si un bogue de `plisur-sftp` demandait un autre chemin : `/etc/shadow`,
//! les espaces des autres comptes, la clé du facteur, le journal. Le réseau TCP (écoute et connexion), l'envoi de
//! signaux et les sockets abstraites hors du processus sont refusés aussi (ABI 4 et 6). `no_new_privs` est posé au
//! passage : plus aucun gain de privilège par un programme setuid.
//!
//! **seccomp** (appels système). Deux filtres empilés ; le noyau applique le plus strict des deux, et une violation
//! tue le processus (`SIGSYS`, visible dans le journal d'audit du noyau) :
//!
//! - une garde écrite ici : architecture différente de celle du binaire, ou numéro d'appel de l'ABI x32
//!   (`0x4000_0000` et au-delà), et le processus meurt ; sans elle, une liste de refus se contourne en appelant
//!   `execve` par son numéro x32 ;
//! - la liste de refus [`appels_refuses`], compilée par `seccompiler` (Firecracker) : lancer un programme, ouvrir
//!   une socket, observer ou modifier un autre processus, changer d'identité, monter, charger du code dans le noyau,
//!   `io_uring` (qui échappe à seccomp), etc.
//!
//! Une liste de refus plutôt qu'une liste blanche : choix consigné dans `docs/decisions.md`. Landlock tient déjà les
//! fichiers et le réseau ; une liste blanche casserait les sessions à la première mise à jour de la glibc qui change
//! d'appel système (`statx`, `rseq`, `clone3`…), sur un serveur qui doit tourner sans surveillance.
//!
//! Juste avant Landlock, l'aléa du système est tiré une fois ([`amorcer_alea`]) : si un conteneur refuse l'appel
//! `getrandom`, le repli sur `/dev/urandom` doit être ouvert avant que Landlock ne l'interdise (#55).
//!
//! Sans Landlock ou sans seccomp, `plisur-sftp` refuse d'ouvrir la session : jamais de session sans enfermement.

use std::collections::BTreeMap;
use std::path::Path;

use landlock::{
    ABI, Access, AccessFs, AccessNet, BitFlags, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr,
    RulesetError, RulesetStatus, Scope,
};
use seccompiler::{BpfProgram, SeccompAction, SeccompFilter, TargetArch, sock_filter};

/// ABI Landlock visée : 6 (noyaux 6.12 et suivants, Debian 13).
const ABI_VISEE: ABI = ABI::V6;

/// Ce que le noyau a appliqué de Landlock (seccomp, lui, l'est toujours en entier ou pas du tout).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enfermement {
    /// Toutes les restrictions demandées.
    Complet,
    /// Celles que connaît le noyau (au moins le système de fichiers).
    Partiel,
}

/// Pose l'interdiction des vidages mémoire, puis Landlock et seccomp, sur le fil d'exécution courant et ses descendants.
/// `plisur-sftp` n'a qu'un fil.
pub fn enfermer(espace: &Path, config: &Path) -> Result<Enfermement, String> {
    sans_vidage()?;
    amorcer_alea()?;
    let niveau = landlock(espace, config)?;
    seccomp()?;
    Ok(niveau)
}

/// Tire une fois l'aléa du système avant Landlock (#55). Si l'appel système `getrandom` est refusé (EPERM, par le
/// filtre seccomp d'un conteneur), le crate `getrandom` se replie sur `/dev/urandom` : le descripteur ouvert ici reste
/// valable une fois Landlock posé, alors que Landlock en interdirait l'ouverture plus tard. Sans repli, seule la
/// fonction est mise en cache. Et un aléa indisponible empêche la session tout de suite, pas au premier dépôt.
pub fn amorcer_alea() -> Result<(), String> {
    let mut octets = [0u8; 16];
    getrandom::fill(&mut octets).map_err(|err| format!("aléa du système : {err}"))
}

/// EXG-08 : un dépôt simple (mode A) passe en clair dans la mémoire du processus le temps d'être chiffré. Aucun vidage
/// mémoire (`RLIMIT_CORE` à 0, plafond compris, pour qu'il ne remonte plus) et processus non « dumpable »
/// (`PR_SET_DUMPABLE` à 0 : pas de vidage même par systemd-coredump, et ni `ptrace` ni `/proc/<pid>/mem` par un autre
/// processus du même compte). Relecture indépendante du 23/12, F6. La swap reste l'affaire de l'administrateur (guide § 1).
pub fn sans_vidage() -> Result<(), String> {
    use rustix::process::{DumpableBehavior, Resource, Rlimit, set_dumpable_behavior, setrlimit};
    setrlimit(Resource::Core, Rlimit { current: Some(0), maximum: Some(0) })
        .map_err(|e| format!("RLIMIT_CORE : {e}"))?;
    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(|e| format!("PR_SET_DUMPABLE : {e}"))
}

/// Message d'erreur d'une étape de Landlock.
fn e(etape: &'static str) -> impl Fn(RulesetError) -> String {
    move |err| format!("Landlock, {etape} : {err}")
}

/// Droits sur l'espace du compte : lire, lister, écrire un fichier neuf, l'effacer, le renommer dans son dossier. Rien
/// d'autre (relecture du 23/12, M2) : ni lien symbolique, ni dossier, ni FIFO, socket ou périphérique, ni renommage
/// entre dossiers (`Refer`), ni troncature, ni exécution. L'espace et ses boîtes appartiennent au compte : un
/// `plisur-sftp` détourné aurait pu y poser un lien vers un fichier du système, puis attendre que root
/// (`relation ajouter`, `migrer`) ou le facteur le suive.
fn droits_espace() -> BitFlags<AccessFs> {
    AccessFs::ReadFile | AccessFs::ReadDir | AccessFs::WriteFile | AccessFs::MakeReg | AccessFs::RemoveFile
}

/// Landlock seul : `espace` en lecture et écriture, `config` en lecture, rien d'autre.
///
/// Les deux dossiers sont ouverts ici : un dossier absent ou illisible fait échouer l'enfermement (la fonction
/// d'aide `path_beneath_rules` du crate, elle, ignorerait un chemin absent sans rien dire).
pub fn landlock(espace: &Path, config: &Path) -> Result<Enfermement, String> {
    let ouvrir = |chemin: &Path| {
        PathFd::new(chemin).map_err(|err| format!("Landlock, ouverture de {} : {err}", chemin.display()))
    };
    let (fd_espace, fd_config) = (ouvrir(espace)?, ouvrir(config)?);
    let statut = Ruleset::default()
        .handle_access(AccessFs::from_all(ABI_VISEE))
        .map_err(e("système de fichiers"))?
        .handle_access(AccessNet::from_all(ABI_VISEE))
        .map_err(e("réseau"))?
        .scope(Scope::from_all(ABI_VISEE))
        .map_err(e("portées"))?
        .create()
        .map_err(e("création"))?
        .add_rule(PathBeneath::new(fd_espace, droits_espace()))
        .map_err(e("espace du compte"))?
        .add_rule(PathBeneath::new(fd_config, AccessFs::ReadFile | AccessFs::ReadDir))
        .map_err(e("configuration"))?
        .restrict_self()
        .map_err(e("application"))?;
    match statut.ruleset {
        RulesetStatus::FullyEnforced => Ok(Enfermement::Complet),
        RulesetStatus::PartiallyEnforced => Ok(Enfermement::Partiel),
        RulesetStatus::NotEnforced => Err("Landlock indisponible dans ce noyau".to_owned()),
    }
}

/// Appels refusés sur toutes les architectures prises en charge.
const REFUSES_COMMUNS: &[i64] = &[
    // lancer un programme (EXG-07)
    libc::SYS_execve,
    libc::SYS_execveat,
    // réseau, même local (EXG-01) : plisur-sftp ne parle qu'à sshd, par les descripteurs reçus
    libc::SYS_socket,
    libc::SYS_socketpair,
    libc::SYS_connect,
    libc::SYS_bind,
    libc::SYS_listen,
    libc::SYS_accept,
    libc::SYS_accept4,
    // observer ou modifier un autre processus
    libc::SYS_ptrace,
    libc::SYS_process_vm_readv,
    libc::SYS_process_vm_writev,
    libc::SYS_kcmp,
    libc::SYS_pidfd_open,
    libc::SYS_pidfd_getfd,
    libc::SYS_pidfd_send_signal,
    // tronquer un fichier par son chemin : Landlock ne le gère qu'à partir de l'ABI 3 (noyau 6.2) ; plisur-sftp n'en
    // a pas besoin (la taille d'un dépôt ne se change pas ; `ftruncate` sur ses propres descripteurs reste permis)
    libc::SYS_truncate,
    libc::SYS_perf_event_open,
    // surface du noyau sans usage ici, souvent en cause dans les élévations de privilèges
    libc::SYS_bpf,
    libc::SYS_userfaultfd,
    libc::SYS_keyctl,
    libc::SYS_add_key,
    libc::SYS_request_key,
    libc::SYS_io_uring_setup,
    libc::SYS_io_uring_enter,
    libc::SYS_io_uring_register,
    libc::SYS_personality,
    libc::SYS_unshare,
    libc::SYS_setns,
    libc::SYS_open_by_handle_at,
    libc::SYS_name_to_handle_at,
    libc::SYS_fanotify_init,
    libc::SYS_mbind,
    libc::SYS_migrate_pages,
    libc::SYS_move_pages,
    // changer d'identité
    libc::SYS_setuid,
    libc::SYS_setgid,
    libc::SYS_setreuid,
    libc::SYS_setregid,
    libc::SYS_setresuid,
    libc::SYS_setresgid,
    libc::SYS_setfsuid,
    libc::SYS_setfsgid,
    libc::SYS_setgroups,
    libc::SYS_capset,
    // montages, système, modules
    libc::SYS_mount,
    libc::SYS_umount2,
    libc::SYS_pivot_root,
    libc::SYS_chroot,
    libc::SYS_fsopen,
    libc::SYS_fsconfig,
    libc::SYS_fsmount,
    libc::SYS_fspick,
    libc::SYS_move_mount,
    libc::SYS_open_tree,
    libc::SYS_mount_setattr,
    libc::SYS_swapon,
    libc::SYS_swapoff,
    libc::SYS_reboot,
    libc::SYS_kexec_load,
    libc::SYS_kexec_file_load,
    libc::SYS_init_module,
    libc::SYS_finit_module,
    libc::SYS_delete_module,
    libc::SYS_acct,
    libc::SYS_quotactl,
    libc::SYS_syslog,
    libc::SYS_settimeofday,
    libc::SYS_clock_settime,
    libc::SYS_adjtimex,
    libc::SYS_clock_adjtime,
    libc::SYS_sethostname,
    libc::SYS_setdomainname,
    libc::SYS_vhangup,
];

/// Appels propres à x86_64.
#[cfg(target_arch = "x86_64")]
const REFUSES_ARCHITECTURE: &[i64] = &[
    libc::SYS_fork,
    libc::SYS_vfork,
    libc::SYS_iopl,
    libc::SYS_ioperm,
    libc::SYS_modify_ldt,
    libc::SYS_uselib,
    libc::SYS_lookup_dcookie,
];

/// Rien de plus sur aarch64 : ces appels n'y existent pas.
#[cfg(target_arch = "aarch64")]
const REFUSES_ARCHITECTURE: &[i64] = &[];

/// Liste complète des appels refusés.
pub fn appels_refuses() -> impl Iterator<Item = i64> {
    REFUSES_COMMUNS.iter().chain(REFUSES_ARCHITECTURE).copied()
}

/// Signaux : permis vers le processus lui-même seulement (premier argument : son numéro). Landlock ne borne les
/// signaux qu'à partir de l'ABI 6 (noyau 6.12) ; avant, un plisur-sftp compromis pourrait viser les autres sessions
/// du même compte (`kill(-1, …)` compris). `raise` et `abort` passent par `tgkill` vers soi : toujours permis.
pub const SIGNAUX_VERS_SOI_SEULEMENT: &[i64] =
    &[libc::SYS_kill, libc::SYS_tkill, libc::SYS_tgkill, libc::SYS_rt_sigqueueinfo, libc::SYS_rt_tgsigqueueinfo];

/// Architecture du binaire, pour `seccompiler` et pour la garde (valeur `AUDIT_ARCH_*` du noyau).
#[cfg(target_arch = "x86_64")]
fn architecture() -> (TargetArch, u32) {
    (TargetArch::x86_64, 0xC000_003E)
}

/// Architecture du binaire, pour `seccompiler` et pour la garde (valeur `AUDIT_ARCH_*` du noyau).
#[cfg(target_arch = "aarch64")]
fn architecture() -> (TargetArch, u32) {
    (TargetArch::aarch64, 0xC000_00B7)
}

/// Premier numéro d'appel de l'ABI x32 (`__X32_SYSCALL_BIT`).
const BIT_X32: u32 = 0x4000_0000;

/// Opérations BPF utilisées par la garde (`linux/filter.h`).
const CHARGER_MOT_ABSOLU: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const SAUTER_SI_EGAL: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const SAUTER_SI_SUPERIEUR_OU_EGAL: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
const RENDRE: u16 = 0x06; // BPF_RET | BPF_K

/// Décalages dans `struct seccomp_data`.
const DECALAGE_NUMERO: u32 = 0;
const DECALAGE_ARCHITECTURE: u32 = 4;

/// Garde : autre architecture ou appel x32, le processus meurt ; sinon le filtre suivant décide.
pub fn garde(audit_arch: u32) -> BpfProgram {
    let i = |code: u16, jt: u8, jf: u8, k: u32| sock_filter { code, jt, jf, k };
    vec![
        i(CHARGER_MOT_ABSOLU, 0, 0, DECALAGE_ARCHITECTURE),
        i(SAUTER_SI_EGAL, 1, 0, audit_arch),
        i(RENDRE, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
        i(CHARGER_MOT_ABSOLU, 0, 0, DECALAGE_NUMERO),
        i(SAUTER_SI_SUPERIEUR_OU_EGAL, 0, 1, BIT_X32),
        i(RENDRE, 0, 0, libc::SECCOMP_RET_KILL_PROCESS),
        i(RENDRE, 0, 0, libc::SECCOMP_RET_ALLOW),
    ]
}

/// Drapeaux de `clone` qui créent un espace de noms : refusés comme `unshare` (contre-relecture du 24/12, C6). Un seul
/// suffit pour être tué.
pub const CLONE_NOUVEL_ESPACE: &[u64] = &[
    0x0002_0000, // CLONE_NEWNS
    0x0200_0000, // CLONE_NEWCGROUP
    0x0400_0000, // CLONE_NEWUTS
    0x0800_0000, // CLONE_NEWIPC
    0x1000_0000, // CLONE_NEWUSER
    0x2000_0000, // CLONE_NEWPID
    0x4000_0000, // CLONE_NEWNET
];

/// Filtre de la liste de refus, compilé par `seccompiler`, pour le processus `pid`.
pub fn liste_de_refus(pid: u32) -> Result<BpfProgram, String> {
    let mut regles: BTreeMap<i64, Vec<seccompiler::SeccompRule>> = appels_refuses().map(|n| (n, Vec::new())).collect();
    // `clone` : tué dès qu'un drapeau d'espace de noms est posé (premier argument, sur 64 bits) ; une règle par
    // drapeau, car le filtre tue dès qu'une règle correspond.
    let mut clone = Vec::new();
    for &drapeau in CLONE_NOUVEL_ESPACE {
        let regle = seccompiler::SeccompCondition::new(
            0,
            seccompiler::SeccompCmpArgLen::Qword,
            seccompiler::SeccompCmpOp::MaskedEq(drapeau),
            drapeau,
        )
        .and_then(|c| seccompiler::SeccompRule::new(vec![c]))
        .map_err(|err| format!("seccomp, règle de clone : {err}"))?;
        clone.push(regle);
    }
    if regles.insert(libc::SYS_clone, clone).is_some() {
        return Err("seccomp : clone est aussi dans la liste de refus".to_owned());
    }
    for &n in SIGNAUX_VERS_SOI_SEULEMENT {
        // tué si le premier argument (sur 32 bits, un pid_t) n'est pas le numéro de ce processus
        let regle = seccompiler::SeccompCondition::new(
            0,
            seccompiler::SeccompCmpArgLen::Dword,
            seccompiler::SeccompCmpOp::Ne,
            u64::from(pid),
        )
        .and_then(|autre| seccompiler::SeccompRule::new(vec![autre]))
        .map_err(|err| format!("seccomp, règle des signaux : {err}"))?;
        if regles.insert(n, vec![regle]).is_some() {
            return Err("seccomp : un appel de signal est aussi dans la liste de refus".to_owned());
        }
    }
    let filtre = SeccompFilter::new(regles, SeccompAction::Allow, SeccompAction::KillProcess, architecture().0)
        .map_err(|err| format!("seccomp, filtre : {err}"))?;
    BpfProgram::try_from(filtre).map_err(|err| format!("seccomp, compilation : {err}"))
}

/// `clone3` répond `ENOSYS` : ses drapeaux sont dans une structure que seccomp ne lit pas ; la glibc se replie alors sur
/// `clone`, que la liste de refus contrôle (contre-relecture du 24/12, C6).
pub fn sans_clone3() -> Result<BpfProgram, String> {
    let regles: BTreeMap<i64, Vec<seccompiler::SeccompRule>> = [(libc::SYS_clone3, Vec::new())].into_iter().collect();
    let enosys = u32::try_from(libc::ENOSYS).map_err(|_| "seccomp : ENOSYS hors bornes".to_owned())?;
    let filtre = SeccompFilter::new(regles, SeccompAction::Allow, SeccompAction::Errno(enosys), architecture().0)
        .map_err(|err| format!("seccomp, filtre de clone3 : {err}"))?;
    BpfProgram::try_from(filtre).map_err(|err| format!("seccomp, compilation de clone3 : {err}"))
}

/// Pose les trois filtres seccomp sur le fil courant (et ses descendants).
pub fn seccomp() -> Result<(), String> {
    let liste = liste_de_refus(std::process::id())?;
    let clone3 = sans_clone3()?;
    seccompiler::apply_filter(&garde(architecture().1)).map_err(|err| format!("seccomp, garde : {err}"))?;
    seccompiler::apply_filter(&liste).map_err(|err| format!("seccomp, liste de refus : {err}"))?;
    seccompiler::apply_filter(&clone3).map_err(|err| format!("seccomp, clone3 : {err}"))
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn garde_tue_l_autre_architecture_et_x32() {
        let g = garde(0xC000_003E);
        assert_eq!(g.len(), 7);
        // mauvaise architecture : le saut « égal » saute un cran, sinon on tombe sur KILL
        assert_eq!((g[1].jt, g[1].jf), (1, 0));
        assert_eq!(g[2].k, libc::SECCOMP_RET_KILL_PROCESS);
        // numéro ≥ 0x4000_0000 : on tombe sur KILL, sinon on saute à ALLOW
        assert_eq!((g[4].jt, g[4].jf, g[4].k), (0, 1, BIT_X32));
        assert_eq!(g[5].k, libc::SECCOMP_RET_KILL_PROCESS);
        assert_eq!(g[6].k, libc::SECCOMP_RET_ALLOW);
    }

    #[test]
    fn liste_sans_doublon_et_compilable() {
        let mut v: Vec<i64> = appels_refuses().collect();
        let n = v.len();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), n, "doublon dans la liste de refus");
        assert!(v.contains(&libc::SYS_execve) && v.contains(&libc::SYS_socket) && v.contains(&libc::SYS_truncate));
        assert!(SIGNAUX_VERS_SOI_SEULEMENT.iter().all(|s| !v.contains(s)), "signal à la fois refusé et conditionnel");
        assert!(liste_de_refus(std::process::id()).unwrap().len() > n + SIGNAUX_VERS_SOI_SEULEMENT.len());
        assert!(!v.contains(&libc::SYS_clone) && !v.contains(&libc::SYS_clone3), "clone se contrôle par ses drapeaux");
        assert!(!sans_clone3().unwrap().is_empty());
    }
}
