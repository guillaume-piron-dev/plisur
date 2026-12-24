"""Lancer : python -I -X utf8 -B revues/outils/emulation_ml_kem_arithmetique.py [tirages, 300 par défaut].
Émulation, entier pour entier, de l'arithmétique d'ml-kem 0.3.7 et module-lattice 0.2.7 (voies i16),
comparée aux algorithmes 9 à 12 de la FIPS 203. Aucun code de la crate n'est lancé : on refait sa logique."""
import random, sys
Q = 3329
def w16(x): return ((x + 2**15) % 2**16) - 2**15
def asr(x, n): return x >> n  # Python : décalage arithmétique, comme i32 >> n en Rust

# Params::new (Newton, 5 tours), dans le domaine 64 bits puis tronqué à i16
inv = Q
for _ in range(5):
    inv = (inv * ((2 - Q * inv) % 2**64)) % 2**64
QINV = w16(inv)
assert w16(Q * QINV) == 1
R = (1 << 16) % Q
def centered(x): return x - Q if x > (Q - 1) // 2 else x
R2 = centered((R * R) % Q)
def qinv_multiple(b): return w16(b * QINV)

def montgomery_reduce(a):
    t = w16(w16(a) * QINV)
    return w16(asr(a - t * Q, 16))
def fqmul(a, b, bq):
    mulhi = lambda x, y: w16(asr(x * y, 16))
    return w16(mulhi(a, b) - mulhi(w16(a * bq), Q))
