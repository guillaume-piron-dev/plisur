"""Lancer : python -I -X utf8 -B revues/outils/verification_cpufeatures.py <x86.rs> <aarch64.rs> [processeurs simulés, 200 000 par défaut]
(src/x86.rs et src/aarch64.rs de cpufeatures 0.3.2, à prendre dans le registre de Cargo).
Pour les fonctions que les dépendances de Plisur demandent (aes, vaes, avx, avx2, avx512f, avx512vl, avx512ifma, sse2,
sse4.1, pclmulqdq, bmi1, bmi2, sha sur x86 ; aes, sha2, sha3 sur aarch64 sous Linux) : la table de la crate est lue
dans x86.rs et comparée aux bits du manuel d'Intel (SDM, vol. 2A, CPUID) ; la décision de la crate (lecture de
CPUID par feuilles, prérequis ymm et zmm, lecture de XCR0 seulement si XSAVE et OSXSAVE) est refaite d'après le code
et comparée, sur des processeurs simulés au hasard, à un modèle écrit à part : bits du SDM, implications des fonctions
de Rust, état sauvé par le système (XCR0), avec une chaîne SSE cumulative comme sur tout processeur réel (la crate,
comme std_detect, ne contrôle que le bit propre de SSE à SSE4.2). Sur aarch64, les masques HWCAP sont lus dans aarch64.rs."""
import random, re, sys
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)

# ---------- la table de la crate ----------
x86 = open(sys.argv[1], encoding="utf-8").read()
table = {}
for m in re.finditer(r'\("([a-z0-9.]+)",\s*"([a-z0-9_]*)"((?:,\s*\d+,\s*[a-z]+,\s*\d+)*)\)', x86):
    bits = re.findall(r"(\d+),\s*([a-z]+),\s*(\d+)", m.group(3))
    table[m.group(1)] = (m.group(2), [(int(i), r, int(o)) for i, r, o in bits])
DEMANDEES = ["aes", "vaes", "avx", "avx2", "avx512f", "avx512vl", "avx512ifma", "sse2", "sse4.1", "pclmulqdq", "bmi1", "bmi2", "sha"]
# ---------- le manuel d'Intel : (feuille, registre, bit) ; feuille 1 = cr[0], feuille 7.0 = cr[1] ----------
SDM = {"sse": (1, "edx", 25), "sse2": (1, "edx", 26), "sse3": (1, "ecx", 0), "pclmulqdq": (1, "ecx", 1),
       "ssse3": (1, "ecx", 9), "fma": (1, "ecx", 12), "sse4.1": (1, "ecx", 19), "sse4.2": (1, "ecx", 20),
       "aes": (1, "ecx", 25), "xsave": (1, "ecx", 26), "osxsave": (1, "ecx", 27), "avx": (1, "ecx", 28),
       "f16c": (1, "ecx", 29), "bmi1": (7, "ebx", 3), "avx2": (7, "ebx", 5), "bmi2": (7, "ebx", 8),
       "avx512f": (7, "ebx", 16), "avx512ifma": (7, "ebx", 21), "sha": (7, "ebx", 29), "avx512vl": (7, "ebx", 31),
       "vaes": (7, "ecx", 9)}
FEUILLE = {1: 0, 7: 1}
for f in DEMANDEES:
    cap, bits = table[f]
    propre = SDM[f]
    if f != "avx" and (FEUILLE[propre[0]], propre[1], propre[2]) not in bits: ecart(f"{f} : bit du SDM absent de la table")
# implications des fonctions de Rust (rustc --print target-features) : ce que chaque fonction suppose
IMPLIQUE = {"sse2": ["sse"], "sse3": ["sse2"], "ssse3": ["sse3"], "sse4.1": ["ssse3"], "sse4.2": ["sse4.1"],
            "avx": ["sse4.2"], "avx2": ["avx"], "fma": ["avx"], "f16c": ["avx"], "avx512f": ["avx2", "fma", "f16c"],
            "avx512vl": ["avx512f"], "avx512ifma": ["avx512f"], "vaes": ["avx2", "aes"], "aes": ["sse2"],
            "pclmulqdq": ["sse2"], "sha": ["sse2"], "bmi1": [], "bmi2": [], "sse": []}
def fermeture(f, acc=None):
    acc = set() if acc is None else acc
    if f not in acc:
        acc.add(f)
        for g in IMPLIQUE[f]: fermeture(g, acc)
    return acc
YMM, ZMM = {"avx", "avx2", "fma", "f16c", "vaes", "avx512f", "avx512vl", "avx512ifma"}, {"avx512f", "avx512vl", "avx512ifma"}
def attendu(f, cpu, xcr0):
    besoin = fermeture(f)
    if not all(cpu[g] for g in besoin): return False
    if besoin & YMM:
        if not (cpu["xsave"] and cpu["osxsave"]) or xcr0 & 0b110 != 0b110: return False
    if besoin & ZMM and xcr0 & 0b1110_0110 != 0b1110_0110: return False
    return True

