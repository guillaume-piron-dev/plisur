"""Compare les numéros d'appels système que Plisur prend dans libc 0.2.192 (filtre seccomp de plisur-sftp) à ceux de
linux-raw-sys 0.12.1, une source tirée à part des en-têtes du noyau, pour x86_64 et aarch64. Relecture du 24/12/2026
(revues/2026_12_24_libc_appels_systeme.md). Lancé avec `python3 -I`, depuis un dossier sans rien d'autre."""
import os, re, glob
r = glob.glob(os.path.expanduser('~/.cargo/registry/src/index.crates.io-*/'))[0]
libc = r + 'libc-0.2.192/src/unix/linux_like/linux/'
lrs = r + 'linux-raw-sys-0.12.1/src/'
# Les appels que Plisur nomme : `grep -rhoE 'libc::SYS_[a-z_0-9]+' crates/*/src | sort -u | sed 's/libc::SYS_//'`,
# une ligne ou un espace entre chaque nom, sur l'entrée standard.
import sys
noms = sys.stdin.read().split()
def lire(chemins, motif):
    d = {}
    for c in chemins:
        for m in re.finditer(motif, open(c, encoding='utf-8').read()):
            d[m.group(1)] = int(m.group(2), 0)
    return d
cas = {
  'x86_64': ([libc+'gnu/b64/x86_64/not_x32.rs', libc+'gnu/b64/x86_64/mod.rs'], [lrs+'x86_64/general.rs']),
  'aarch64': ([libc+'arch/generic/mod.rs', libc+'gnu/b64/aarch64/mod.rs'], [lrs+'aarch64/general.rs']),
}
for arch, (cl, cr) in cas.items():
    cl = [c for c in cl if os.path.exists(c)]
    a = lire(cl, r'pub const SYS_([a-z_0-9]+): c_long = ([0-9a-fx]+)')
    b = lire(cr, r'pub const __NR_([a-z_0-9]+): u32 = ([0-9]+)')
    ok = diff = absent = 0; lignes = []
    for n in noms:
        if n not in a and n not in b: absent += 1; lignes.append(f'  {n}: absent des deux'); continue
        if n not in a or n not in b: lignes.append(f'  {n}: libc {a.get(n)} / linux-raw-sys {b.get(n)}'); diff += 1; continue
        if a[n] == b[n]: ok += 1
        else: diff += 1; lignes.append(f'  {n}: libc {a[n]} ≠ linux-raw-sys {b[n]}')
    print(f'{arch} ({", ".join(os.path.basename(c) for c in cl)}) : {ok} identiques, {diff} différents ou d\'un seul côté, {absent} absents')
    print('\n'.join(lignes))