V = ((1 << 26) + Q // 2) // Q
def barrett(a):
    t = w16(asr(a * V, 16))
    t = asr(t + (1 << 9), 10)
    return w16(a - w16(t * Q))
def canonicalize(f):
    out = []
    for x in f:
        assert -Q < x < Q, x
        m = -1 if x < 0 else 0
        out.append(x + (m & Q))
    return out
def bitrev(x, bits): return int(format(x, f'0{bits}b')[::-1], 2)
pow17 = [pow(17, i, Q) for i in range(128)]
assert pow(17, 128, Q) == Q - 1
ZETAS = [centered((pow17[bitrev(i, 7)] * R) % Q) for i in range(128)]
ZETAS_QINV = [qinv_multiple(z) for z in ZETAS]
scale = 1
for _ in range(7): scale = (scale * ((Q + 1) // 2)) % Q
INV_SCALE = centered((scale * R) % Q); INV_SCALE_QINV = qinv_multiple(INV_SCALE)

def ntt_emule(inp):
    f = list(inp); k = 1
    for LEN, IT in [(128,1),(64,2),(32,4),(16,8),(8,16),(4,32),(2,64)]:
        for blk in range(IT):
            z, zq = ZETAS[k], ZETAS_QINV[k]; k += 1
            base = blk * 2 * LEN
            for j in range(base, base + LEN):
                t = fqmul(f[j + LEN], z, zq)
                b = f[j] - t; a = f[j] + t
                assert -2**15 <= a < 2**15 and -2**15 <= b < 2**15
                f[j + LEN], f[j] = b, a
    assert k == 128
    return canonicalize([barrett(x) for x in f])
def ntt_inv_emule(inp):
    f = list(inp); k = 127
    for LEN, IT in [(2,64),(4,32),(8,16),(16,8),(32,4),(64,2),(128,1)]:
        for blk in range(IT):
            z, zq = ZETAS[k], ZETAS_QINV[k]; k -= 1
            base = blk * 2 * LEN
            for j in range(base, base + LEN):
                t = f[j]
                f[j] = barrett(t + f[j + LEN])
                f[j + LEN] = fqmul(f[j + LEN] - t, z, zq)
    assert k == 0
    return canonicalize([fqmul(x, INV_SCALE, INV_SCALE_QINV) for x in f])
GAMMA = [(pow17[bitrev(i, 7)] ** 2 * 17) % Q for i in range(128)]
GAMMAS_R2 = [centered((g * ((R * R) % Q)) % Q) for g in GAMMA]
GAMMAS_R2_QINV = [qinv_multiple(g) for g in GAMMAS_R2]
R2_QINV = qinv_multiple(R2)
def prepare(b):
    b0 = [fqmul(b[2*i], R2, R2_QINV) for i in range(128)]
    b1 = [fqmul(b[2*i+1], R2, R2_QINV) for i in range(128)]
    b1g = [fqmul(b[2*i+1], GAMMAS_R2[i], GAMMAS_R2_QINV[i]) for i in range(128)]
    return b0, b1, b1g
def mul32(a, b): return ((a * b + 2**31) % 2**32) - 2**31  # wrapping_mul_u32 vu en i32
def accumulate(terms):
    c0 = [0]*128; c1 = [0]*128
    for a, (b0, b1, b1g) in terms:
        for i in range(128):
            a0, a1 = a[2*i], a[2*i+1]
            c0[i] += mul32(a0, b0[i]) + mul32(a1, b1g[i])
            c1[i] += mul32(a0, b1[i]) + mul32(a1, b0[i])
    for i in range(128):
        assert abs(c0[i]) < Q * 2**15 and abs(c1[i]) < Q * 2**15
    out = []
    for i in range(128):
        out += [montgomery_reduce(c0[i]), montgomery_reduce(c1[i])]
    return canonicalize(out)

# Références FIPS 203
Z = [pow(17, bitrev(i, 7), Q) for i in range(128)]
def ntt_ref(f):
    f = list(f); i = 1; L = 128
    while L >= 2:
        for start in range(0, 256, 2*L):
            z = Z[i]; i += 1
            for j in range(start, start+L):
                t = z * f[j+L] % Q
                f[j+L] = (f[j] - t) % Q; f[j] = (f[j] + t) % Q
        L //= 2
    return f
def ntt_inv_ref(f):
    f = list(f); i = 127; L = 2
    while L <= 128:
        for start in range(0, 256, 2*L):
            z = Z[i]; i -= 1
            for j in range(start, start+L):
                t = f[j]; f[j] = (t + f[j+L]) % Q; f[j+L] = z * (f[j+L] - t) % Q
        L *= 2
    return [x * 3303 % Q for x in f]
def basemul_ref(a, b):
    out = []
    for i in range(128):
        g = pow(17, 2*bitrev(i, 7)+1, Q)
        a0, a1, b0, b1 = a[2*i], a[2*i+1], b[2*i], b[2*i+1]
        out += [(a0*b0 + a1*b1*g) % Q, (a0*b1 + a1*b0) % Q]
    return out

ecarts = 0
# 1. Barrett sur tout i16
for a in range(-2**15, 2**15):
    r = barrett(a)
    if (r - a) % Q or not -(Q//2) <= r <= Q//2: ecarts += 1
print("barrett, 65 536 entrées :", ecarts)
# 2. Montgomery : bornes et tirages
rng = random.Random(23122026)
lim = Q * 2**15
pts = [-lim+1, lim-1, 0, 1, -1] + [rng.randrange(-lim+1, lim) for _ in range(300000)]
e2 = 0
for a in pts:
    r = montgomery_reduce(a)
    if (r * 2**16 - a) % Q or not -Q < r < Q: e2 += 1
print("montgomery_reduce, 300 005 entrées dont les bornes :", e2); ecarts += e2
# 3. fqmul : tout a de i16, pour chaque zeta et constante
e3 = 0
consts = list(zip(ZETAS, ZETAS_QINV)) + [(R2, R2_QINV), (INV_SCALE, INV_SCALE_QINV)] + list(zip(GAMMAS_R2, GAMMAS_R2_QINV))
for b, bq in consts:
    for a in range(-2**15, 2**15, 7):
        r = fqmul(a, b, bq)
        if (r * 2**16 - a * b) % Q or not -Q < r < Q: e3 += 1
print(f"fqmul, {len(consts)} constantes x 9 363 valeurs de a :", e3); ecarts += e3
# 4. NTT, inverse, produit, comparés à la FIPS 203
e4 = 0
N = int(sys.argv[1]) if len(sys.argv) > 1 else 300
for n in range(N):
    f = [rng.randrange(Q) for _ in range(256)]
    if n < 3: f = [[0]*256, [Q-1]*256, [1]+[0]*255][n]
    nf = ntt_emule(f)
    if nf != ntt_ref(f): e4 += 1
    if ntt_inv_emule(nf) != f: e4 += 1
    if ntt_inv_emule(f) != ntt_inv_ref(f): e4 += 1
    # produit accumulé, K = 3 (ML-KEM-768), et K = 4 (borne haute)
    for K in (3, 4):
        As = [[rng.randrange(Q) for _ in range(256)] for _ in range(K)]
        Bs = [[rng.randrange(Q) for _ in range(256)] for _ in range(K)]
        if n == 0:
            As = [[Q-1]*256 for _ in range(K)]; Bs = [[Q-1]*256 for _ in range(K)]
        got = accumulate([(a, prepare(b)) for a, b in zip(As, Bs)])
        ref = [0]*256
        for a, b in zip(As, Bs):
            ref = [(x + y) % Q for x, y in zip(ref, basemul_ref(a, b))]
        if got != ref: e4 += 1
print(f"NTT, inverse, produit (K = 3 et 4), {N} tirages :", e4); ecarts += e4
print("écarts :", ecarts)
sys.exit(1 if ecarts else 0)