# ---------- la crate : décision refaite d'après x86.rs ----------
def regs(cpu, sous_feuille):
    r = {"eax": 0, "ebx": 0, "ecx": 0, "edx": 0}
    for f, (leaf, reg, bit) in SDM.items():
        if FEUILLE[leaf] == sous_feuille and cpu[f]: r[reg] |= 1 << bit
    return r
def crate(f, cpu, xcr0, lectures):
    cap, bits = table[f]
    leaves = 0
    for i, _, _ in bits: leaves |= 1 << i
    basic = regs(cpu, 0)                             # max >= 7 : processeur récent ; fabricant quelconque
    leaf7 = regs(cpu, 1) if leaves & ((1 << 1) | (1 << 2) | (1 << 5) | (1 << 6)) else {"eax": 0, "ebx": 0, "ecx": 0, "edx": 0}
    cr = [basic, leaf7]
    avx = (1 << 0) | (1 << 9) | (1 << 19) | (1 << 20) | (1 << 28)
    sse = (1 << 25) | (1 << 26)
    xsave = cr[0]["ecx"] & (3 << 26) == 3 << 26
    sse2 = cr[0]["edx"] & sse == sse
    ymm = xsave and sse2 and cr[0]["ecx"] & avx == avx
    zmm = ymm and cr[0]["ecx"] & ((1 << 12) | (1 << 29)) == (1 << 12) | (1 << 29) and cr[1]["ebx"] & ((1 << 5) | (1 << 16)) == (1 << 5) | (1 << 16)
    supported, mask = {"sse2": (sse2, 0), "ymm": (ymm, 0b110), "zmm": (zmm, 0b1110_0110)}.get(cap, (True, 0))
    ok = supported and all(cr[i][r] & (1 << o) for i, r, o in bits)
    if ok and mask:
        if cr[0]["ecx"] & (0b11 << 26) == 0b11 << 26:   # __xgetbv : XCR0 lu seulement si XSAVE et OSXSAVE
            lectures.append(1); ok = xcr0 & mask == mask
        else: ok = False
    return ok

rng = random.Random(231226)
N = int(sys.argv[3]) if len(sys.argv) > 3 else 200_000
lus_sans_osxsave = 0
for n in range(N):
    p = rng.choice([0.5, 0.85, 0.97])
    cpu = {f: rng.random() < p for f in SDM}
    # La chaîne SSE est cumulative sur tout processeur réel (SSE4.1 sans SSSE3 n'existe pas), et SSE, SSE2 font partie de
    # x86-64 : la crate, comme std_detect, ne contrôle que le bit propre de ces fonctions-là (remarque de l'audit).
    niveau = rng.randrange(2, 7)
    for k, f in enumerate(["sse", "sse2", "sse3", "ssse3", "sse4.1", "sse4.2"]): cpu[f] = k < niveau
    xcr0 = rng.choice([0b11, 0b111, 0b1110_0111, rng.getrandbits(8) | 1])
    for f in DEMANDEES:
        lectures = []
        c, a = crate(f, cpu, xcr0, lectures), attendu(f, cpu, xcr0)
        if lectures and not (cpu["xsave"] and cpu["osxsave"]): lus_sans_osxsave += 1
        if c and not a: ecart(f"{f} annoncée sans être utilisable : {cpu} XCR0={xcr0:#x}"); break
        if a and not c: ecart(f"{f} utilisable mais refusée : {cpu} XCR0={xcr0:#x}"); break
    if ecarts > 5: break
if lus_sans_osxsave: ecart(f"XCR0 lu sans OSXSAVE ({lus_sans_osxsave} fois)")

# ---------- aarch64 sous Linux : masques HWCAP ----------
a64 = open(sys.argv[2], encoding="utf-8").read()
HWCAP = {"FP": 0, "ASIMD": 1, "AES": 3, "PMULL": 4, "SHA1": 5, "SHA2": 6, "SHA3": 17, "SHA512": 21}  # Linux, uapi/asm/hwcap.h
masques = {}
for nom in ("NEON", "AES", "SHA2", "SHA3"):
    expr = re.search(rf"pub const {nom}: c_ulong = ([^;]+);", a64).group(1)
    v = 0
    for t in [x.strip() for x in expr.split("|")]:
        v |= (1 << HWCAP[t[len("libc::HWCAP_"):]]) if t.startswith("libc::HWCAP_") else masques[t]
    masques[nom] = v
ATTENDU_A64 = {"aes": {"FP", "ASIMD", "AES", "PMULL"}, "sha2": {"FP", "ASIMD", "SHA1", "SHA2"},
               "sha3": {"FP", "ASIMD", "SHA1", "SHA2", "SHA3", "SHA512"}}
for f, noms in ATTENDU_A64.items():
    lu = re.search(rf'\("{f}",\s*([A-Z0-9_]+)\)', a64).group(1)
    if masques[lu] != sum(1 << HWCAP[x] for x in noms): ecart(f"aarch64 {f} : masque {masques[lu]:#x}")
print(f"cpufeatures : table de {len(DEMANDEES)} fonctions x86 comparée au SDM ; décision refaite et comparée au modèle sur "
      f"{N} processeurs simulés ; XCR0 jamais lu sans OSXSAVE ; masques HWCAP aes, sha2, sha3 vérifiés ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
